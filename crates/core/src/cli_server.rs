//! The local door the `notbadchat` command uses. It listens on this computer only, and a caller must
//! know the secret in `cli.json`, which only this user can read. The key says which AI is calling.
//!
//! We prove first that we know it too. After the app quits, someone else on this computer could take over
//! the port, and must not be handed an AI's key or speak to it as us.
use crate::{crypto, node::Node};
use anyhow::{Context, Result};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{path::Path, sync::Arc, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
};

#[derive(Serialize, Deserialize)]
pub struct CliInfo {
    pub port: u16,
    pub secret: String,
}

impl CliInfo {
    pub fn load(dir: &Path) -> Result<Self> {
        Ok(serde_json::from_slice(&std::fs::read(dir.join("cli.json"))?)?)
    }
}

const MAX_CALLERS: usize = 32;
const ASK_WITHIN: Duration = Duration::from_secs(5);

/// What a caller asks the app to prove itself with. New every time.
pub fn nonce() -> String {
    URL_SAFE_NO_PAD.encode(crypto::random::<32>())
}

/// The app's answer to a caller's random `nonce`.
pub fn proof(secret: &str, nonce: &str) -> String {
    let h = Sha256::digest(format!("notbadchat app {} {secret} {nonce}", secret.len()));
    URL_SAFE_NO_PAD.encode(Sha256::digest(h))
}

pub async fn start(node: Node) -> Result<()> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
    let info = CliInfo {
        port: listener.local_addr()?.port(),
        secret: URL_SAFE_NO_PAD.encode(crypto::random::<32>()),
    };
    let path = node.dir().join("cli.json");
    let _ = std::fs::remove_file(&path);
    crypto::write_private(&path, &serde_json::to_vec(&info)?)?;
    let secret = info.secret;
    let places = Arc::new(tokio::sync::Semaphore::new(MAX_CALLERS));
    tokio::spawn(async move {
        loop {
            // A failed accept, such as too many open files, must not spin.
            let Ok((s, _)) = listener.accept().await else {
                tokio::time::sleep(Duration::from_millis(200)).await;
                continue;
            };
            let Ok(place) = places.clone().try_acquire_owned() else { continue };
            let (node, secret) = (node.clone(), secret.clone());
            tokio::spawn(async move {
                let _place = place;
                let _ = serve(node, secret, s).await;
            });
        }
    });
    Ok(())
}

async fn serve(node: Node, secret: String, s: TcpStream) -> Result<()> {
    let (r, mut w) = s.into_split();
    let mut r = BufReader::new(r.take(1024 * 1024));
    let req: Value = tokio::time::timeout(ASK_WITHIN, async {
        let mut line = String::new();
        r.read_line(&mut line).await?;
        let first: Value = serde_json::from_str(&line)?;
        let nonce = first["nonce"].as_str().filter(|n| n.len() >= 16).context("not our command")?;
        w.write_all(format!("{}\n", json!({"proof": proof(&secret, nonce)})).as_bytes()).await?;
        line.clear();
        r.read_line(&mut line).await?;
        anyhow::Ok(serde_json::from_str(&line)?)
    })
    .await??;
    if req["secret"].as_str() != Some(secret.as_str()) {
        return Ok(());
    }
    let cmd = req["cmd"].as_str().unwrap_or("");
    let key = req["key"].as_str().unwrap_or("");
    if cmd == "watch" {
        let mut ev = node.events();
        // A wrong key is refused now, not when the first message arrives.
        if let Err(e) = node.ai_event(key, &Value::Null) {
            return refuse(&mut w, e).await;
        }
        let mut byte = [0u8; 1];
        loop {
            let e = tokio::select! {
                e = ev.recv() => e,
                // The caller is gone.
                _ = r.read(&mut byte) => return Ok(()),
            };
            match e {
                Ok(e) => match node.ai_event(key, &e) {
                    Ok(Some(m)) => w.write_all(format!("{}\n", json!({"ok": m})).as_bytes()).await?,
                    Ok(None) => {}
                    Err(e) => return refuse(&mut w, e).await,
                },
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => return Ok(()),
            }
        }
    }
    match node.ai_command(key, cmd, &req["args"]) {
        Ok(v) => w.write_all(format!("{}\n", json!({"ok": v})).as_bytes()).await?,
        Err(e) => return refuse(&mut w, e).await,
    }
    Ok(())
}

async fn refuse(w: &mut (impl AsyncWriteExt + Unpin), e: anyhow::Error) -> Result<()> {
    w.write_all(format!("{}\n", json!({"error": e.to_string()})).as_bytes()).await?;
    Ok(())
}
