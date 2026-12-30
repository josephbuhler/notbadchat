//! The wire format and the life of one connection between two friends.
//!
//! Each side opens one long-lived "control" stream for everything small, so order is kept, and one
//! short stream per image, so a big image never delays a ringing call.
use crate::{
    checks,
    direct::Direct,
    hide,
    node::{Inner, check_ai_name, now},
    store::{AiLabel, Author, Body, FriendState, ImageInfo, Message, MsgState, Profile, Reaction},
};
use anyhow::{Result, bail, ensure};
use iroh::endpoint::{Connection, RecvStream, SendStream};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio::sync::mpsc;

pub const ALPN: &[u8] = b"notbadchat/2";
pub const MAX_IMAGE: usize = 10 * 1024 * 1024;
pub const MAX_TEXT: usize = 20_000;
const MAX_FRAME: usize = 1024 * 1024;
/// A greeting with a photo fits. Someone who is not a friend yet gets no more than this.
const MAX_FIRST_FRAME: usize = 256 * 1024;
/// How long one message, and one image, may take to arrive once it has started.
const FRAME_FOR: Duration = Duration::from_secs(60);
const IMAGE_FOR: Duration = Duration::from_secs(600);
/// What may wait in memory to be sent to one friend. The last places are kept for answers to what they send.
const QUEUE: usize = 256;
const FOR_ANSWERS: usize = 32;
/// Connections from people who are not friends yet, all together, and from any one person.
pub const MAX_STRANGERS: usize = 24;
pub const MAX_EACH: usize = 6;
/// What a connection may hold in memory unread: little for a stranger, more for a friend's images.
pub const STRANGER_WINDOW: u32 = 1024 * 1024;
const FRIEND_WINDOW: u32 = 8 * 1024 * 1024;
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
    /// The message it replies to. Apps before 0.1.4 leave this out, and ignore it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<String>,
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
        /// The sender understands `React`. An app that does not would drop the connection over it.
        #[serde(default)]
        reacts: bool,
        /// The sender understands `direct`. Apps before 0.1.6 leave out both, and ignore them.
        #[serde(default)]
        directs: bool,
        /// The way to a direct connection. Only friends are told.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        direct: Option<Direct>,
    },
    Msg(WireMsg),
    Ack { id: String },
    Signal { call: String, kind: String, data: Value },
    /// All of the sender's reactions to one message.
    React { msg: String, rev: i64, emoji: Vec<String> },
    ReactAck { msg: String, rev: i64 },
}

#[derive(Clone)]
pub struct Peer {
    pub conn: Connection,
    /// The one from direct.rs.
    pub second: bool,
    tx: mpsc::Sender<Wire>,
}

