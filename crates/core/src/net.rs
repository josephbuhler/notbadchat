//! The wire format and the life of one connection between two friends.
//!
//! Each side opens one long-lived "control" stream for everything small, so order is kept, and one
//! short stream per image, so a big image never delays a ringing call.
use crate::{
    node::{Inner, check_ai_name, now},
    store::{AiLabel, Author, Body, FriendState, ImageInfo, Message, MsgState, Profile},
};
use anyhow::{Result, bail, ensure};
use iroh::endpoint::{Connection, RecvStream, SendStream};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{sync::Arc, time::Duration};
use tokio::sync::mpsc;

pub const ALPN: &[u8] = b"notbadchat/2";
pub const MAX_IMAGE: usize = 10 * 1024 * 1024;
pub const MAX_TEXT: usize = 20_000;
const MAX_FRAME: usize = 1024 * 1024;
const CONTROL: u8 = 0;
const IMAGE: u8 = 1;

#[derive(Clone, Serialize, Deserialize)]
pub struct WireMsg {
    pub id: String,
    pub ts: i64,
    /// Set when an AI wrote it.
    pub ai: Option<AiLabel>,
    pub text: String,
    /// The id of the receiver's AI it answers.
    pub to_ai: Option<String>,
    pub image: Option<ImageInfo>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Wire {
    Hello {
        profile: Profile,
        addr: Option<Value>,
        /// The sender counts the receiver as a friend.
        accepted: bool,
        /// Proof that the sender holds the receiver's invite link.
        token: String,
        mute_ai: bool,
    },
    Msg(WireMsg),
    Ack { id: String },
    Signal { call: String, kind: String, data: Value },
}

#[derive(Clone)]
pub struct Peer {
    pub conn: Connection,
    pub tx: mpsc::UnboundedSender<Wire>,
}

impl Peer {
    /// True for a direct path, false for a relay, None while unknown.
    pub fn direct(&self) -> Option<bool> {
        self.conn.paths().iter().find(|p| p.is_selected()).map(|p| p.is_ip())
    }
}

async fn write_frame(s: &mut SendStream, w: &impl Serialize) -> Result<()> {
    let b = serde_json::to_vec(w)?;
    ensure!(b.len() <= MAX_FRAME, "message is too large");
    s.write_all(&(b.len() as u32).to_be_bytes()).await?;
    s.write_all(&b).await?;
    Ok(())
}

async fn read_frame<T: for<'a> Deserialize<'a>>(s: &mut RecvStream) -> Result<T> {
    let mut len = [0u8; 4];
    s.read_exact(&mut len).await?;
    let len = u32::from_be_bytes(len) as usize;
    ensure!(len <= MAX_FRAME, "message is too large");
    let mut b = vec![0; len];
    s.read_exact(&mut b).await?;
    Ok(serde_json::from_slice(&b)?)
}

pub async fn send_image(conn: &Connection, m: &WireMsg, bytes: &[u8]) -> Result<()> {
    let mut s = conn.open_uni().await?;
    s.write_all(&[IMAGE]).await?;
    write_frame(&mut s, m).await?;
    s.write_all(bytes).await?;
    s.finish()?;
    Ok(())
}

/// Runs until the connection closes.
pub async fn run(inner: Arc<Inner>, conn: Connection) {
    let id = conn.remote_id().to_string();
    let (tx, mut rx) = mpsc::unbounded_channel::<Wire>();
    let peer = Peer { conn: conn.clone(), tx: tx.clone() };

    // Someone who never got an invite learns nothing about us, not even our name.
    let known = matches!(inner.friend(&id), Ok(Some(f)) if f.state != FriendState::Blocked);
    if known && let Ok(h) = inner.hello(&id) {
        let _ = tx.send(h);
    }
    let writer = {
        let conn = conn.clone();
        tokio::spawn(async move {
            let r: Result<()> = async {
                let mut s = conn.open_uni().await?;
                s.write_all(&[CONTROL]).await?;
                while let Some(w) = rx.recv().await {
                    write_frame(&mut s, &w).await?;
                }
                Ok(())
            }
            .await;
            if r.is_err() {
                conn.close(1u32.into(), b"write failed");
            }
        })
    };

    let calls = tokio::spawn(inner.clone().carry_calls(id.clone(), conn.clone()));
    let greeted = Arc::new(tokio::sync::Notify::new());
    let guard = {
        let (greeted, conn) = (greeted.clone(), conn.clone());
        tokio::spawn(async move {
            if tokio::time::timeout(Duration::from_secs(10), greeted.notified()).await.is_err() {
                conn.close(2u32.into(), b"no greeting");
            }
        })
    };

    while let Ok(mut s) = conn.accept_uni().await {
        let (inner, peer, id, greeted) = (inner.clone(), peer.clone(), id.clone(), greeted.clone());
        tokio::spawn(async move {
            let r: Result<()> = async {
                let mut kind = [0u8; 1];
                s.read_exact(&mut kind).await?;
                match kind[0] {
                    CONTROL => loop {
                        let w = read_frame::<Wire>(&mut s).await?;
                        let hello = matches!(w, Wire::Hello { .. });
                        inner.on_wire(&id, &peer, w)?;
                        if hello {
                            greeted.notify_one();
                        }
                    },
                    IMAGE => {
                        ensure!(inner.is_friend(&id), "not a friend");
                        let m: WireMsg = read_frame(&mut s).await?;
                        ensure!(m.image.is_some(), "image details are missing");
                        let bytes = s.read_to_end(MAX_IMAGE).await?;
                        inner.on_message(&id, &peer, m, Some(bytes))
                    }
                    _ => bail!("unknown stream"),
                }
            }
            .await;
            if r.is_err() {
                // One bad or finished stream ends the conversation; the dialer reconnects.
                peer.conn.close(3u32.into(), b"stream ended");
            }
        });
    }
    guard.abort();
    writer.abort();
    calls.abort();
    inner.drop_peer(&id, conn.stable_id());
}

pub fn valid_image(info: &ImageInfo, bytes: &[u8]) -> bool {
    let magic: &[u8] = match info.mime.as_str() {
        "image/png" => b"\x89PNG",
        "image/jpeg" => b"\xff\xd8\xff",
        "image/gif" => b"GIF8",
        "image/webp" => b"RIFF",
        _ => return false,
    };
    bytes.starts_with(magic) && bytes.len() <= MAX_IMAGE && info.name.len() <= 300
}

/// A friend's app chose this label, so it gets the same limits as ours.
fn checked_label(a: AiLabel) -> Result<AiLabel> {
    ensure!(a.id.len() <= 64, "that AI's id is too long");
    Ok(AiLabel { name: check_ai_name(&a.name)?, ..a })
}

impl Inner {
    fn on_wire(self: &Arc<Self>, id: &str, peer: &Peer, w: Wire) -> Result<()> {
        match w {
            Wire::Hello { profile, addr, accepted, token, mute_ai } => {
                self.on_hello(id, peer, profile, addr, accepted, token, mute_ai)
            }
            Wire::Msg(m) => self.on_message(id, peer, m, None),
            Wire::Ack { id: msg } => {
                if self.store().advance(id, &msg, MsgState::Waiting, MsgState::Delivered)? {
                    self.emit(json!({"type": "messages", "peer": id}));
                }
                Ok(())
            }
            Wire::Signal { call, kind, data } => {
                if self.is_friend(id) {
                    self.emit(json!({"type": "signal", "peer": id, "call": call, "kind": kind, "data": data}));
                }
                Ok(())
            }
        }
    }

