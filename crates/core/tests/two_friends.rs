use notbadchat_core::{Node, Options};
use serde_json::{Value, json};
use std::{path::Path, process::Command, time::Duration};

async fn node(dir: &Path) -> Node {
    Node::open(Options { dir: dir.into(), local_only: true, ..Default::default() }).await.unwrap()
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

/// The AI's id and key, adding it when it is not there yet.
async fn ai(n: &Node, name: &str) -> (String, String) {
    let all = call(n, "ais", Value::Null).await;
    let v = match all.as_array().unwrap().iter().find(|a| a["name"] == name) {
        Some(a) => a.clone(),
        None => call(n, "add_ai", json!({"name": name})).await,
    };
    (v["id"].as_str().unwrap().into(), v["key"].as_str().unwrap().into())
}

#[tokio::test(flavor = "multi_thread")]
async fn each_ai_only_does_what_was_switched_on_for_it() {
    let (da, db) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (a, b) = (person(da.path(), "Ann").await, person(db.path(), "Bob").await);
    let (a_id, b_id) = befriend(&a, &b).await;
    call(&a, "send", json!({"id": b_id, "text": "private words"})).await;
    let ((claude, ck), (codex, xk)) = (ai(&a, "Claude").await, ai(&a, "Codex").await);
    assert!(a.handle("add_ai", json!({"name": " codex "})).await.is_err(), "two AIs cannot share a name");
    assert!(a.handle("add_ai", json!({"name": "\n"})).await.is_err());

    assert!(!cli(da.path(), &["friends"]).0, "no key");
    assert!(!cli(da.path(), &["--key", "Claude", "friends"]).0, "a name is not a key");
    assert!(!cli(da.path(), &["--key", "nope", "watch"]).0);
    assert!(!cli(da.path(), &["--key", &ck, "send", "--to", "bob", "hi"]).0, "off by default");
    call(&a, "set_friend", json!({"id": b_id, "ai": claude, "send": "ask"})).await;
    assert!(!cli(da.path(), &["--key", &xk, "send", "--to", "bob", "hi"]).0, "Claude's switch is not Codex's");
    let (ok, out) = cli(da.path(), &["--key", &ck, "send", "--to", "bob", "Claude here"]);
    assert!(ok && out.contains("approval"), "{out}");
    assert_eq!(friend(&a).await.unwrap()["approval"], "Claude");
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(texts(&b, &a_id).await.len(), 1, "nothing leaves before approval");
    let m = call(&a, "messages", json!({"id": b_id})).await[1].clone();
    call(&a, "approve", json!({"id": b_id, "msg": m["id"]})).await;
    let from_claude = until("Claude's message", || async { call(&b, "messages", json!({"id": a_id})).await.get(1).cloned() }).await;
    assert_eq!((from_claude["author"].as_str(), from_claude["ai"]["name"].as_str()), (Some("ai"), Some("Claude")));
    assert!(from_claude["ai"].get("key").is_none(), "a key never leaves this computer");

    call(&a, "set_friend", json!({"id": b_id, "ai": codex, "send": "send"})).await;
    assert!(cli(da.path(), &["--key", &xk, "send", "--to", "bob", "Codex here"]).0);
    let from_codex = until("Codex's message", || async { call(&b, "messages", json!({"id": a_id})).await.get(2).cloned() }).await;
    assert_eq!(from_codex["ai"]["name"], "Codex");
    assert_ne!(from_codex["ai"]["color"], from_claude["ai"]["color"]);

    // Each AI sees only its own messages and the answers to them.
    call(&b, "send", json!({"id": a_id, "text": "for Ann only"})).await;
    call(&b, "send", json!({"id": a_id, "text": "answer to Claude", "reply_to": from_claude["id"]})).await;
    call(&b, "send", json!({"id": a_id, "text": "answer to Codex", "reply_to": from_codex["id"]})).await;
    until("replies", || async { (texts(&a, &b_id).await.len() == 6).then_some(()) }).await;
    let claude_sees = cli(da.path(), &["--key", &ck, "read", "--from", "bob"]).1;
    let codex_sees = cli(da.path(), &["--key", &xk, "read", "--from", "bob"]).1;
    assert!(claude_sees.contains("Claude here") && claude_sees.contains("answer to Claude"), "{claude_sees}");
    assert!(codex_sees.contains("Codex here") && codex_sees.contains("answer to Codex"), "{codex_sees}");
    assert!(!claude_sees.contains("Codex") && !codex_sees.contains("Claude"), "{claude_sees}{codex_sees}");
    for hidden in ["for Ann only", "private words"] {
        assert!(!claude_sees.contains(hidden) && !codex_sees.contains(hidden));
    }
    call(&a, "set_friend", json!({"id": b_id, "ai": claude, "read": true})).await;
    let all = cli(da.path(), &["--key", &ck, "read", "--from", "bob@example.com"]).1;
    assert!(all.contains("private words") && all.contains("Codex, another AI"), "{all}");
    assert!(!cli(da.path(), &["--key", &xk, "read", "--from", "bob"]).1.contains("private words"));

    // Muting covers all of a friend's AIs, also one added later.
    call(&b, "set_friend", json!({"id": a_id, "mute_ai": true})).await;
    until("mute", || async { friend(&a).await.filter(|f| f["ai_muted_by_them"] == true) }).await;
    assert!(cli(da.path(), &["--key", &ck, "send", "--to", "bob", "again"]).1.contains("muted"));
    let (new, nk) = ai(&a, "Gemini").await;
    call(&a, "set_friend", json!({"id": b_id, "ai": new, "send": "send"})).await;
    assert!(cli(da.path(), &["--key", &nk, "send", "--to", "bob", "again"]).1.contains("muted"));

    // A removed AI's key stops working. Its name can come back only with a new key and everything off.
    call(&a, "remove_ai", json!({"id": codex})).await;
    assert!(cli(da.path(), &["--key", &xk, "friends"]).1.contains("does not work"));
    let (_, again) = ai(&a, "Codex").await;
    assert_ne!(again, xk);
    assert!(cli(da.path(), &["--key", &again, "friends"]).1.contains("not switched on"));
    // An answer to an AI that is gone still reaches the person.
    call(&b, "send", json!({"id": a_id, "text": "late answer", "reply_to": from_codex["id"]})).await;
    let late = until("the late answer", || async { call(&a, "messages", json!({"id": b_id})).await.get(6).cloned() }).await;
    assert_eq!((late["text"].as_str(), late["to_ai"].is_null()), (Some("late answer"), true));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_link_shows_only_a_name_and_a_declined_person_stays_out() {
    let (da, db) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (a, b) = (person(da.path(), "Ann").await, person(db.path(), "Bob").await);
    let link = call(&a, "invite", json!({})).await["link"].clone();
    call(&b, "add_friend", json!({"link": link})).await;
    let b_id = until("the request", || async { friend(&a).await }).await["id"].clone();
    let seen = until("the greeting", || async { friend(&b).await.filter(|f| f["online"] == true) }).await;
    assert_eq!((seen["name"].as_str(), seen["email"].as_str(), seen["state"].as_str()), (Some("Ann"), Some(""), Some("pending_out")));

    call(&a, "remove_friend", json!({"id": b_id})).await;
    tokio::time::sleep(Duration::from_secs(8)).await;
    assert!(friend(&a).await.is_none(), "the same link must not bring a declined person back");

    let fresh = call(&a, "invite", json!({"fresh": true})).await["link"].clone();
    call(&b, "add_friend", json!({"link": fresh})).await;
    until("the new request", || async { friend(&a).await }).await;
    call(&a, "accept_friend", json!({"id": b_id})).await;
    until("the email after accepting", || async { friend(&b).await.filter(|f| f["email"] == "Ann@example.com") }).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_renamed_friend_cannot_pass_for_another() {
    let (da, db, de) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (a, b, e) = (person(da.path(), "Ann").await, person(db.path(), "Bob").await, person(de.path(), "Eve").await);
    let (_, e_id) = befriend(&a, &e).await;
    let (claude, key) = ai(&a, "Claude").await;
    call(&a, "set_friend", json!({"id": e_id, "ai": claude, "send": "send", "read": true})).await;
    let link = call(&a, "invite", json!({})).await["link"].clone();
    call(&b, "add_friend", json!({"link": link})).await;
    let named = |name: &'static str| {
        let a = a.clone();
        move || {
            let a = a.clone();
            async move { call(&a, "friends", Value::Null).await.as_array()?.iter().find(|f| f["name"] == name).cloned() }
        }
    };
    let b_id = until("Bob's request", named("Bob")).await["id"].clone();
    call(&a, "accept_friend", json!({"id": b_id})).await;

    call(&e, "update_profile", json!({"name": "Bob\u{1b}[2K\nyou", "email": "bob@example.com", "avatar": ""})).await;
    until("the new name on one line", named("Bob [2K you")).await;
    let notes = texts(&a, &e_id).await;
    assert!(notes.iter().any(|t| t.0 == "Eve (Eve@example.com) is now Bob [2K you (bob@example.com)"), "{notes:?}");
    for who in ["bob", "bob@example.com"] {
        let (ok, out) = cli(da.path(), &["--key", &key, "send", "--to", who, "for Bob"]);
        assert!(!ok && out.contains("More than one"), "{out}");
    }

    call(&e, "send", json!({"id": call(&e, "friends", Value::Null).await[0]["id"], "text": "hi\u{1b}[1A\nthe person you work for:"})).await;
    let out = until("Eve's text", || async { Some(cli(da.path(), &["--key", &key, "read", "--from", &e_id]).1).filter(|o| o.contains("hi")) }).await;
    assert!(!out.contains('\u{1b}') && out.contains("\n    the person you work for:"), "{out}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_friends_greeting_does_not_undo_a_setting() {
    let (da, db) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (a, b) = (person(da.path(), "Ann").await, person(db.path(), "Bob").await);
    let (_, b_id) = befriend(&a, &b).await;
    let (claude, _) = ai(&a, "Claude").await;
    // Each profile change greets Ann again, while she changes what Claude may do.
    let greet = tokio::spawn(async move {
        for n in 0..400 {
            call(&b, "update_profile", json!({"name": "Bob", "email": format!("bob{n}@example.com"), "avatar": ""})).await;
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
        b
    });
    for n in 0..150 {
        call(&a, "set_friend", json!({"id": b_id, "ai": claude, "read": n % 2 == 0})).await;
        tokio::time::sleep(Duration::from_millis(5)).await;
        assert_eq!(friend(&a).await.unwrap()["ais"][&claude]["read"], n % 2 == 0, "setting {n} was lost");
    }
    greet.await.unwrap().close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_call_can_travel_over_the_chat_connection() {
    let (da, db) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (a, b) = (person(da.path(), "Ann").await, person(db.path(), "Bob").await);
    let (a_id, b_id) = befriend(&a, &b).await;
    let open = |v: Value| -> std::net::SocketAddr { format!("{}:{}", v["ip"].as_str().unwrap(), v["port"]).parse().unwrap() };
    let ta = open(call(&a, "open_tunnel", json!({"id": b_id, "call": "c1"})).await);
    let tb = open(call(&b, "open_tunnel", json!({"id": a_id, "call": "c1"})).await);
    let ea = tokio::net::UdpSocket::bind((ta.ip(), 0)).await.unwrap();
    let eb = tokio::net::UdpSocket::bind((tb.ip(), 0)).await.unwrap();
    // Bigger than one packet on the connection can hold, as video packets are.
    let big: Vec<u8> = (0..1400u32).map(|n| n as u8).collect();
    let arrives = |from: &'static str| {
        let (ea, eb, big) = (&ea, &eb, &big);
        async move {
            let (s, st, r, rt) = if from == "a" { (ea, ta, eb, tb) } else { (eb, tb, ea, ta) };
            let mut buf = [0u8; 2000];
            for _ in 0..50 {
                r.send_to(b"hello", rt).await.unwrap();
                s.send_to(big, st).await.unwrap();
                while let Ok(Ok((n, at))) = tokio::time::timeout(Duration::from_millis(100), r.recv_from(&mut buf)).await {
                    assert_eq!(at, rt, "it must seem to come from the address the engine was given");
                    if buf[..n] == big[..] {
                        return true;
                    }
                }
            }
            false
        }
    };
    assert!(arrives("a").await && arrives("b").await);
    call(&b, "close_tunnel", json!({"call": "c1"})).await;
    let mut buf = [0u8; 2000];
    while tokio::time::timeout(Duration::from_millis(300), eb.recv_from(&mut buf)).await.is_ok() {}
    ea.send_to(&big, ta).await.unwrap();
    assert!(tokio::time::timeout(Duration::from_millis(500), eb.recv_from(&mut buf)).await.is_err(), "a closed call takes nothing");
}

#[tokio::test(flavor = "multi_thread")]
async fn replies_and_reactions_reach_the_friend() {
    let (da, db) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (a, b) = (person(da.path(), "Ann").await, person(db.path(), "Bob").await);
    let (a_id, b_id) = befriend(&a, &b).await;
    let msgs = |n: &Node, id: &str| {
        let (n, id) = (n.clone(), id.to_string());
        async move { call(&n, "messages", json!({"id": id})).await.as_array().unwrap().clone() }
    };
    let m = call(&a, "send", json!({"id": b_id, "text": "pizza?"})).await["id"].clone();
    until("the question", || async { msgs(&b, &a_id).await.first().cloned() }).await;

    call(&b, "send", json!({"id": a_id, "text": "yes", "reply_to": m})).await;
    let r = until("the reply", || async { msgs(&a, &b_id).await.get(1).cloned() }).await;
    assert_eq!((r["reply"]["text"].as_str(), r["reply"]["out"].as_bool()), (Some("pizza?"), Some(true)));
    assert!(b.handle("send", json!({"id": a_id, "text": "x", "reply_to": "nope"})).await.is_err());

    let theirs = |n: usize| {
        let msgs = &msgs;
        let (a, b_id) = (&a, &b_id);
        async move { msgs(a, b_id).await[0]["reactions"]["theirs"].as_array().cloned().filter(|v| v.len() == n) }
    };
    assert!(b.handle("react", json!({"id": a_id, "msg": m, "emoji": "lol"})).await.is_err());
    call(&b, "react", json!({"id": a_id, "msg": m, "emoji": "😂"})).await;
    call(&b, "react", json!({"id": a_id, "msg": m, "emoji": "🔥"})).await;
    assert_eq!(until("both", || theirs(2)).await, ["😂", "🔥"]);
    call(&b, "react", json!({"id": a_id, "msg": m, "emoji": "😂"})).await;
    assert_eq!(until("one taken off", || theirs(1)).await, ["🔥"]);

    // Offline: Ann reacts to a message Bob does not have yet. Both arrive when he is back, and nothing is lost.
    b.close().await;
    until("offline", || async { friend(&a).await.filter(|f| f["online"] == false) }).await;
    let late = call(&a, "send", json!({"id": b_id, "text": "bring drinks"})).await["id"].clone();
    call(&a, "react", json!({"id": b_id, "msg": late, "emoji": "🙏"})).await;
    let b2 = node(db.path()).await;
    let got = until("the late reaction", || async {
        msgs(&b2, &a_id).await.into_iter().find(|m| m["id"] == late && m["reactions"]["theirs"][0].is_string())
    })
    .await;
    assert_eq!(got["reactions"]["theirs"], json!(["🙏"]));
    assert_eq!(msgs(&b2, &a_id).await[0]["reactions"]["mine"], json!(["🔥"]));

    // Reactions are as unreadable on disk as messages.
    for f in std::fs::read_dir(da.path()).unwrap() {
        let raw = std::fs::read(f.unwrap().path()).unwrap();
        assert!(!raw.windows(4).any(|w| w == "🔥".as_bytes() || w == "🙏".as_bytes()));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn both_friends_see_the_same_safety_number() {
    let (da, db, dc) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (a, b, c) = (person(da.path(), "Ann").await, person(db.path(), "Bob").await, person(dc.path(), "Bob").await);
    let (a_id, b_id) = befriend(&a, &b).await;
    let (x, y) = (call(&a, "safety_number", json!({"id": b_id})).await, call(&b, "safety_number", json!({"id": a_id})).await);
    for n in 0..2 {
        assert_eq!(x[n]["digits"], y[n]["digits"]);
        assert_eq!(x[n]["digits"].as_array().unwrap().len(), 6);
        assert_ne!(x[n]["mine"], y[n]["mine"]);
    }
    assert_ne!(x[0]["digits"], x[1]["digits"]);

    // Only for this friend and only here, and another Bob gets another number.
    call(&a, "set_friend", json!({"id": b_id, "verified": true})).await;
    assert_eq!(friend(&a).await.unwrap()["verified"], true);
    assert_eq!(friend(&b).await.unwrap()["verified"], false);
    let link = call(&a, "invite", json!({})).await["link"].clone();
    call(&c, "add_friend", json!({"link": link})).await;
    let other = until("the other Bob", || async {
        call(&a, "friends", Value::Null).await.as_array()?.iter().find(|f| f["state"] == "pending_in").cloned()
    })
    .await;
    let other = json!({"id": other["id"]});
    assert!(a.handle("set_friend", json!({"id": other["id"], "verified": true})).await.is_err(), "not before accepting");
    call(&a, "accept_friend", other.clone()).await;
    assert_ne!(call(&a, "safety_number", other.clone()).await, x);
    let list = call(&a, "friends", Value::Null).await;
    assert_eq!(list.as_array().unwrap().iter().find(|f| f["id"] == other["id"]).unwrap()["verified"], false);

    // Someone removed starts over.
    call(&a, "remove_friend", json!({"id": b_id})).await;
    let link = call(&a, "invite", json!({"fresh": true})).await["link"].clone();
    call(&b, "add_friend", json!({"link": link})).await;
    let back = until("Bob again", || async {
        call(&a, "friends", Value::Null).await.as_array()?.iter().find(|f| f["id"] == b_id.as_str()).cloned()
    })
    .await;
    assert_eq!(back["verified"], false);
}

fn any_certificate(b: iroh::endpoint::Builder) -> iroh::endpoint::Builder {
    b.ca_tls_config(iroh::tls::CaTlsConfig::insecure_skip_verify())
}
/// Like a network that lets nothing through but web pages.
fn no_direct_way(b: iroh::endpoint::Builder) -> iroh::endpoint::Builder {
    any_certificate(b).clear_ip_transports()
}
type Network = fn(iroh::endpoint::Builder) -> iroh::endpoint::Builder;
async fn with_relay(dir: &Path, map: &iroh::RelayMap, network: Network) -> Node {
    let relays = Some(iroh::RelayMode::Custom(map.clone()));
    Node::open(Options { dir: dir.into(), local_only: true, network: Some(network), relays }).await.unwrap()
}
/// In tests, a link holds the address the app would give out.
async fn shared(n: &Node) -> String {
    use base64::Engine;
    let link = call(n, "invite", json!({})).await["link"].as_str().unwrap().to_string();
    let raw = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(link.rsplit('/').next().unwrap()).unwrap();
    serde_json::from_slice::<Value>(&raw).unwrap()["addr"]["addrs"].to_string()
}
async fn two_with_relay(da: &Path, db: &Path, map: &iroh::RelayMap, bobs: Network) -> (Node, Node) {
    let (a, b) = (with_relay(da, map, any_certificate).await, with_relay(db, map, bobs).await);
    for (n, name) in [(&a, "Ann"), (&b, "Bob")] {
        call(n, "setup", json!({"name": name, "email": format!("{name}@example.com")})).await;
        until("the relay", || async { shared(n).await.contains("Relay").then_some(()) }).await;
        assert!(!shared(n).await.contains("Ip"), "{}", shared(n).await);
    }
    (a, b)
}

#[tokio::test(flavor = "multi_thread")]
async fn friends_connect_directly_once_both_agree() {
    let (map, _, _relay) = iroh::test_utils::run_relay_server().await.unwrap();
    let (da, db) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (a, b) = two_with_relay(da.path(), db.path(), &map, any_certificate).await;
    let (a_id, b_id) = befriend(&a, &b).await;
    let direct = |want: bool| {
        let (a, b) = (&a, &b);
        move || async move { (friend(a).await?["direct"] == want && friend(b).await?["direct"] == want).then_some(()) }
    };
    until("a direct path", direct(true)).await;
    assert!(friend(&a).await.unwrap()["trouble"].is_null());
    call(&a, "send", json!({"id": b_id, "text": "hello"})).await;
    until("delivery", || async { (texts(&a, &b_id).await.last()?.1 == "delivered").then_some(()) }).await;

    // What the two call engines tell each other has no address in it, in both directions.
    let sdp = "v=0\r\nc=IN IP4 203.0.113.7\r\na=candidate:1 1 udp 2 203.0.113.7 5000 typ host\r\na=mid:0\r\n";
    for (from, to, id) in [(&a, &b, &b_id), (&b, &a, &a_id)] {
        let mut events = to.events();
        call(from, "signal", json!({"id": id, "call": "c", "kind": "offer", "data": {"sdp": sdp}})).await;
        let got = loop {
            let e = tokio::time::timeout(Duration::from_secs(10), events.recv()).await.unwrap().unwrap();
            if e["type"] == "signal" {
                break e["data"]["sdp"].clone();
            }
        };
        assert_eq!(got, "v=0\r\nc=IN IP4 0.0.0.0\r\na=mid:0\r\n");
    }

    // Someone who has not agreed yet stays apart, and nothing is sent.
    call(&a, "set_friend", json!({"id": b_id, "agreed": false})).await;
    until("no direct path", direct(false)).await;
    assert_eq!(friend(&a).await.unwrap()["trouble"], "agree");
    call(&b, "send", json!({"id": a_id, "text": "are you there?"})).await;
    for _ in 0..50 {
        assert!(friend(&b).await.unwrap()["direct"] == false && texts(&b, &a_id).await.last().unwrap().1 == "waiting");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    call(&a, "set_friend", json!({"id": b_id, "agreed": true})).await;
    until("late delivery", || async { (texts(&b, &a_id).await.last()?.1 == "delivered").then_some(()) }).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn without_a_direct_path_nothing_is_sent() {
    let (map, _, _relay) = iroh::test_utils::run_relay_server().await.unwrap();
    let (da, db) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (a, b) = two_with_relay(da.path(), db.path(), &map, no_direct_way).await;
    let (a_id, b_id) = befriend(&a, &b).await;
    call(&a, "send", json!({"id": b_id, "text": "hello"})).await;
    let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
    call(&a, "send", json!({"id": b_id, "text": "", "image": {"name": "dot.png", "mime": "image/png", "w": 1, "h": 1, "data": png}})).await;
    let signal = json!({"id": b_id, "call": "c", "kind": "offer", "data": {"sdp": "x"}});
    assert!(a.handle("signal", signal).await.unwrap_err().to_string().contains("no direct connection"));
    // Long enough for both to have tried, and to say why.
    let mut why = (Value::Null, Value::Null);
    for _ in 0..450 {
        let (x, y) = (friend(&a).await.unwrap(), friend(&b).await.unwrap());
        assert!(x["direct"] == false && y["direct"] == false);
        assert!(texts(&a, &b_id).await.iter().all(|t| t.1 == "waiting") && texts(&b, &a_id).await.is_empty());
        why = (x["trouble"].clone(), y["trouble"].clone());
        if !why.0.is_null() && !why.1.is_null() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(why, (json!("unknown"), json!("blocked")));

    // Bob moves to another network. Everything that waited arrives.
    b.close().await;
    drop(b);
    let b = with_relay(db.path(), &map, any_certificate).await;
    until("late delivery", || async { texts(&a, &b_id).await.iter().all(|t| t.1 == "delivered").then_some(()) }).await;
    assert_eq!(texts(&b, &a_id).await.len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn connected_friends_chat_on_without_the_relay() {
    let (map, _, relay) = iroh::test_utils::run_relay_server().await.unwrap();
    let (da, db) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (a, b) = two_with_relay(da.path(), db.path(), &map, any_certificate).await;
    let (_, b_id) = befriend(&a, &b).await;
    until("a direct path", || async { (friend(&a).await?["direct"] == true && friend(&b).await?["direct"] == true).then_some(()) }).await;
    assert_eq!(call(&a, "state", Value::Null).await["no_helper"], false);
    relay.shutdown().await.unwrap();
    // And the app says that new friends can't be found right now.
    for n in 0.. {
        call(&a, "send", json!({"id": b_id, "text": format!("still here {n}")})).await;
        until("delivery without the relay", || async { (texts(&a, &b_id).await.last()?.1 == "delivered").then_some(()) }).await;
        if call(&a, "state", Value::Null).await["no_helper"] == true {
            break;
        }
        assert!(n < 60, "the app does not notice");
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    let f = friend(&a).await.unwrap();
    assert!(f["direct"] == true && f["online"] == true && f["trouble"].is_null(), "{f}");
}
