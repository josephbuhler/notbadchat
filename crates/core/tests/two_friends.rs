use notbadchat_core::{Node, Options};
use serde_json::{Value, json};
use std::{path::Path, process::Command, time::Duration};

async fn node(dir: &Path) -> Node {
    Node::open(Options { dir: dir.into(), local_only: true }).await.unwrap()
}
async fn person(dir: &Path, name: &str) -> Node {
    let n = node(dir).await;
    n.handle("setup", json!({"name": name, "email": format!("{name}@example.com")})).await.unwrap();
    n
}
async fn call(n: &Node, cmd: &str, a: Value) -> Value {
    n.handle(cmd, a).await.unwrap_or_else(|e| panic!("{cmd}: {e}"))
}
/// Polls for up to 25 seconds.
async fn until<F: Future<Output = Option<T>>, T>(what: &str, mut f: impl FnMut() -> F) -> T {
    for _ in 0..250 {
        if let Some(v) = f().await {
            return v;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("timed out waiting for {what}");
}
async fn friend(n: &Node) -> Option<Value> {
    call(n, "friends", Value::Null).await.as_array()?.first().cloned()
}
async fn texts(n: &Node, id: &str) -> Vec<(String, String)> {
    let v = call(n, "messages", json!({"id": id})).await;
    v.as_array().unwrap().iter().map(|m| (m["text"].as_str().unwrap().into(), m["state"].as_str().unwrap().into())).collect()
}
/// Returns the two nodes and the id each uses for the other.
async fn befriend(a: &Node, b: &Node) -> (String, String) {
    let link = call(a, "invite", json!({})).await["link"].as_str().unwrap().to_string();
    let a_id = call(b, "add_friend", json!({"link": link})).await["id"].as_str().unwrap().to_string();
    let b_id = until("the request", || async { friend(a).await.filter(|f| f["state"] == "pending_in") }).await["id"].as_str().unwrap().to_string();
    // A request alone does not allow messages.
    assert!(a.handle("send", json!({"id": b_id, "text": "x"})).await.is_err());
    assert!(b.handle("send", json!({"id": a_id, "text": "x"})).await.is_err());
    call(a, "accept_friend", json!({"id": b_id})).await;
    until("both online", || async {
        let (x, y) = (friend(a).await?, friend(b).await?);
        (x["online"] == true && y["online"] == true && y["state"] == "friend").then_some(())
    })
    .await;
    (a_id, b_id)
}

#[tokio::test(flavor = "multi_thread")]
async fn chat_images_offline_and_backup() {
    let (da, db, dc) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (a, b) = (person(da.path(), "Ann").await, person(db.path(), "Bob").await);
    let (a_id, b_id) = befriend(&a, &b).await;

    call(&a, "send", json!({"id": b_id, "text": "hello"})).await;
    until("delivery", || async { (texts(&a, &b_id).await == [("hello".to_string(), "delivered".to_string())]).then_some(()) }).await;
    assert_eq!(texts(&b, &a_id).await, [("hello".into(), "unread".into())]);

    let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
    let image = json!({"name": "dot.png", "mime": "image/png", "w": 1, "h": 1, "data": png});
    let sent = call(&b, "send", json!({"id": a_id, "text": "", "image": image})).await;
    until("the image", || async { (texts(&a, &b_id).await.len() == 2).then_some(()) }).await;
    assert_eq!(call(&a, "image", json!({"id": b_id, "msg": sent["id"]})).await, format!("data:image/png;base64,{png}"));
    let fake = json!({"name": "x.png", "mime": "image/png", "w": 1, "h": 1, "data": "PHN2Zz4="});
    assert!(b.handle("send", json!({"id": a_id, "image": fake})).await.is_err());

    // Nothing readable on disk.
    drop(call(&a, "mark_read", json!({"id": b_id})).await);
    for f in std::fs::read_dir(da.path()).unwrap() {
        let raw = std::fs::read(f.unwrap().path()).unwrap();
        for word in ["hello", "Bob", "example.com"] {
            assert!(!raw.windows(word.len()).any(|w| w == word.as_bytes()), "found {word}");
        }
    }

    // Bob goes offline. The message waits, then arrives when he is back.
    b.close().await;
    until("offline", || async { friend(&a).await.filter(|f| f["online"] == false) }).await;
    call(&a, "send", json!({"id": b_id, "text": "see you later"})).await;
    assert_eq!(texts(&a, &b_id).await.last().unwrap().1, "waiting");
    let b2 = node(db.path()).await;
    until("late delivery", || async { (texts(&a, &b_id).await.last()?.1 == "delivered").then_some(()) }).await;
    assert_eq!(texts(&b2, &a_id).await.iter().filter(|t| t.0 == "see you later").count(), 1);

    let path = call(&a, "backup", json!({"passphrase": "correct horse"})).await["path"].as_str().unwrap().to_string();
    let c = node(dc.path()).await;
    use base64::Engine;
    let data = base64::engine::general_purpose::STANDARD.encode(std::fs::read(path).unwrap());
    assert!(c.handle("restore", json!({"data": data, "passphrase": "wrong horse"})).await.is_err());
    a.close().await;
    call(&c, "restore", json!({"data": data, "passphrase": "correct horse"})).await;
    assert_eq!(texts(&c, &b_id).await.len(), 3);
}

#[tokio::test(flavor = "multi_thread")]
async fn strangers_and_blocked_people_are_kept_out() {
    let (da, db) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (a, b) = (person(da.path(), "Ann").await, person(db.path(), "Bob").await);
    let old = call(&a, "invite", json!({})).await["link"].clone();
    call(&a, "invite", json!({"fresh": true})).await;
    call(&b, "add_friend", json!({"link": old})).await;
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert!(friend(&a).await.is_none(), "an old link must not work");
    assert!(friend(&b).await.unwrap()["online"] == false);

    let (a_id, b_id) = befriend(&a, &b).await;
    call(&a, "block_friend", json!({"id": b_id})).await;
    until("blocked", || async { friend(&b).await.filter(|f| f["online"] == false) }).await;
    call(&b, "send", json!({"id": a_id, "text": "let me in"})).await;
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert!(texts(&a, &b_id).await.is_empty());
}

fn cli(dir: &Path, args: &[&str]) -> (bool, String) {
    let exe = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/debug/notbadchat");
    let o = Command::new(exe).args(args).env("NOTBADCHAT_DIR", dir).output().expect("build notbadchat-cli first");
    (o.status.success(), String::from_utf8_lossy(if o.status.success() { &o.stdout } else { &o.stderr }).into())
}

#[tokio::test(flavor = "multi_thread")]
async fn claude_only_does_what_was_switched_on() {
    let (da, db) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (a, b) = (person(da.path(), "Ann").await, person(db.path(), "Bob").await);
    let (a_id, b_id) = befriend(&a, &b).await;
    call(&a, "send", json!({"id": b_id, "text": "private words"})).await;

    assert!(!cli(da.path(), &["send", "--to", "bob", "hi"]).0, "off by default");
    call(&a, "set_friend", json!({"id": b_id, "claude": "ask"})).await;
    let (ok, out) = cli(da.path(), &["send", "--to", "bob", "Claude here"]);
    assert!(ok && out.contains("approval"), "{out}");
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(texts(&b, &a_id).await.len(), 1, "nothing leaves before approval");
    let m = call(&a, "messages", json!({"id": b_id})).await[1].clone();
    call(&a, "approve", json!({"id": b_id, "msg": m["id"]})).await;
    let got = until("Claude's message", || async { call(&b, "messages", json!({"id": a_id})).await.get(1).cloned() }).await;
    assert_eq!((got["author"].as_str(), got["text"].as_str()), (Some("claude"), Some("Claude here")));

    call(&b, "send", json!({"id": a_id, "text": "for Ann only"})).await;
    call(&b, "send", json!({"id": a_id, "text": "for Claude", "to_claude": true})).await;
    until("replies", || async { (texts(&a, &b_id).await.len() == 4).then_some(()) }).await;
    let (_, out) = cli(da.path(), &["read", "--from", "bob"]);
    assert!(out.contains("for Claude") && out.contains("Claude here"), "{out}");
    assert!(!out.contains("for Ann only") && !out.contains("private words"), "{out}");
    call(&a, "set_friend", json!({"id": b_id, "claude_read": true})).await;
    assert!(cli(da.path(), &["read", "--from", "bob@example.com"]).1.contains("private words"));

    call(&b, "set_friend", json!({"id": a_id, "mute_claude": true})).await;
    until("mute", || async { friend(&a).await.filter(|f| f["claude_muted_by_them"] == true) }).await;
    assert!(cli(da.path(), &["send", "--to", "bob", "again"]).1.contains("muted"));
}