    pub fn on_message(self: &Arc<Self>, id: &str, peer: &Peer, m: WireMsg, image: Option<Vec<u8>>) -> Result<()> {
        // A pending request does not open the door to messages.
        let Some(f) = self.friend(id)?.filter(|f| f.state == FriendState::Friend) else { return Ok(()) };
        ensure!(m.id.len() <= 64 && m.text.chars().count() <= MAX_TEXT, "message is too large");
        if let Some(info) = &m.image {
            ensure!(image.as_deref().is_some_and(|b| valid_image(info, b)), "not a supported image");
        }
        let ack = Wire::Ack { id: m.id.clone() };
        if m.ai.is_some() && f.mute_ai {
            let _ = peer.tx.send(ack);
            return Ok(());
        }
        let ai = m.ai.map(checked_label).transpose()?;
        // Their app names one of our AIs by id. The name comes from our own list, and an AI that is gone
        // leaves the message to the person.
        let to_ai = match m.to_ai {
            Some(to) => self.ais()?.into_iter().map(|a| a.label).find(|a| a.id == to),
            None => None,
        };
        let msg = Message {
            peer: id.into(),
            id: m.id,
            ts: m.ts.min(now()),
            out: false,
            state: MsgState::Unread,
            body: Body {
                author: if ai.is_some() { Author::Ai } else { Author::Person },
                text: m.text,
                image: m.image,
                ai,
                to_ai,
            },
        };
        let new = self.store().add_message(&msg, image.as_deref())?;
        let _ = peer.tx.send(ack);
        if new {
            self.emit(json!({"type": "messages", "peer": id, "incoming": msg, "from": f.profile.name}));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_friends_ai_label_is_cleaned_and_capped() {
        let l = |id: &str, name: &str| checked_label(AiLabel { id: id.into(), name: name.into(), color: 255 });
        assert_eq!(l("x", " Co\u{202e}dex\n").unwrap().name, "Co dex");
        assert!(l("x", &"a".repeat(25)).is_err() && l("x", "\u{1b}").is_err() && l(&"i".repeat(65), "Codex").is_err());
    }
}
