//! `notbadchat-devhost <port> <data-dir> <ui-dir>`: the real core and the real screens in a browser.
//! `notbadchat-devhost relay`: a relay on this computer. Give what it prints to the others as TEST_RELAY.
//! TEST_NO_DIRECT is a network that lets no direct connection through.
use anyhow::Result;
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, State},
    http::header::CONTENT_TYPE,
    response::{IntoResponse, Sse, sse::Event},
    routing::{get, post},
};
use iroh::{RelayConfig, RelayMode, endpoint::Builder, tls::CaTlsConfig};
use notbadchat_core::{Node, Options};
use serde_json::{Value, json};
use std::path::{Component, Path, PathBuf};
use tokio_stream::{StreamExt, wrappers::BroadcastStream};

#[derive(Clone)]
struct App(Node, PathBuf);

#[tokio::main]
async fn main() -> Result<()> {
    let a: Vec<String> = std::env::args().collect();
    if a[1] == "relay" {
        let (map, url, _server) = iroh::test_utils::run_relay_server().await?;
        println!("{}", serde_json::to_string(&*map.get(&url).unwrap())?);
        return Ok(std::future::pending().await);
    }
    let relay = std::env::var("TEST_RELAY").ok().map(|r| serde_json::from_str::<RelayConfig>(&r)).transpose()?;
    let node = Node::open(Options { dir: a[2].clone().into(), local_only: std::env::var_os("NOTBADCHAT_ONLINE").is_none(), network: relay.is_some().then_some(if std::env::var_os("TEST_NO_DIRECT").is_some() { no_direct_way } else { any_certificate }), relays: relay.map(|r| RelayMode::Custom(r.into())) }).await?;
    let app = Router::new()
        .route("/api", post(api))
        .route("/events", get(events))
        .fallback(file)
        .layer(DefaultBodyLimit::max(64 * 1024 * 1024))
        .with_state(App(node, a[3].clone().into()));
    let l = tokio::net::TcpListener::bind(("127.0.0.1", a[1].parse::<u16>()?)).await?;
    axum::serve(l, app).await?;
    Ok(())
}

fn no_direct_way(b: Builder) -> Builder {
    any_certificate(b).clear_ip_transports()
}
fn any_certificate(b: Builder) -> Builder {
    b.ca_tls_config(CaTlsConfig::insecure_skip_verify())
}

async fn api(State(App(node, _)): State<App>, Json(b): Json<Value>) -> Json<Value> {
    Json(match node.handle(b["cmd"].as_str().unwrap_or(""), b["args"].clone()).await {
        Ok(v) => json!({"ok": v}),
        Err(e) => json!({"error": e.to_string()}),
    })
}

async fn events(State(App(node, _)): State<App>) -> impl IntoResponse {
    let s = BroadcastStream::new(node.events()).filter_map(|e| e.ok()).map(|e| Event::default().json_data(e));
    Sse::new(s)
}

async fn file(State(App(_, dir)): State<App>, uri: axum::http::Uri) -> impl IntoResponse {
    let p = Path::new(uri.path().trim_start_matches('/'));
    let safe = p.components().all(|c| matches!(c, Component::Normal(_))) && p.components().next().is_some();
    let p = if safe { dir.join(p) } else { dir.join("index.html") };
    let kind = match p.extension().and_then(|e| e.to_str()) {
        Some("js") => "text/javascript",
        Some("css") => "text/css",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        _ => "text/html",
    };
    ([(CONTENT_TYPE, kind)], std::fs::read(p).unwrap_or_default())
}