impl Peer {
    /// Never waits. A friend whose app takes nothing in for this long gets a new connection instead.
    pub fn send(&self, w: Wire) {
        // The first connection only greets. What is not answered is sent again on a direct one.
        if !matches!(w, Wire::Hello { .. }) && !self.second && !self.direct() {
            return;
        }
        if let Err(mpsc::error::TrySendError::Full(_)) = self.tx.try_send(w) {
            self.conn.close(4u32.into(), b"too much waiting");
        }
    }
    /// Room for more of our own messages. The rest goes out a little later.
    pub fn has_room(&self) -> bool {
        self.tx.capacity() > FOR_ANSWERS
    }
    pub fn is_friend_now(&self) {
        self.conn.set_receive_window(FRIEND_WINDOW.into());
    }
    /// What we send now goes straight to their computer and not to a relay.
    pub fn direct(&self) -> bool {
        let paths = self.conn.paths();
        // For a moment none is selected, while it moves from one to another.
        match paths.iter().find(|p| p.is_selected()) {
            Some(p) => p.is_ip(),
            None => !paths.is_empty() && paths.iter().all(|p| p.is_ip()),
        }
    }
    /// Holds back until nothing of it could go through a relay. direct.rs closes a connection that stays so.
    async fn wait_direct(&self) -> Result<()> {
        while !self.direct() {
            ensure!(self.second && self.conn.close_reason().is_none(), "no longer direct");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        Ok(())
    }
}

async fn write_frame(s: &mut SendStream, w: &impl Serialize) -> Result<()> {
    let b = serde_json::to_vec(w)?;
    ensure!(b.len() <= MAX_FRAME, "message is too large");
    s.write_all(&(b.len() as u32).to_be_bytes()).await?;
    s.write_all(&b).await?;
    Ok(())
}

async fn read_frame<T: for<'a> Deserialize<'a>>(s: &mut RecvStream, max: impl FnOnce() -> usize) -> Result<T> {
    let mut len = [0u8; 4];
    s.read_exact(&mut len).await?;
    let len = u32::from_be_bytes(len) as usize;
    ensure!(len <= max(), "message is too large");
    let mut b = vec![0; len];
    tokio::time::timeout(FRAME_FOR, s.read_exact(&mut b)).await??;
    Ok(serde_json::from_slice(&b)?)
}

pub async fn send_image(peer: &Peer, m: &WireMsg, bytes: &[u8]) -> Result<()> {
    peer.wait_direct().await?;
    let mut s = peer.conn.open_uni().await?;
    s.write_all(&[IMAGE]).await?;
    write_frame(&mut s, m).await?;
    for part in bytes.chunks(16 << 10) {
        peer.wait_direct().await?;
        s.write_all(part).await?;
    }
    s.finish()?;
    Ok(())
}

/// Runs until the connection closes. A direct connection has a key of its own, so `owner` says whose it is.
pub async fn run(inner: Arc<Inner>, conn: Connection, owner: Option<String>) {
    let second = owner.is_some();
    let id = owner.unwrap_or_else(|| conn.remote_id().to_string());
    let Some(_place) = inner.take_place(&id) else { return conn.close(5u32.into(), b"busy") };
    let (tx, mut rx) = mpsc::channel::<Wire>(QUEUE);
    let peer = Peer { conn: conn.clone(), second, tx };

    // Someone who never got an invite learns nothing about us, not even our name.
    let known = matches!(inner.friend(&id), Ok(Some(f)) if f.state != FriendState::Blocked);
    if known && let Ok(h) = inner.hello(&id) {
        peer.send(h);
    }
    if inner.is_friend(&id) {
        peer.is_friend_now();
    }
    let writer = {
        let peer = peer.clone();
        tokio::spawn(async move {
            let r: Result<()> = async {
                let mut s = peer.conn.open_uni().await?;
                s.write_all(&[CONTROL]).await?;
                while let Some(w) = rx.recv().await {
                    if !matches!(w, Wire::Hello { .. }) {
                        peer.wait_direct().await?;
                    }
                    write_frame(&mut s, &w).await?;
                }
                Ok(())
            }
            .await;
            if r.is_err() {
                peer.conn.close(1u32.into(), b"write failed");
            }
        })
    };

    let watch = second.then(|| tokio::spawn(inner.clone().watch_direct(id.clone(), peer.clone())));
    let calls = tokio::spawn(inner.clone().carry_calls(id.clone(), peer.clone()));
    let greeted = Arc::new(tokio::sync::Notify::new());
    let guard = {
        let (greeted, conn) = (greeted.clone(), conn.clone());
        tokio::spawn(async move {
            if tokio::time::timeout(Duration::from_secs(10), greeted.notified()).await.is_err() {
                conn.close(2u32.into(), b"no greeting");
            }
        })
    };

    let has_control = Arc::new(AtomicBool::new(false));
    while let Ok(mut s) = conn.accept_uni().await {
        let (inner, peer, id, greeted, has_control) = (inner.clone(), peer.clone(), id.clone(), greeted.clone(), has_control.clone());
        tokio::spawn(async move {
            let r: Result<()> = async {
                let mut kind = [0u8; 1];
                tokio::time::timeout(FRAME_FOR, s.read_exact(&mut kind)).await??;
                ensure!(kind[0] != CONTROL || !has_control.swap(true, Ordering::Relaxed), "one is enough");
                match kind[0] {
                    CONTROL => loop {
                        // Read on only when there is room for the answer.
                        drop(tokio::time::timeout(FRAME_FOR, peer.tx.reserve()).await??);
                        let w = read_frame::<Wire>(&mut s, || if inner.is_friend(&id) { MAX_FRAME } else { MAX_FIRST_FRAME }).await?;
                        let hello = matches!(w, Wire::Hello { .. });
                        inner.on_wire(&id, &peer, w)?;
                        if hello {
                            greeted.notify_one();
                        }
                    },
                    IMAGE => {
                        ensure!(inner.is_friend(&id), "not a friend");
                        let m: WireMsg = read_frame(&mut s, || MAX_FRAME).await?;
                        ensure!(m.image.is_some(), "image details are missing");
                        let bytes = tokio::time::timeout(IMAGE_FOR, s.read_to_end(MAX_IMAGE)).await??;
                        if peer.second || peer.direct() { inner.on_message(&id, &peer, m, Some(bytes)) } else { Ok(()) }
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
    if let Some(w) = watch {
        w.abort();
    }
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

/// A message can wait this long, in milliseconds, for both friends to be online and still keep its own date.
const LATEST_ARRIVAL: i64 = 30 * 24 * 60 * 60 * 1000;
pub const MAX_REACTIONS: usize = 8;

/// A reaction is one emoji and never words.
pub fn is_emoji(s: &str) -> bool {
    let keycap = s.ends_with('\u{20e3}');
    let picture = |c: char| {
        matches!(c, '\u{a9}' | '\u{ae}' | '\u{203c}' | '\u{2049}' | '\u{2122}' | '\u{2139}' | '\u{2190}'..='\u{2bff}'
            | '\u{3030}' | '\u{303d}' | '\u{3297}' | '\u{3299}' | '\u{1f000}'..='\u{1faff}')
            || (keycap && matches!(c, '0'..='9' | '#' | '*'))
    };
    // Joiners, skin and style marks, and the letters inside some flags.
    let glue = |c: char| matches!(c, '\u{200d}' | '\u{fe0f}' | '\u{20e3}' | '\u{e0020}'..='\u{e007f}');
    s.chars().count() <= 12 && s.chars().next().is_some_and(picture) && s.chars().all(|c| picture(c) || glue(c))
}

/// A friend's app chose this label, so it gets the same limits as ours.
fn checked_label(a: AiLabel) -> Result<AiLabel> {
    ensure!(a.id.len() <= 64, "that AI's id is too long");
    Ok(AiLabel { name: check_ai_name(&a.name)?, ..a })
}

impl Inner {
    fn on_wire(self: &Arc<Self>, id: &str, peer: &Peer, w: Wire) -> Result<()> {
        // Theirs may see a direct path a moment before ours does. The first connection never has one.
        if !matches!(w, Wire::Hello { .. }) && !peer.second && !peer.direct() {
            return Ok(());
        }
        match w {
            Wire::Hello { profile, addr, accepted, token, mute_ai, reacts, directs, direct } => {
                self.on_hello(id, peer, profile, addr, accepted, token, mute_ai, reacts, directs, direct)
            }
            Wire::Msg(m) => self.on_message(id, peer, m, None),
            Wire::Ack { id: msg } => {
                if self.store().advance(id, &msg, MsgState::Waiting, MsgState::Delivered)? {
                    self.emit(json!({"type": "messages", "peer": id}));
                    // A reaction to it may have been waiting for this.
                    self.flush(id);
                }
                Ok(())
            }
            Wire::React { msg, rev, emoji } => self.on_react(id, peer, Reaction { msg, rev, emoji }),
            Wire::ReactAck { msg, rev } => self.store().reaction_sent(id, &msg, rev),
            Wire::Signal { call, kind, mut data } => {
                if self.is_friend(id) {
                    ensure!(call.len() <= 64 && matches!(kind.as_str(), "offer" | "answer" | "end"), "not a call");
                    if kind == "offer" {
                        ensure!(data["sdp"].is_string(), "not a call");
                        if !self.may_ring(id) {
                            peer.send(Wire::Signal { call, kind: "end".into(), data: json!({"reason": "busy"}) });
                            return Ok(());
                        }
                    }
                    // Our call engine would knock on every address in here. Calls go over our own direct connection only.
                    hide::call_addresses(&mut data);
                    self.emit(json!({"type": "signal", "peer": id, "call": call, "kind": kind, "data": data}));
                }
                Ok(())
            }
        }
    }

    fn on_react(&self, id: &str, peer: &Peer, r: Reaction) -> Result<()> {
        if !self.is_friend(id) {
            return Ok(());
        }
        ensure!(r.msg.len() <= 64 && r.emoji.len() <= MAX_REACTIONS && r.emoji.iter().all(|e| is_emoji(e)), "not a reaction");
        let ack = Wire::ReactAck { msg: r.msg.clone(), rev: r.rev };
        let changed = {
            let s = self.store();
            // We may not have the message, such as one from an AI we muted. Then there is nothing to show.
            let known = s.message(id, &r.msg)?.is_some_and(|m| m.body.author != Author::Note && m.state != MsgState::Approval);
            known && s.set_reaction(id, false, &r)?
        };
        peer.send(ack);
        if changed {
            self.emit(json!({"type": "messages", "peer": id}));
        }
        Ok(())
    }

    pub fn on_message(self: &Arc<Self>, id: &str, peer: &Peer, m: WireMsg, image: Option<Vec<u8>>) -> Result<()> {
        // A pending request does not open the door to messages.
        let Some(f) = self.friend(id)?.filter(|f| f.state == FriendState::Friend) else { return Ok(()) };
        ensure!(m.id.len() <= 64 && m.reply_to.as_ref().is_none_or(|r| r.len() <= 64) && m.text.chars().count() <= MAX_TEXT, "message is too large");
        if let Some(info) = &m.image {
            ensure!(image.as_deref().is_some_and(|b| valid_image(info, b)), "not a supported image");
        }
        let ack = Wire::Ack { id: m.id.clone() };
        let (mut text, mut image) = (m.text, image);
        let info = m.image.and_then(|i| checks::picture(i, image.as_deref()?));
        if info.is_none() && image.take().is_some() && text.trim().is_empty() {
            text = "(An image that can't be opened)".into();
        }
        if m.ai.is_some() && f.mute_ai {
            peer.send(ack);
            return Ok(());
        }
        let ai = m.ai.map(checked_label).transpose()?;
        // Their app names one of our AIs by id. The name comes from our own list, and an AI that is gone
        // leaves the message to the person.
        let to_ai = match m.to_ai {
            Some(to) => self.ais()?.into_iter().map(|a| a.label).find(|a| a.id == to),
            None => None,
        };
        // Their clock dates it, but not before what they already sent, so nobody can slip words into the past.
        let earliest = self.store().last_from(id)?.unwrap_or(i64::MIN).max(now() - LATEST_ARRIVAL);
        let msg = Message {
            peer: id.into(),
            id: m.id,
            ts: m.ts.max(earliest).min(now()),
            out: false,
            state: MsgState::Unread,
            body: Body {
                author: if ai.is_some() { Author::Ai } else { Author::Person },
                text,
                image: info,
                ai,
                to_ai,
                reply_to: m.reply_to,
            },
        };
        let new = self.store().add_message(&msg, image.as_deref())?;
        peer.send(ack);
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
    fn a_reaction_is_an_emoji_and_never_words() {
        for e in ["👍", "❤️", "👍🏽", "👩‍💻", "1️⃣", "🏴󠁧󠁢󠁳󠁣󠁴󠁿", "🇫🇷", "✌️"] {
            assert!(is_emoji(e), "{e}");
        }
        for e in ["", "ok", "1", "👍 yes", "\u{200d}", "\u{202e}👍", "<b>", &"👍".repeat(13)] {
            assert!(!is_emoji(e), "{e}");
        }
    }

    #[test]
    fn apps_before_reactions_still_understand_us() {
        // What 0.1.3 sends has neither field.
        let m: WireMsg = serde_json::from_value(json!({"id": "a", "ts": 1, "ai": null, "text": "hi", "to_ai": null, "image": null})).unwrap();
        assert!(m.reply_to.is_none());
        let h = json!({"t": "hello", "profile": {}, "addr": null, "accepted": true, "token": "", "mute_ai": false});
        assert!(matches!(serde_json::from_value(h).unwrap(), Wire::Hello { reacts: false, .. }));
    }

    #[test]
    fn a_friends_ai_label_is_cleaned_and_capped() {
        let l = |id: &str, name: &str| checked_label(AiLabel { id: id.into(), name: name.into(), color: 255 });
        assert_eq!(l("x", " Co\u{202e}dex\n").unwrap().name, "Co dex");
        assert!(l("x", &"a".repeat(25)).is_err() && l("x", "\u{1b}").is_err() && l(&"i".repeat(65), "Codex").is_err());
    }
}
