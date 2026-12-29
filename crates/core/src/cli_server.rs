//! The local door the `notbadchat` command uses. It listens on this computer only, and a caller must
//! know the secret in `cli.json`, which only this user can read. The key says which AI is calling.
use crate::{crypto, node::Node};
use anyhow::Result;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::Path;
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
    tokio::spawn(async move {
        loop {
            // A failed accept, such as too many open files, must not spin.
            let Ok((s, _)) = listener.accept().await else {
                tokio::time::sleep(std::time::Duration::from_millis(200)).await;
                continue;
            };
            let (node, secret) = (node.clone(), secret.clone());
            tokio::spawn(async move {
                let _ = serve(node, secret, s).await;
            });
        }
    });
    Ok(())
}

async fn serve(node: Node, secret: String, s: TcpStream) -> Result<()> {
    let (r, mut w) = s.into_split();
    let mut line = String::new();
    BufReader::new(r.take(1024 * 1024)).read_line(&mut line).await?;
    let req: Value = serde_json::from_str(&line)?;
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
        loop {
            match ev.recv().await {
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
