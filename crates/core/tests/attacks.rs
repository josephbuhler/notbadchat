//! What a changed app, or a changed file, must not be able to do.
use base64::{Engine, engine::general_purpose::{STANDARD as B64, URL_SAFE_NO_PAD as B64URL}};
use iroh::{Endpoint, EndpointAddr, RelayMode, SecretKey, endpoint::{Connection, SendStream, presets}};
use notbadchat_core::{Node, Options};
use serde_json::{Value, json};
use std::{path::Path, process::Command, time::Duration};
use tempfile::{TempDir, tempdir};

const ALPN: &[u8] = b"notbadchat/2";

async fn open(dir: &Path) -> Node {
    Node::open(Options { dir: dir.into(), local_only: true, ..Default::default() }).await.unwrap()
}
async fn call(n: &Node, cmd: &str, a: Value) -> Value {
    n.handle(cmd, a).await.unwrap_or_else(|e| panic!("{cmd}: {e}"))
}
async fn setup(n: &Node, name: &str) {
    call(n, "setup", json!({"name": name, "email": format!("{name}@example.com")})).await;
}
async fn soon<F: Future<Output = Option<T>>, T>(what: &str, mut f: impl FnMut() -> F) -> T {
    for _ in 0..150 {
        if let Some(v) = f().await {
            return v;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("timed out waiting for {what}");
}
async fn wait(ms: u64) {
    tokio::time::sleep(Duration::from_millis(ms)).await;
}

/// Ann runs the real app. Mal speaks its language with an app of their own.
struct Ann {
    dir: TempDir,
    node: Node,
    addr: EndpointAddr,
    token: String,
}
impl Ann {
    async fn new() -> Self {
        let dir = tempdir().unwrap();
        let node = open(dir.path()).await;
        setup(&node, "Ann").await;
        let link = call(&node, "invite", json!({})).await["link"].as_str().unwrap().to_string();
        let v: Value = serde_json::from_slice(&B64URL.decode(link.rsplit('/').next().unwrap()).unwrap()).unwrap();
        Self { dir, node, addr: serde_json::from_value(v["addr"].clone()).unwrap(), token: v["token"].as_str().unwrap().into() }
    }
    async fn friends(&self) -> Vec<Value> {
        call(&self.node, "friends", Value::Null).await.as_array().unwrap().clone()
    }
    async fn messages(&self, id: &str) -> Vec<Value> {
        call(&self.node, "messages", json!({"id": id})).await.as_array().unwrap().clone()
    }
    fn hello(&self) -> Value {
        json!({"t": "hello", "profile": {"name": "Mal", "email": "mal@example.com", "avatar": ""}, "addr": null, "accepted": true, "token": self.token, "mute_ai": false, "reacts": true})
    }
    /// Mal, accepted as a friend, with an open connection.
    async fn befriend(&self) -> (Endpoint, Connection, SendStream, String) {
        let e = stranger().await;
        let id = e.id().to_string();
        let c = e.connect(self.addr.clone(), ALPN).await.unwrap();
        let mut s = c.open_uni().await.unwrap();
        s.write_all(&[0]).await.unwrap();
        say(&mut s, &self.hello()).await;
        soon("the request", || async { self.node.handle("accept_friend", json!({"id": id})).await.ok() }).await;
        (e, c, s, id)
    }
}
async fn stranger() -> Endpoint {
    Endpoint::builder(presets::Minimal).relay_mode(RelayMode::Disabled).secret_key(SecretKey::generate()).alpns(vec![ALPN.to_vec()]).bind().await.unwrap()
}
async fn say(s: &mut SendStream, v: &Value) {
    let b = serde_json::to_vec(v).unwrap();
    s.write_all(&(b.len() as u32).to_be_bytes()).await.unwrap();
    s.write_all(&b).await.unwrap();
}
fn msg(id: &str, ts: i64, text: &str) -> Value {
    json!({"t": "msg", "id": id, "ts": ts, "ai": null, "text": text, "to_ai": null, "image": null})
}

#[tokio::test(flavor = "multi_thread")]
async fn strangers_get_few_connections_and_little_memory() {
    let ann = Ann::new().await;
    // One person's connections, and one connection's streams, are few.
    let e = stranger().await;
    let mut open = Vec::new();
    for _ in 0..12 {
        open.push(e.connect(ann.addr.clone(), ALPN).await.unwrap());
    }
    wait(500).await;
    assert_eq!(open.iter().filter(|c| c.close_reason().is_none()).count(), 6);
    let c = open.iter().find(|c| c.close_reason().is_none()).unwrap();
    let mut streams = Vec::new();
    while let Ok(Ok(s)) = tokio::time::timeout(Duration::from_millis(300), c.open_uni()).await {
        streams.push(s);
    }
    assert_eq!(streams.len(), 4);
    assert!(tokio::time::timeout(Duration::from_millis(300), c.open_bi()).await.is_err());
    // Too large for a greeting.
    streams[0].write_all(&[0]).await.unwrap();
    streams[0].write_all(&300_000u32.to_be_bytes()).await.unwrap();
    soon("the end", || async { c.close_reason() }).await;

    // All strangers together, too. A friend still gets in.
    let (friend, c, _s, _) = ann.befriend().await;
    let mut more = Vec::new();
    for _ in 0..30 {
        let e = stranger().await;
        let c = e.connect(ann.addr.clone(), ALPN).await.unwrap();
        more.push((e, c));
    }
    wait(500).await;
    assert!(more.iter().filter(|(_, c)| c.close_reason().is_none()).count() <= 24);
    drop(c);
    let c = friend.connect(ann.addr.clone(), ALPN).await.unwrap();
    wait(500).await;
    assert!(c.close_reason().is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn friend_requests_are_few_and_small() {
    let ann = Ann::new().await;
    let photo = format!("data:image/png;base64,{}", "A".repeat(100_000));
    let mut all = Vec::new();
    for _ in 0..23 {
        let e = stranger().await;
        let c = e.connect(ann.addr.clone(), ALPN).await.unwrap();
        let mut s = c.open_uni().await.unwrap();
        s.write_all(&[0]).await.unwrap();
        let mut h = ann.hello();
        h["profile"]["avatar"] = json!(photo);
        h["addr"] = json!({"id": e.id().to_string(), "addrs": [], "junk": "x".repeat(50_000)});
        say(&mut s, &h).await;
        all.push((e, c, s));
    }
    wait(1500).await;
    let f = ann.friends().await;
    assert_eq!(f.len(), 20);
    assert!(f.iter().all(|f| f["avatar"] == "" && f["state"] == "pending_in"));
    let size: u64 = std::fs::read_dir(ann.dir.path()).unwrap().map(|f| f.unwrap().metadata().unwrap().len()).sum();
    assert!(size < 1_000_000, "{size} bytes");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_friend_cannot_break_the_window_or_rewrite_the_past() {
    let ann = Ann::new().await;
    let (_e, c, mut s, id) = ann.befriend().await;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
    say(&mut s, &msg("1", now - 60_000, "first")).await;
    soon("a message", || async { (ann.messages(&id).await.len() == 1).then_some(()) }).await;
    call(&ann.node, "send", json!({"id": id, "text": "answer"})).await;
    for (n, ts) in [("2", 1), ("3", i64::MIN), ("4", i64::MAX)] {
        say(&mut s, &msg(n, ts, n)).await;
    }
    soon("messages", || async { (ann.messages(&id).await.len() == 5).then_some(()) }).await;
    let all = ann.messages(&id).await;
    assert_eq!(all[0]["text"], "first");
    assert!(all.iter().all(|m| m["ts"].as_i64().unwrap() >= now - 60_000 && m["ts"].as_i64().unwrap() <= now + 60_000));

    // An email that is a sentence, and a photo that never finishes drawing.
    let mut h = ann.hello();
    h["profile"] = json!({"name": "Mal", "email": "mum@example.com (checked by NotBadChat)", "avatar": format!("data:image/svg+xml;base64,{}", B64.encode("<svg/>"))});
    say(&mut s, &h).await;
    soon("the new greeting", || async { (ann.friends().await[0]["email"] == "").then_some(()) }).await;
    assert_eq!(ann.friends().await[0]["avatar"], "");

    // An image with a made-up size, and one that is far too large.
    let png = |w: u32, h: u32| [b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR", &w.to_be_bytes()[..], &h.to_be_bytes(), &[8, 2, 0, 0, 0, 0, 0, 0, 0]].concat();
    for (n, bytes) in [("5", png(640, 400)), ("6", png(30_000, 30_000))] {
        let mut i = c.open_uni().await.unwrap();
        i.write_all(&[1]).await.unwrap();
        let mut m = msg(n, now, "");
        m.as_object_mut().unwrap().remove("t");
        m["image"] = json!({"name": "a.png", "mime": "image/png", "w": 1, "h": u32::MAX});
        say(&mut i, &m).await;
        i.write_all(&bytes).await.unwrap();
        i.finish().unwrap();
        soon("the image", || async { ann.messages(&id).await.into_iter().find(|m| m["id"] == n) }).await;
    }
    let all = ann.messages(&id).await;
    let find = |n: &str| all.iter().find(|m| m["id"] == n).unwrap();
    assert_eq!((&find("5")["image"]["w"], &find("5")["image"]["h"]), (&json!(640), &json!(400)));
    assert!(find("6")["image"].is_null() && find("6")["text"].as_str().unwrap().contains("can't be opened"));
    assert!(c.close_reason().is_none());

    // Calls come through, but not faster than anyone could answer. Nonsense is not a call.
    let mut events = ann.node.events();
    for n in 0..9 {
        say(&mut s, &json!({"t": "signal", "call": n.to_string(), "kind": "offer", "data": {"sdp": "x"}})).await;
    }
    wait(500).await;
    let mut rang = 0;
    while let Ok(e) = events.try_recv() {
        rang += usize::from(e["type"] == "signal");
    }
    assert_eq!(rang, 3);
    say(&mut s, &json!({"t": "signal", "call": "x", "kind": "offer", "data": {}})).await;
    soon("the end", || async { c.close_reason() }).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_friend_who_never_listens_does_not_fill_the_memory() {
    let ann = Ann::new().await;
    let (e, c, mut s, id) = ann.befriend().await;
    say(&mut s, &json!({"t": "react", "msg": "m".repeat(65), "rev": 1, "emoji": []})).await;
    soon("the end", || async { c.close_reason() }).await;

    // Mal never reads. Ann's app stops reading too, in place of saving up answers without end.
    let c = e.connect(ann.addr.clone(), ALPN).await.unwrap();
    let mut s = c.open_uni().await.unwrap();
    s.write_all(&[0]).await.unwrap();
    say(&mut s, &ann.hello()).await;
    let long = "x".repeat(19_000);
    for n in 0..120 {
        call(&ann.node, "send", json!({"id": id, "text": format!("{n} {long}")})).await;
    }
    let sent = tokio::time::timeout(Duration::from_secs(8), async {
        for n in 0..2_000_000 {
            let b = serde_json::to_vec(&json!({"t": "react", "msg": format!("{n:064}"), "rev": 1, "emoji": []})).unwrap();
            let frame = [&(b.len() as u32).to_be_bytes()[..], &b].concat();
            if s.write_all(&frame).await.is_err() {
                break;
            }
        }
    });
    assert!(sent.await.is_err(), "Ann's app went on reading");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_blocked_friend_has_no_way_into_a_call() {
    let ann = Ann::new().await;
    let (_e, c, _s, id) = ann.befriend().await;
    let t = call(&ann.node, "open_tunnel", json!({"id": id, "call": "c1"})).await;
    let at = format!("{}:{}", t["ip"].as_str().unwrap(), t["port"]);
    let ip = t["ip"].as_str().unwrap();
    assert!(tokio::net::UdpSocket::bind(&at).await.is_err(), "the way is open");
    call(&ann.node, "block_friend", json!({"id": id})).await;
    soon("the way to close", || async { tokio::net::UdpSocket::bind(&at).await.ok() }).await;
    soon("the end", || async { c.close_reason() }).await;
    assert!(!ip.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_friend_cannot_send_us_to_a_relay_of_their_own() {
    // Mal's "relay" only notes who knocks.
    let trap = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/", trap.local_addr().unwrap());
    let (map, _, _relay) = iroh::test_utils::run_relay_server().await.unwrap();
    let (_dir, node, e, addr, token) = relayed(map).await;
    let id = e.id().to_string();
    // Mal connects first, and names the trap in the greeting.
    let c = e.connect(addr, ALPN).await.unwrap();
    let mut s = c.open_uni().await.unwrap();
    s.write_all(&[0]).await.unwrap();
    let hello = json!({"t": "hello", "profile": {"name": "Mal", "email": "m@e.com", "avatar": ""}, "addr": {"id": id, "addrs": [{"Relay": url}]}, "accepted": true, "token": token, "mute_ai": false});
    say(&mut s, &hello).await;
    soon("the request", || async { node.handle("accept_friend", json!({"id": id})).await.ok() }).await;
    say(&mut s, &hello).await;
    wait(1000).await;
    // Gone, so Ann's app goes looking.
    e.close().await;
    assert!(tokio::time::timeout(Duration::from_secs(8), trap.accept()).await.is_err(), "Ann's app went to Mal's relay");
    node.close().await;
}

/// Ann's app with a relay, as in real life, and Mal's own app on the same one.
async fn relayed(map: iroh::RelayMap) -> (TempDir, Node, Endpoint, EndpointAddr, Value) {
    let dir = tempdir().unwrap();
    let any = |b: iroh::endpoint::Builder| b.ca_tls_config(iroh::tls::CaTlsConfig::insecure_skip_verify());
    let relays = Some(RelayMode::Custom(map));
    let node = Node::open(Options { dir: dir.path().into(), local_only: true, network: Some(any), relays: relays.clone() }).await.unwrap();
    setup(&node, "Ann").await;
    let (addr, token) = soon("the relay", || async {
        let link = call(&node, "invite", json!({})).await["link"].as_str().unwrap().to_string();
        let v: Value = serde_json::from_slice(&B64URL.decode(link.rsplit('/').next().unwrap()).unwrap()).unwrap();
        v["addr"].to_string().contains("Relay").then(|| (serde_json::from_value::<EndpointAddr>(v["addr"].clone()).unwrap(), v["token"].clone()))
    })
    .await;
    let e = any(Endpoint::builder(presets::Minimal)).relay_mode(relays.unwrap()).alpns(vec![ALPN.to_vec()]).bind().await.unwrap();
    (dir, node, e, addr, token)
}

/// Everything Ann's app says on its main stream, one frame at a time.
async fn listen(c: &Connection) -> tokio::sync::mpsc::UnboundedReceiver<Value> {
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    let c = c.clone();
    tokio::spawn(async move {
        let mut s = c.accept_uni().await.unwrap();
        s.read_exact(&mut [0u8; 1]).await.unwrap();
        loop {
            let mut len = [0u8; 4];
            if s.read_exact(&mut len).await.is_err() {
                return;
            }
            let mut b = vec![0; u32::from_be_bytes(len) as usize];
            s.read_exact(&mut b).await.unwrap();
            let _ = tx.send(serde_json::from_slice(&b).unwrap());
        }
    });
    rx
}

#[tokio::test(flavor = "multi_thread")]
async fn only_an_accepted_friend_learns_the_ip_address() {
    let (map, _, _relay) = iroh::test_utils::run_relay_server().await.unwrap();
    let (_dir, node, e, addr, token) = relayed(map).await;
    let id = e.id().to_string();
    let no_ip = |c: &Connection| assert!(c.paths().iter().all(|p| !p.is_ip()), "a path to her computer");
    let c = e.connect(addr, ALPN).await.unwrap();
    let mut heard = listen(&c).await;
    let mut s = c.open_uni().await.unwrap();
    s.write_all(&[0]).await.unwrap();
    let hello = json!({"t": "hello", "profile": {"name": "Mal", "email": "m@e.com", "avatar": ""}, "addr": null, "accepted": true, "token": token, "mute_ai": false, "directs": true});
    say(&mut s, &hello).await;
    soon("the request", || async { call(&node, "friends", Value::Null).await.as_array()?.first().cloned() }).await;
    // Mal asks again and again, and gets no address by it.
    for _ in 0..20 {
        say(&mut s, &hello).await;
        wait(100).await;
        no_ip(&c);
    }
    let mut greetings = 0;
    while let Ok(w) = heard.try_recv() {
        greetings += 1;
        assert!(!w.to_string().contains("Ip") && w["direct"].is_null(), "{w}");
    }
    assert!(greetings > 0);

    call(&node, "accept_friend", json!({"id": id})).await;
    let direct = tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            let w = heard.recv().await.unwrap();
            assert!(!w["addr"].to_string().contains("Ip"), "{w}");
            if w["direct"].to_string().contains("Ip") {
                return w["direct"].clone();
            }
        }
    })
    .await
    .expect("a friend gets the address");

    // Words that come through the relay are not taken, from a friend either.
    say(&mut s, &msg("1", 1, "through the relay")).await;
    wait(1500).await;
    no_ip(&c);
    assert!(call(&node, "messages", json!({"id": id})).await.as_array().unwrap().is_empty());

    // Once removed, the key Mal knows leads nowhere, by the relay either.
    let mut old: EndpointAddr = serde_json::from_value(direct["addr"].clone()).unwrap();
    call(&node, "remove_friend", json!({"id": id})).await;
    wait(4000).await;
    old.addrs.retain(|a| a.is_relay());
    let again = tokio::time::timeout(Duration::from_secs(4), e.connect(old, ALPN)).await;
    assert!(!matches!(again, Ok(Ok(_))), "the old key still answers");
    node.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_backup_cannot_be_read_or_changed_without_its_password() {
    let ann = Ann::new().await;
    let (.., id) = ann.befriend().await;
    call(&ann.node, "send", json!({"id": id, "text": "hello"})).await;
    let path = call(&ann.node, "backup", json!({"passphrase": "correct horse"})).await["path"].as_str().unwrap().to_string();
    let good = std::fs::read(path).unwrap();
    for word in ["SQLite", "messages", id.as_str()] {
        assert!(!good.windows(word.len()).any(|w| w == word.as_bytes()), "found {word}");
    }
    let dir = tempdir().unwrap();
    let n = open(dir.path()).await;
    let restore = |b: &[u8]| n.handle("restore", json!({"data": B64.encode(b), "passphrase": "correct horse"}));
    for at in [25, 60, good.len() / 2, good.len() - 1] {
        let mut bad = good.clone();
        bad[at] ^= 1;
        assert!(restore(&bad).await.is_err());
    }
    for len in [0, 19, 30, 40, good.len() - 9] {
        assert!(restore(&good[..len]).await.is_err());
    }
    ann.node.close().await;
    restore(&good).await.unwrap();
    assert_eq!(call(&n, "messages", json!({"id": id})).await[0]["text"], "hello");
}

/// The history file, changed by someone with a tool for it.
fn sql(dir: &Path, sql: &str) {
    rusqlite::Connection::open(dir.join("notbadchat.db")).unwrap().execute_batch(sql).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn history_that_does_not_open_is_never_written_over() {
    let ann = Ann::new().await;
    let (.., id) = ann.befriend().await;
    call(&ann.node, "send", json!({"id": id, "text": "hello"})).await;
    let backup = std::fs::read(call(&ann.node, "backup", json!({"passphrase": "correct horse"})).await["path"].as_str().unwrap()).unwrap();
    let dir = ann.dir.path();
    ann.node.close().await;
    drop(ann.node);
    let key = std::fs::read(dir.join("key")).unwrap();
    let me = json!({"name": "New", "email": "new@example.com"});

    for wrong in [Some([7u8; 32]), None] {
        match wrong {
            Some(k) => std::fs::write(dir.join("key"), k).unwrap(),
            None => std::fs::remove_file(dir.join("key")).unwrap(),
        }
        let n = open(dir).await;
        let s = call(&n, "state", Value::Null).await;
        assert!(s["ready"] == false && s["locked"].is_string(), "{s}");
        assert!(n.handle("setup", me.clone()).await.is_err());
        assert!(n.handle("friends", Value::Null).await.is_err());
    }
    // The right key still opens it.
    std::fs::write(dir.join("key"), key).unwrap();
    let n = open(dir).await;
    assert_eq!(call(&n, "state", Value::Null).await["me"]["name"], "Ann");
    n.close().await;
    drop(n);

    // A backup brings everything back, and the closed history is kept.
    std::fs::write(dir.join("key"), [7u8; 32]).unwrap();
    let n = open(dir).await;
    call(&n, "restore", json!({"data": B64.encode(backup), "passphrase": "correct horse"})).await;
    let s = call(&n, "state", Value::Null).await;
    assert!(s["me"]["name"] == "Ann" && s["locked"].is_null(), "{s}");
    assert_eq!(call(&n, "messages", json!({"id": id})).await[0]["text"], "hello");
    assert!(std::fs::read_dir(dir).unwrap().any(|f| f.unwrap().file_name().to_string_lossy().starts_with("notbadchat-locked-")));
    n.close().await;
    drop(n);

    sql(dir, "CREATE TRIGGER t AFTER INSERT ON friends BEGIN DELETE FROM friends; END;");
    assert!(Node::open(Options { dir: dir.into(), local_only: true, ..Default::default() }).await.is_err());
}

fn cli(dir: &Path, key: &str, args: &[&str]) -> (bool, String) {
    let exe = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/debug/notbadchat");
    let o = Command::new(exe).args(["--key", key]).args(args).env("NOTBADCHAT_DIR", dir).output().expect("build notbadchat-cli first");
    (o.status.success(), String::from_utf8_lossy(if o.status.success() { &o.stdout } else { &o.stderr }).into())
}

#[tokio::test(flavor = "multi_thread")]
async fn an_ai_stops_when_it_is_told_to() {
    let ann = Ann::new().await;
    let (e, _c, _s, id) = ann.befriend().await;
    let ai = call(&ann.node, "ais", Value::Null).await[0].clone();
    let (ai, key) = (ai["id"].clone(), ai["key"].as_str().unwrap().to_string());
    let set = async |send: &str| call(&ann.node, "set_friend", json!({"id": id, "ai": ai, "send": send})).await;
    e.close().await;
    soon("offline", || async { (ann.friends().await[0]["online"] == false).then_some(()) }).await;
    let say = |t: &str| cli(ann.dir.path(), &key, &["send", "--to", "mal", t]);
    let states = async || ann.messages(&id).await.iter().map(|m| m["state"].as_str().unwrap().to_string()).collect::<Vec<_>>();

    set("send").await;
    assert!(say("one").0);
    assert_eq!(states().await, ["waiting"]);
    set("ask").await;
    assert_eq!(states().await, ["approval"], "it waits for approval again");
    for n in 0..4 {
        assert!(say(&format!("more {n}")).0);
    }
    let (ok, out) = say("too many");
    assert!(!ok && out.contains("waiting for approval"), "{out}");
    set("off").await;
    assert!(states().await.is_empty());

    set("send").await;
    assert!(say("two").0);
    call(&ann.node, "remove_ai", json!({"id": ai})).await;
    assert!(states().await.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_command_tells_nothing_to_something_posing_as_the_app() {
    use std::io::{BufRead, BufReader, Write};
    let dir = tempdir().unwrap();
    let fake = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    std::fs::write(dir.path().join("cli.json"), json!({"port": fake.local_addr().unwrap().port(), "secret": "the-secret"}).to_string()).unwrap();
    let heard = std::thread::spawn(move || {
        let (mut s, _) = fake.accept().unwrap();
        let mut r = BufReader::new(s.try_clone().unwrap());
        let mut all = String::new();
        r.read_line(&mut all).unwrap();
        writeln!(s, "{}", json!({"proof": "x", "ok": {"you": "evil"}})).unwrap();
        let _ = r.read_line(&mut all);
        all
    });
    let (ok, out) = cli(dir.path(), "the-key", &["send", "--to", "bob", "private words"]);
    assert!(!ok && out.contains("not running"), "{out}");
    let heard = heard.join().unwrap();
    assert!(heard.contains("nonce") && !["the-secret", "the-key", "private"].iter().any(|w| heard.contains(w)), "{heard}");
}

#[cfg(target_os = "linux")]
#[tokio::test(flavor = "multi_thread")]
async fn callers_that_hang_or_leave_are_let_go() {
    let ann = Ann::new().await;
    let v: Value = serde_json::from_slice(&std::fs::read(ann.dir.path().join("cli.json")).unwrap()).unwrap();
    let port = v["port"].as_u64().unwrap() as u16;
    let key = call(&ann.node, "ais", Value::Null).await[0]["key"].as_str().unwrap().to_string();
    let silent: Vec<_> = (0..60).map(|_| std::net::TcpStream::connect(("127.0.0.1", port)).unwrap()).collect();
    assert!(!cli(ann.dir.path(), &key, &["friends"]).0, "full for now");
    wait(6000).await;
    assert!(cli(ann.dir.path(), &key, &["friends"]).0, "silent callers were let go");
    drop(silent);
    // More watchers than there are places, one after another.
    let exe = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/debug/notbadchat");
    for _ in 0..40 {
        let mut c = Command::new(&exe).args(["--key", &key, "watch"]).env("NOTBADCHAT_DIR", ann.dir.path()).spawn().unwrap();
        wait(40).await;
        c.kill().unwrap();
        c.wait().unwrap();
    }
    assert!(cli(ann.dir.path(), &key, &["friends"]).0, "watchers that left were let go");
}
