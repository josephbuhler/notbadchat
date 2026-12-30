//! One person's NotBadChat: identity, friends, delivery, and the commands the window calls.
use crate::{
    checks::{self, clean},
    crypto,
    direct::{Direct, Directs},
    hide,
    net::{self, ALPN, MAX_STRANGERS, STRANGER_WINDOW, MAX_IMAGE, MAX_REACTIONS, MAX_TEXT, Peer, Wire, WireMsg},
    store::{Ai, AiLabel, AiSend, Author, Body, Friend, FriendState, ImageInfo, Message, MsgState, Profile, Reaction, Store},
    relays,
    tunnel::Tunnel,
};
use anyhow::{Context, Result, anyhow, bail, ensure};
use base64::{Engine, engine::general_purpose::{STANDARD as B64, URL_SAFE_NO_PAD as B64URL}};
use iroh::{
    Endpoint, EndpointAddr, EndpointId, RelayMode, SecretKey,
    address_lookup::{DnsAddressLookup, PkarrPublisher, PkarrResolver},
    endpoint::{Builder, PortmapperConfig, QuicTransportConfig, default_relay_mode, presets},
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::sync::broadcast;

const DB: &str = "notbadchat.db";
/// The whole backup is locked. The first kind locked only the key and the words, so times and senders could be changed.
const BACKUP_MAGIC: &[u8] = b"NOTBADCHAT-BACKUP-2";
const OLD_BACKUP_MAGIC: &[u8] = b"NOTBADCHAT-BACKUP-1";
/// Friend requests that may wait at once, and messages of one AI to one friend that may wait for approval.
const MAX_REQUESTS: usize = 20;
/// Connections that have not said who they are yet.
const MAX_GREETING: usize = 64;
const MAX_APPROVALS: usize = 5;
/// Calls from one friend that may ring within half a minute.
const MAX_RINGS: usize = 3;
const LINK: &str = "notbadchat://add/";

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

pub fn default_dir() -> PathBuf {
    std::env::var_os("NOTBADCHAT_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| dirs::data_local_dir().unwrap_or_else(|| ".".into()).join("NotBadChat"))
}

#[derive(Clone, Default)]
pub struct Options {
    pub dir: PathBuf,
    /// Tests only: no relays and no address lookup. Invite links then carry the address.
    pub local_only: bool,
    /// Tests only: a last change to the network, such as a relay on this computer.
    pub network: Option<fn(Builder) -> Builder>,
    /// Tests only: the relays to use.
    pub relays: Option<RelayMode>,
}

pub struct Inner {
    pub opts: Options,
    store: Mutex<Option<Store>>,
    /// Why the history that is here can't be opened. Only a backup helps then.
    locked: Mutex<Option<&'static str>>,
    pub endpoint: Mutex<Option<Endpoint>>,
    pub directs: Directs,
    pub peers: Mutex<HashMap<String, Vec<Peer>>>,
    /// Held while a friend is read, changed and saved. Otherwise a greeting that arrives at the same moment
    /// could undo a block or a setting.
    editing: Mutex<()>,
    sending: Mutex<HashMap<(String, String), (usize, Instant)>>,
    dials: Mutex<HashMap<String, (u32, Instant)>>,
    tunnel: Mutex<Option<Tunnel>>,
    /// Open connections: how many each person has, and room for people who are not friends.
    places: Mutex<HashMap<String, usize>>,
    strangers: Arc<tokio::sync::Semaphore>,
    rings: Mutex<HashMap<String, Vec<Instant>>>,
    events: broadcast::Sender<Value>,
}

impl Options {
    fn relay_mode(&self) -> RelayMode {
        self.relays.clone().unwrap_or(if self.local_only { RelayMode::Disabled } else { default_relay_mode() })
    }
}

/// Held while a connection is open.
pub struct Place {
    inner: Arc<Inner>,
    id: String,
    _stranger: Option<tokio::sync::OwnedSemaphorePermit>,
}
impl Drop for Place {
    fn drop(&mut self) {
        let mut p = lock(&self.inner.places);
        if let Some(n) = p.get_mut(&self.id) {
            *n -= 1;
            if *n == 0 {
                p.remove(&self.id);
            }
        }
    }
}

/// A usable reference to the open store.
pub struct StoreRef<'a>(MutexGuard<'a, Option<Store>>);
impl std::ops::Deref for StoreRef<'_> {
    type Target = Store;
    fn deref(&self) -> &Store {
        self.0.as_ref().expect("commands check that setup is done first")
    }
}

#[derive(Clone)]
pub struct Node(pub(crate) Arc<Inner>);

#[derive(Serialize, Deserialize)]
struct Invite {
    id: String,
    name: String,
    token: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    addr: Option<Value>,
}

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn arg<T: DeserializeOwned>(a: &Value, k: &str) -> Result<T> {
    serde_json::from_value(a.get(k).cloned().unwrap_or(Value::Null)).with_context(|| format!("missing or wrong \"{k}\""))
}

pub fn check_ai_name(name: &str) -> Result<String> {
    let name = clean(name).trim().to_string();
    ensure!(!name.is_empty() && name.chars().count() <= 24, "Give the AI a name of up to 24 letters");
    Ok(name)
}

const MAX_AIS: usize = 8;
/// How many colors the window has for AIs, Claude's included.
const AI_COLORS: u8 = 5;

fn new_ai(name: String, others: &[Ai]) -> Ai {
    let color = if name.eq_ignore_ascii_case("claude") {
        0
    } else {
        (1..AI_COLORS).min_by_key(|c| others.iter().filter(|a| a.label.color == *c).count()).unwrap_or(1)
    };
    // Hex, so the key is safe in any shell.
    let key = crypto::random::<16>().iter().map(|b| format!("{b:02x}")).collect();
    Ai { label: AiLabel { id: B64URL.encode(crypto::random::<9>()), name, color }, key }
}

/// The person's own profile, with a reason when something is wrong.
fn check_profile(p: &Profile) -> Result<Profile> {
    let name = checks::name(&p.name).context("Enter a name of up to 60 letters")?;
    let email = checks::email(&p.email).context("Enter an email address")?;
    ensure!(checks::photo(&p.avatar), "Choose another photo. That one can't be used");
    Ok(Profile { name, email, avatar: p.avatar.clone() })
}

impl Inner {
    pub fn store(&self) -> StoreRef<'_> {
        StoreRef(lock(&self.store))
    }
    pub fn emit(&self, v: Value) {
        let _ = self.events.send(v);
    }
    pub fn friend(&self, id: &str) -> Result<Option<Friend>> {
        self.store().friend(id)
    }
    pub fn is_friend(&self, id: &str) -> bool {
        matches!(self.friend(id), Ok(Some(f)) if f.state == FriendState::Friend)
    }
    /// None when this person, or all strangers together, have too many connections open.
    pub fn take_place(self: &Arc<Self>, id: &str) -> Option<Place> {
        let known = matches!(self.friend(id), Ok(Some(f)) if matches!(f.state, FriendState::Friend | FriendState::PendingOut));
        let _stranger = if known { None } else { Some(self.strangers.clone().try_acquire_owned().ok()?) };
        let mut p = lock(&self.places);
        let n = p.entry(id.into()).or_default();
        if *n >= net::MAX_EACH {
            return None;
        }
        *n += 1;
        drop(p);
        Some(Place { inner: self.clone(), id: id.into(), _stranger })
    }
    /// False when this friend's calls come so fast that nobody could do anything else.
    pub fn may_ring(&self, id: &str) -> bool {
        let mut r = lock(&self.rings);
        let v = r.entry(id.into()).or_default();
        v.retain(|t| t.elapsed() < Duration::from_secs(30));
        let ok = v.len() < MAX_RINGS;
        if ok {
            v.push(Instant::now());
        }
        ok
    }
    /// The addresses of this friend we are willing to contact.
    pub fn usable(&self, a: EndpointAddr, ip: bool) -> EndpointAddr {
        relays::usable(a, &self.opts.relay_mode().relay_map(), ip || self.opts.relays.is_none() && self.opts.local_only, self.opts.local_only)
    }
    fn need(&self, id: &str) -> Result<Friend> {
        self.friend(id)?.context("That friend is not in your list")
    }
    fn need_friend(&self, id: &str) -> Result<Friend> {
        let f = self.need(id)?;
        ensure!(f.state == FriendState::Friend, "You are not connected as friends yet");
        Ok(f)
    }
    fn me(&self) -> Result<Profile> {
        self.store().get("profile")?.context("Set up NotBadChat first")
    }
    /// The person's AIs. Everyone starts with Claude, which can do nothing until it is switched on.
    pub fn ais(&self) -> Result<Vec<Ai>> {
        let s = self.store();
        if let Some(v) = s.get("ais")? {
            return Ok(v);
        }
        let v = vec![new_ai("Claude".into(), &[])];
        s.set("ais", &v)?;
        Ok(v)
    }
    /// The direct connection to this friend. Chats and calls use no other, so without one they wait.
    pub fn peer(&self, id: &str) -> Option<Peer> {
        lock(&self.peers).get(id)?.iter().rev().find(|p| p.direct()).cloned()
    }
    /// The connection for introductions, there for as long as both are online. It carries greetings and nothing else.
    pub fn first_peer(&self, id: &str) -> Option<Peer> {
        lock(&self.peers).get(id)?.iter().rev().find(|p| !p.second).cloned()
    }
    pub fn with_tunnel<T>(&self, f: impl FnOnce(&mut Option<Tunnel>) -> T) -> T {
        f(&mut lock(&self.tunnel))
    }
    pub fn set_tunnel(&self, t: Option<Tunnel>) {
        *lock(&self.tunnel) = t;
    }
    pub fn drop_peer(&self, id: &str, stable: usize) {
        let mut p = lock(&self.peers);
        if let Some(v) = p.get_mut(id) {
            v.retain(|p| p.conn.stable_id() != stable);
            if v.is_empty() {
                p.remove(id);
            }
        }
        drop(p);
        self.emit(json!({"type": "friends"}));
    }

    pub fn hello(&self, id: &str) -> Result<Wire> {
        let f = self.need(id)?;
        let direct = self.our_direct(&f);
        let mut addr = lock(&self.endpoint).as_ref().map(|e| serde_json::to_value(e.addr())).transpose()?;
        let mut profile = self.me()?;
        // Until we accept, someone who only holds our link learns the name that was in it and nothing more.
        if f.state == FriendState::PendingIn {
            profile = Profile { name: profile.name, ..Default::default() };
            addr = None;
        }
        Ok(Wire::Hello {
            profile,
            addr,
            accepted: f.state == FriendState::Friend,
            token: f.token,
            mute_ai: f.mute_ai,
            reacts: true,
            directs: true,
            direct,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn on_hello(
        self: &Arc<Self>, id: &str, peer: &Peer, profile: Profile, addr: Option<Value>, accepted: bool,
        token: String, mute_ai: bool, reacts: bool, directs: bool, direct: Option<Direct>,
    ) -> Result<()> {
        let invite: Option<String> = self.store().get("invite")?;
        let holds_invite = !token.is_empty() && invite.as_deref() == Some(token.as_str());
        let editing = lock(&self.editing);
        let known = self.friend(id)?;
        let before = known.as_ref().map(|f| f.state);
        if before.is_none() && holds_invite && self.declined()?.contains(&format!("{id} {token}")) {
            bail!("declined");
        }
        // Someone who has not accepted us yet sends only a name. Keep what we have.
        let profile = match &known {
            Some(f) if !accepted && profile.email.is_empty() => f.profile.clone(),
            _ => checks::theirs(&profile).context("no name")?,
        };
        let mut f = known.unwrap_or_else(|| Friend { id: id.into(), ..Default::default() });
        // A friend can rename themselves at any time, so leave a trace in the chat.
        let renamed = before == Some(FriendState::Friend) && (&f.profile.name, &f.profile.email) != (&profile.name, &profile.email);
        if renamed {
            let who = |p: &Profile| format!("{} ({})", p.name, p.email);
            self.add_note(id, format!("{} is now {}", who(&f.profile), who(&profile)))?;
        }
        f.state = match before {
            Some(FriendState::Blocked) => bail!("blocked"),
            Some(FriendState::PendingOut) if accepted || holds_invite => FriendState::Friend,
            Some(s) => s,
            None if holds_invite => {
                let waiting = self.store().friends()?.iter().filter(|f| f.state == FriendState::PendingIn).count();
                ensure!(waiting < MAX_REQUESTS, "too many requests");
                FriendState::PendingIn
            }
            None => bail!("not invited"),
        };
        f.profile = profile;
        if f.state == FriendState::PendingIn {
            // Not shown yet. It comes again once we accept.
            f.profile.avatar.clear();
        }
        f.ai_muted_by_them = mute_ai;
        f.reacts = Some(reacts);
        f.directs = Some(directs);
        // Only keep an address that belongs to this very friend, and only what we would use of it.
        if f.state == FriendState::Friend
            && let Some(a) = addr
            && let Ok(a) = serde_json::from_value::<EndpointAddr>(a)
            && a.id == peer.conn.remote_id()
        {
            f.addr = Some(serde_json::to_value(self.usable(a, false))?);
        }
        self.store().save_friend(&f)?;
        if f.state == FriendState::Friend {
            peer.is_friend_now();
        }
        {
            let mut peers = lock(&self.peers);
            let v = peers.entry(id.into()).or_default();
            if !v.iter().any(|p| p.conn.stable_id() == peer.conn.stable_id()) {
                v.push(peer.clone());
            }
        }
        // Only now, so a block that comes next also finds and closes this connection.
        if !peer.second {
            self.their_direct(&f, &peer.conn.remote_id(), direct);
            lock(&self.dials).remove(id);
        }
        drop(editing);
        // A stranger with our invite gets our greeting only now. A new friend learns that we accepted.
        if before.is_none() || before != Some(f.state) {
            peer.send(self.hello(id)?);
        }
        if before.is_none() {
            self.emit(json!({"type": "request", "peer": id, "from": f.profile.name}));
        }
        self.emit(json!({"type": "friends"}));
        self.flush(id);
        Ok(())
    }

    /// Requests we turned down, as "id token". The same link does not bring them back. A new link does.
    fn declined(&self) -> Result<Vec<String>> {
        Ok(self.store().get("declined")?.unwrap_or_default())
    }

    fn decline(&self, id: &str) -> Result<()> {
        let Some(token) = self.store().get::<String>("invite")? else { return Ok(()) };
        let mut v = self.declined()?;
        // Requests made with older links are refused anyway.
        v.retain(|d| d.ends_with(&format!(" {token}")));
        v.push(format!("{id} {token}"));
        self.store().set("declined", &v)
    }

    fn add_note(&self, id: &str, text: String) -> Result<()> {
        let body = Body { author: Author::Note, text, ..Default::default() };
        let m = Message { peer: id.into(), id: B64URL.encode(crypto::random::<16>()), ts: now(), out: true, state: MsgState::Read, body };
        self.store().add_message(&m, None)?;
        self.emit(json!({"type": "messages", "peer": id}));
        Ok(())
    }

    pub fn broadcast_hello(&self, only: Option<&str>) {
        let ids: Vec<String> = lock(&self.peers).keys().filter(|id| only.is_none_or(|o| o == id.as_str())).cloned().collect();
        for id in ids {
            if let (Some(p), Ok(h)) = (self.first_peer(&id), self.hello(&id)) {
                p.send(h);
            }
        }
    }

    /// Sends everything that is waiting for this friend, if they are online.
    pub fn flush(self: &Arc<Self>, id: &str) {
        let Some(peer) = self.peer(id) else { return };
        let Ok(Some(f)) = self.friend(id) else { return };
        if f.state != FriendState::Friend {
            return;
        }
        // Resend on a new connection, or when an answer is long overdue.
        let due = |what: String| {
            let mut s = lock(&self.sending);
            let (k, c) = ((id.to_string(), what), peer.conn.stable_id());
            if s.get(&k).is_some_and(|(conn, at)| *conn == c && at.elapsed() < Duration::from_secs(120)) {
                return false;
            }
            s.insert(k, (c, Instant::now()));
            true
        };
        if f.reacts == Some(true) {
            let unsent = self.store().unsent_reactions(id).unwrap_or_default();
            for r in unsent {
                if !peer.has_room() {
                    return;
                }
                if due(format!("react/{}/{}", r.msg, r.rev)) {
                    peer.send(Wire::React { msg: r.msg, rev: r.rev, emoji: r.emoji });
                }
            }
        }
        let Ok(waiting) = self.store().in_state(id, MsgState::Waiting) else { return };
        for m in waiting {
            // Switched off while this one was waiting.
            if m.body.ai.as_ref().is_some_and(|a| f.access(a).send == AiSend::Off) {
                continue;
            }
            if !peer.has_room() {
                return;
            }
            if !due(m.id.clone()) {
                continue;
            }
            let w = WireMsg {
                id: m.id.clone(),
                ts: m.ts,
                ai: m.body.ai,
                text: m.body.text,
                to_ai: m.body.to_ai.map(|a| a.id),
                image: m.body.image,
                reply_to: m.body.reply_to,
            };
            if w.image.is_none() {
                peer.send(Wire::Msg(w));
                continue;
            }
            let (inner, peer) = (self.clone(), peer.clone());
            tokio::spawn(async move {
                let bytes = inner.store().image(&m.peer, &m.id);
                if let Ok(Some(b)) = bytes {
                    let _ = net::send_image(&peer, &w, &b).await;
                }
            });
        }
    }

    fn queue(self: &Arc<Self>, id: &str, body: Body, image: Option<Vec<u8>>, state: MsgState) -> Result<Message> {
        ensure!(!body.text.trim().is_empty() || image.is_some(), "Write a message first");
        ensure!(body.text.chars().count() <= MAX_TEXT, "That message is too long");
        if let Some(b) = &image {
            ensure!(b.len() <= MAX_IMAGE, "Images can be up to 10 MB");
            ensure!(body.image.as_ref().is_some_and(|i| net::valid_image(i, b)), "Use a PNG, JPEG, GIF or WebP image");
        }
        let m = Message {
            peer: id.into(),
            id: B64URL.encode(crypto::random::<16>()),
            ts: now(),
            out: true,
            state,
            body,
        };
        self.store().add_message(&m, image.as_deref())?;
        self.emit(json!({"type": "messages", "peer": id}));
        self.flush(id);
        Ok(m)
    }

    async fn dial(self: Arc<Self>, f: Friend) {
        let ep = lock(&self.endpoint).clone();
        let Some(ep) = ep else { return };
        let addr = f.addr.and_then(|a| serde_json::from_value::<EndpointAddr>(a).ok()).filter(|a| a.id.to_string() == f.id);
        let Some(addr) = addr.or_else(|| f.id.parse::<EndpointId>().ok().map(EndpointAddr::new)) else { return };
        // With none left, their relay is looked up.
        let addr = self.usable(addr, false);
        if let Ok(Ok(conn)) = tokio::time::timeout(Duration::from_secs(20), ep.connect(addr, ALPN)).await {
            net::run(self, conn, None).await;
        }
    }

    /// Keeps trying friends who are offline, more slowly each time.
    async fn keep_connected(self: Arc<Self>) {
        let mut tick = tokio::time::interval(Duration::from_secs(2));
        loop {
            tick.tick().await;
            let Ok(friends) = self.store().friends() else { continue };
            self.tend_directs(&friends).await;
            for f in friends {
                if !matches!(f.state, FriendState::Friend | FriendState::PendingOut) {
                    continue;
                }
                self.flush(&f.id);
                if self.first_peer(&f.id).is_some() {
                    continue;
                }
                {
                    let mut d = lock(&self.dials);
                    let (n, next) = d.entry(f.id.clone()).or_insert((0, Instant::now()));
                    if Instant::now() < *next {
                        continue;
                    }
                    let wait = if self.opts.local_only { 3 } else { (5u64 << (*n).min(4)).min(60) };
                    *n += 1;
                    *next = Instant::now() + Duration::from_secs(wait);
                }
                tokio::spawn(self.clone().dial(f));
            }
        }
    }

    /// The connection everyone uses has no socket that could reach anyone directly. Only the relay is left, so
    /// there is no address of ours to share or to find out. `direct` is for the one in direct.rs, which nobody can look up.
    pub async fn bind(&self, key: &SecretKey, direct: bool) -> Result<Endpoint> {
        let mode = self.opts.relay_mode();
        let ours = mode.relay_map();
        let b = Endpoint::builder(presets::Minimal).relay_mode(mode);
        let b = if self.opts.local_only || direct {
            b
        } else {
            // The same as iroh's own preset, but a friend can't send us to a relay of theirs.
            b.address_lookup(PkarrPublisher::n0_dns())
                .address_lookup(relays::Checked(PkarrResolver::n0_dns(), ours.clone()))
                .address_lookup(relays::Checked(DnsAddressLookup::n0_dns(), ours))
        };
        let b = match self.opts.network {
            Some(f) => f(b),
            None => b,
        };
        // Tests without a relay have no other way.
        let b = if !direct && !(self.opts.local_only && self.opts.relays.is_none()) { b.clear_ip_transports().portmapper_config(PortmapperConfig::Disabled) } else { b };
        // Little memory for people who only connect. Friends get more, see `is_friend_now`.
        let limits = QuicTransportConfig::builder()
            .max_concurrent_bidi_streams(0u32.into())
            .max_concurrent_uni_streams(4u32.into())
            .receive_window(STRANGER_WINDOW.into())
            .build();
        b.secret_key(key.clone())
            .transport_config(limits)
            .alpns(vec![ALPN.to_vec()])
            .bind()
            .await
            .map_err(|e| anyhow!("Could not open a network connection: {e}"))
    }

    pub fn accept_on(self: Arc<Self>, ep: Endpoint, direct: bool) {
        let inner = self;
        tokio::spawn(async move {
            let greeting = Arc::new(tokio::sync::Semaphore::new(MAX_GREETING));
            while let Some(incoming) = ep.accept().await {
                let Ok(place) = greeting.clone().try_acquire_owned() else {
                    incoming.ignore();
                    continue;
                };
                let inner = inner.clone();
                tokio::spawn(async move {
                    if let Ok(Ok(conn)) = tokio::time::timeout(Duration::from_secs(20), incoming).await {
                        drop(place);
                        let owner = if direct { inner.owner_of(&conn.remote_id()) } else { None };
                        if direct && owner.is_none() {
                            return conn.close(6u32.into(), b"not now");
                        }
                        net::run(inner, conn, owner).await;
                    }
                });
            }
        });
    }

    /// A message as the window shows it, with its reactions and the message it replies to.
    fn message_view(s: &Store, m: &Message) -> Result<Value> {
        let mut v = json!(m);
        let on = |mine| Ok::<_, anyhow::Error>(s.reaction(&m.peer, &m.id, mine)?.map(|r| r.emoji).unwrap_or_default());
        v["reactions"] = json!({"mine": on(true)?, "theirs": on(false)?});
        if let Some(id) = &m.body.reply_to {
            // Null when that message is not on this computer.
            v["reply"] = json!(s.message(&m.peer, id)?.filter(|q| q.body.author != Author::Note && q.state != MsgState::Approval));
        }
        Ok(v)
    }

    /// Takes back what an AI has waiting for this friend, after the person changed what it may do.
    /// When the friend is online, there is nothing waiting that has not left already.
    fn take_back(&self, id: &str, ai: &str, now: AiSend) -> Result<()> {
        let online = self.peer(id).is_some();
        {
            let s = self.store();
            let its = |m: &Message| m.body.ai.as_ref().is_some_and(|a| a.id == ai);
            for m in s.in_state(id, MsgState::Waiting)?.into_iter().filter(|m| !online && its(m)) {
                match now {
                    AiSend::Off => s.delete_message(id, &m.id)?,
                    AiSend::Ask => drop(s.advance(id, &m.id, MsgState::Waiting, MsgState::Approval)?),
                    AiSend::Send => {}
                }
            }
            for m in s.in_state(id, MsgState::Approval)?.into_iter().filter(|m| now == AiSend::Off && its(m)) {
                s.delete_message(id, &m.id)?;
            }
        }
        self.emit(json!({"type": "messages", "peer": id}));
        Ok(())
    }

    fn waiting_view(&self, f: &Friend) -> Result<Value> {
        let (online, direct) = (self.first_peer(&f.id).is_some(), self.peer(&f.id).is_some());
        let trouble = self.trouble(f);
        let s = self.store();
        let last = s.messages(&f.id, i64::MAX, 1)?.pop();
        Ok(json!({
            "id": f.id, "state": f.state, "name": f.profile.name, "email": f.profile.email,
            "avatar": if checks::photo(&f.profile.avatar) { &f.profile.avatar } else { "" }, "ais": f.ais, "mute_ai": f.mute_ai, "ai_muted_by_them": f.ai_muted_by_them, "reacts": f.reacts,
            "online": online || direct, "direct": direct, "trouble": trouble, "agreed": f.agreed != Some(false), "verified": f.verified,
            "unread": s.count(&f.id, MsgState::Unread)?,
            "waiting": s.count(&f.id, MsgState::Waiting)?,
            "approval": s.in_state(&f.id, MsgState::Approval)?.into_iter().find_map(|m| m.body.ai).map(|a| a.name),
            "last": last,
        }))
    }
}

/// The key and the database inside a backup of either kind.
fn open_backup(data: &[u8], passphrase: &str) -> Result<(crypto::Key, Vec<u8>)> {
    const DAMAGED: &str = "That backup is damaged";
    let old = data.starts_with(OLD_BACKUP_MAGIC);
    let rest = data.strip_prefix(if old { OLD_BACKUP_MAGIC } else { BACKUP_MAGIC }).context("That is not a NotBadChat backup")?;
    let (salt, rest) = rest.split_at_checked(16).context(DAMAGED)?;
    let key = crypto::key_from_passphrase(passphrase, salt, !old)?;
    let open = |place, sealed| crypto::open(&key, place, sealed).map_err(|_| anyhow!("That password does not open this backup"));
    if old {
        let (len, rest) = rest.split_at_checked(4).context(DAMAGED)?;
        let (sealed, db) = rest.split_at_checked(u32::from_be_bytes(len.try_into()?) as usize).context(DAMAGED)?;
        return Ok((open("backup", sealed)?.try_into().map_err(|_| anyhow!(DAMAGED))?, db.to_vec()));
    }
    let all = open("backup 2", rest)?;
    let (master, db) = all.split_at_checked(32).context(DAMAGED)?;
    Ok((master.try_into()?, db.to_vec()))
}

impl Node {
    /// Opens the app. Goes online straight away when setup is already done.
    pub async fn open(opts: Options) -> Result<Self> {
        std::fs::create_dir_all(&opts.dir)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&opts.dir, std::fs::Permissions::from_mode(0o700))?;
        }
        let node = Self(Arc::new(Inner {
            store: Mutex::new(None),
            locked: Mutex::new(None),
            endpoint: Mutex::new(None),
            directs: Default::default(),
            peers: Default::default(),
            editing: Default::default(),
            sending: Default::default(),
            dials: Default::default(),
            tunnel: Default::default(),
            places: Default::default(),
            strangers: Arc::new(tokio::sync::Semaphore::new(MAX_STRANGERS)),
            rings: Default::default(),
            events: broadcast::channel(1024).0,
            opts,
        }));
        let db = node.0.opts.dir.join(DB);
        if db.exists() {
            match crypto::load_key(&node.0.opts.dir)? {
                None => *lock(&node.0.locked) = Some("Your history is here, but its key is missing from this computer's keychain."),
                Some(key) => {
                    let s = Store::open(&db, key)?;
                    match s.get::<Profile>("profile") {
                        // Never treated as a new start: that would write over the person's identity.
                        Err(_) => *lock(&node.0.locked) = Some("Your history is here, but the key in this computer's keychain does not open it."),
                        Ok(p) => {
                            *lock(&node.0.store) = Some(s);
                            if p.is_some() {
                                node.start().await?;
                            }
                        }
                    }
                }
            }
        }
        crate::cli_server::start(node.clone()).await?;
        Ok(node)
    }

    pub fn events(&self) -> broadcast::Receiver<Value> {
        self.0.events.subscribe()
    }

    async fn start(&self) -> Result<()> {
        let secret: String = self.0.store().get("secret")?.context("Your private key is missing")?;
        let secret: [u8; 32] = B64.decode(secret)?.try_into().map_err(|_| anyhow!("Your private key is damaged"))?;
        self.0.ask_again()?;
        let ep = self.0.bind(&SecretKey::from_bytes(&secret), false).await?;
        *lock(&self.0.endpoint) = Some(ep.clone());
        self.0.clone().accept_on(ep, false);
        tokio::spawn(self.0.clone().keep_connected());
        Ok(())
    }

    pub async fn close(&self) {
        let ep = lock(&self.0.endpoint).take();
        self.0.end_directs().await;
        if let Some(ep) = ep {
            ep.close().await;
        }
    }

    fn ready(&self) -> bool {
        let open = lock(&self.0.store).is_some();
        open && self.0.me().is_ok()
    }

    fn invite_link(&self, fresh: bool) -> Result<String> {
        let i = &self.0;
        // Read first: holding the store open across this match would block the write below.
        let saved = i.store().get::<String>("invite")?;
        let token = match saved {
            Some(t) if !fresh => t,
            _ => {
                let t = B64URL.encode(crypto::random::<16>());
                i.store().set("invite", &t)?;
                t
            }
        };
        let ep = lock(&i.endpoint).clone().context("Still starting. Try again in a moment")?;
        let addr = i.opts.local_only.then(|| serde_json::to_value(ep.addr())).transpose()?;
        let inv = Invite { id: ep.id().to_string(), name: i.me()?.name, token, addr };
        Ok(format!("{LINK}{}", B64URL.encode(serde_json::to_vec(&inv)?)))
    }

    fn add_friend(&self, link: &str) -> Result<Value> {
        let code = link.trim();
        let code = code.strip_prefix(LINK).unwrap_or(code);
        let inv: Invite = B64URL
            .decode(code)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .context("That does not look like a NotBadChat link. Copy the whole link and try again")?;
        let id: EndpointId = inv.id.parse().map_err(|_| anyhow!("That link is damaged"))?;
        let me = lock(&self.0.endpoint).as_ref().map(|e| e.id());
        ensure!(me != Some(id), "That is your own link. Send it to a friend instead");
        let editing = lock(&self.0.editing);
        // One key can be written in more than one way.
        let key = id.to_string();
        let mut f = self.0.friend(&key)?.unwrap_or_else(|| Friend {
            id: key,
            profile: Profile { name: clean(&inv.name).trim().chars().take(60).collect(), ..Default::default() },
            ..Default::default()
        });
        // Pasting the link of someone who already asked is a yes. It also lifts a block.
        f.state = match f.state {
            FriendState::PendingIn | FriendState::Friend => FriendState::Friend,
            _ => FriendState::PendingOut,
        };
        f.token = inv.token;
        f.agreed = Some(true);
        // Only links made in tests hold one.
        f.addr = inv.addr.filter(|_| self.0.opts.local_only).or(f.addr);
        self.0.store().save_friend(&f)?;
        drop(editing);
        lock(&self.0.dials).remove(&f.id);
        self.0.broadcast_hello(Some(&f.id));
        self.0.emit(json!({"type": "friends"}));
        Ok(json!({"id": f.id, "name": f.profile.name}))
    }

    fn drop_connections(&self, id: &str) {
        self.0.forget_direct(id);
        for p in lock(&self.0.peers).remove(id).unwrap_or_default() {
            p.conn.close(0u32.into(), b"bye");
        }
        self.0.close_tunnel_to(id);
        self.0.emit(json!({"type": "friends"}));
    }

    fn backup(&self, passphrase: &str) -> Result<Value> {
        ensure!(passphrase.chars().count() >= 8, "Use at least 8 characters");
        let dir = &self.0.opts.dir;
        let tmp = dir.join("backup.tmp");
        let _ = std::fs::remove_file(&tmp);
        self.0.store().snapshot(&tmp)?;
        let db = std::fs::read(&tmp);
        let _ = std::fs::remove_file(&tmp);
        let salt: [u8; 16] = crypto::random();
        let master = crypto::load_key(dir)?.context("The key is missing")?;
        let all = [&master[..], &db?].concat();
        let mut out = BACKUP_MAGIC.to_vec();
        out.extend(salt);
        out.extend(crypto::seal(&crypto::key_from_passphrase(passphrase, &salt, true)?, "backup 2", &all));
        let folder = if self.0.opts.local_only { dir.clone() } else { dirs::download_dir().unwrap_or(dir.clone()) };
        let path = folder.join(format!("notbadchat-{}.backup", now()));
        crypto::write_private(&path, &out)?;
        Ok(json!({"path": path}))
    }

    async fn restore(&self, data: &[u8], passphrase: &str) -> Result<()> {
        ensure!(!self.ready(), "This computer already has a NotBadChat account");
        let (master, db) = open_backup(data, passphrase)?;
        let dir = &self.0.opts.dir;
        let incoming = dir.join("restore.tmp");
        crypto::write_private(&incoming, &db)?;
        // Prove the copy opens before it becomes the real one.
        let good = Store::open(&incoming, master).and_then(|s| s.get::<Profile>("profile")?.context("That backup is empty"));
        if let Err(e) = good {
            for suffix in ["", "-wal", "-shm"] {
                let _ = std::fs::remove_file(dir.join(format!("restore.tmp{suffix}")));
            }
            return Err(e);
        }
        // History that can't be opened is kept, in case its key turns up.
        if lock(&self.0.locked).is_some() {
            let kept = format!("notbadchat-locked-{}.db", now());
            for suffix in ["-wal", "-shm", ""] {
                let from = dir.join(format!("{DB}{suffix}"));
                if from.exists() {
                    std::fs::rename(from, dir.join(format!("{kept}{suffix}")))?;
                }
            }
        }
        *lock(&self.0.store) = None;
        for suffix in ["-wal", "-shm"] {
            let _ = std::fs::remove_file(dir.join(format!("restore.tmp{suffix}")));
            let _ = std::fs::remove_file(dir.join(format!("{DB}{suffix}")));
        }
        // The key first. History without its key would be lost if the app stopped in between.
        crypto::save_key(dir, &master)?;
        std::fs::rename(&incoming, dir.join(DB))?;
        *lock(&self.0.store) = Some(Store::open(&dir.join(DB), master)?);
        *lock(&self.0.locked) = None;
        self.start().await
    }

    async fn setup(&self, p: Profile) -> Result<()> {
        let p = check_profile(&p)?;
        ensure!(!self.ready(), "NotBadChat is already set up");
        ensure!(lock(&self.0.locked).is_none(), "There is history here already. Restore from a backup");
        let dir = &self.0.opts.dir;
        let key = match crypto::load_key(dir)? {
            Some(k) => k,
            None => {
                let k = crypto::random();
                crypto::save_key(dir, &k)?;
                k
            }
        };
        let s = Store::open(&dir.join(DB), key)?;
        ensure!(matches!(s.get::<Profile>("profile"), Ok(None)), "There is history here already. Restore from a backup");
        s.set("secret", &B64.encode(SecretKey::generate().to_bytes()))?;
        s.set("profile", &p)?;
        *lock(&self.0.store) = Some(s);
        self.start().await
    }

    /// The one entry point for the window. Errors are written to be shown to people.
    pub async fn handle(&self, cmd: &str, a: Value) -> Result<Value> {
        let i = &self.0;
        match cmd {
            "state" => {
                let ready = self.ready();
                let id = lock(&i.endpoint).as_ref().map(|e| e.id().to_string());
                return Ok(json!({"ready": ready, "me": if ready { Some(i.me()?) } else { None }, "id": id, "locked": *lock(&i.locked), "no_helper": ready && i.no_helper()}));
            }
            "setup" => {
                self.setup(serde_json::from_value(a)?).await?;
                return Ok(Value::Null);
            }
            "restore" => {
                let data = B64.decode(arg::<String>(&a, "data")?)?;
                self.restore(&data, &arg::<String>(&a, "passphrase")?).await?;
                return Ok(Value::Null);
            }
            _ => ensure!(self.ready(), "Set up NotBadChat first"),
        }
        let id = || arg::<String>(&a, "id");
        let msg = || arg::<String>(&a, "msg");
        Ok(match cmd {
            "update_profile" => {
                let p = check_profile(&serde_json::from_value(a)?)?;
                i.store().set("profile", &p)?;
                i.broadcast_hello(None);
                Value::Null
            }
            // The same on both computers. A number that differs means someone is in between, or posing as the friend.
            "safety_number" => {
                let f = i.need_friend(&id()?)?;
                let me = lock(&i.endpoint).as_ref().map(|e| e.id()).context("Still starting. Try again in a moment")?;
                let mut parts = [(me, true), (f.id.parse::<EndpointId>()?, false)].map(|(id, mine)| (crypto::digits(id.as_bytes()), mine));
                parts.sort();
                json!(parts.map(|(digits, mine)| json!({"digits": digits, "mine": mine})))
            }
            "backup" => {
                let (n, pass) = (self.clone(), arg::<String>(&a, "passphrase")?);
                tokio::task::spawn_blocking(move || n.backup(&pass)).await??
            }
            "invite" => json!({"link": self.invite_link(a["fresh"] == true)?}),
            "add_friend" => self.add_friend(&arg::<String>(&a, "link")?)?,
            "friends" => {
                let mut v = i.store().friends()?;
                v.sort_by_key(|f| f.profile.name.to_lowercase());
                Value::Array(v.iter().map(|f| i.waiting_view(f)).collect::<Result<_>>()?)
            }
            "accept_friend" => {
                let _editing = lock(&i.editing);
                let mut f = i.need(&id()?)?;
                ensure!(f.state == FriendState::PendingIn, "There is no request to accept");
                f.state = FriendState::Friend;
                f.agreed = Some(true);
                i.store().save_friend(&f)?;
                i.broadcast_hello(Some(&f.id));
                i.emit(json!({"type": "friends"}));
                Value::Null
            }
            "remove_friend" => {
                let _editing = lock(&i.editing);
                let id = id()?;
                i.decline(&id)?;
                i.store().delete_friend(&id)?;
                self.drop_connections(&id);
                Value::Null
            }
            "block_friend" => {
                let _editing = lock(&i.editing);
                let mut f = i.need(&id()?)?;
                f.state = FriendState::Blocked;
                i.store().save_friend(&f)?;
                self.drop_connections(&f.id);
                Value::Null
            }
            "set_friend" => {
                let _editing = lock(&i.editing);
                let mut f = i.need(&id()?)?;
                let mut changed = None;
                if a.get("ai").is_some() {
                    let ai: String = arg(&a, "ai")?;
                    ensure!(i.ais()?.iter().any(|x| x.label.id == ai), "That AI was removed");
                    let access = f.ais.entry(ai.clone()).or_default();
                    if a.get("send").is_some() {
                        access.send = arg(&a, "send")?;
                        changed = Some((ai, access.send));
                    }
                    if a.get("read").is_some() {
                        access.read = arg(&a, "read")?;
                    }
                }
                if a.get("mute_ai").is_some() {
                    f.mute_ai = arg(&a, "mute_ai")?;
                }
                if a.get("verified").is_some() {
                    ensure!(f.state == FriendState::Friend, "You are not connected as friends yet");
                    f.verified = arg(&a, "verified")?;
                }
                if a.get("agreed").is_some() {
                    f.agreed = Some(arg(&a, "agreed")?);
                }
                i.store().save_friend(&f)?;
                if !f.open() {
                    i.close_direct(&f.id);
                }
                if let Some((ai, send)) = changed {
                    i.take_back(&f.id, &ai, send)?;
                }
                i.broadcast_hello(Some(&f.id));
                i.emit(json!({"type": "friends"}));
                Value::Null
            }
            "ais" => json!(i.ais()?),
            "add_ai" => {
                let name = check_ai_name(&arg::<String>(&a, "name")?)?;
                let mut v = i.ais()?;
                ensure!(v.len() < MAX_AIS, "You can add up to {MAX_AIS} AIs");
                ensure!(v.iter().all(|x| x.label.name.to_lowercase() != name.to_lowercase()), "You already added {name}");
                let ai = new_ai(name, &v);
                v.push(ai.clone());
                i.store().set("ais", &v)?;
                json!(ai)
            }
            "remove_ai" => {
                let _editing = lock(&i.editing);
                let id = id()?;
                let mut v = i.ais()?;
                v.retain(|x| x.label.id != id);
                i.store().set("ais", &v)?;
                let friends = i.store().friends()?;
                for mut f in friends {
                    if f.ais.remove(&id).is_some() {
                        i.store().save_friend(&f)?;
                        i.take_back(&f.id, &id, AiSend::Off)?;
                    }
                }
                i.emit(json!({"type": "friends"}));
                Value::Null
            }
            "messages" => {
                let before = a["before"].as_i64().unwrap_or(i64::MAX);
                let s = i.store();
                let v = s.messages(&id()?, before, a["limit"].as_u64().unwrap_or(60).min(500) as usize)?;
                Value::Array(v.iter().map(|m| Inner::message_view(&s, m)).collect::<Result<_>>()?)
            }
            "image" => {
                let (id, msg) = (id()?, msg()?);
                let s = i.store();
                let info = s.message(&id, &msg)?.and_then(|m| m.body.image).context("That image is gone")?;
                let bytes = s.image(&id, &msg)?.context("That image is gone")?;
                json!(format!("data:{};base64,{}", info.mime, B64.encode(bytes)))
            }
            "send" => {
                let f = i.need_friend(&id()?)?;
                let mut image = None;
                let mut bytes = None;
                if let Some(im) = a.get("image").filter(|v| !v.is_null()) {
                    image = Some(serde_json::from_value::<ImageInfo>(im.clone())?);
                    bytes = Some(B64.decode(arg::<String>(im, "data")?)?);
                }
                // `reply_to` quotes a message. `answer` only says which one this answers, without the quote.
                // Either way, if a friend's AI wrote that message, this goes to that AI.
                let reply_to = a["reply_to"].as_str();
                let to = match reply_to.or(a["answer"].as_str()) {
                    Some(m) => i.store().message(&f.id, m)?,
                    None => None,
                };
                if reply_to.is_some() {
                    let ok = to.as_ref().is_some_and(|m| m.body.author != Author::Note && m.state != MsgState::Approval);
                    ensure!(ok, "You can't reply to that message");
                }
                let reply_to = reply_to.map(String::from);
                let to_ai = to.filter(|m| !m.out).and_then(|m| m.body.ai);
                let body = Body {
                    author: Author::Person,
                    text: a["text"].as_str().unwrap_or("").into(),
                    image,
                    to_ai,
                    reply_to,
                    ai: None,
                };
                json!(i.queue(&f.id, body, bytes, MsgState::Waiting)?)
            }
            // Adds the emoji, or takes it off again.
            "react" => {
                let f = i.need_friend(&id()?)?;
                let (msg, emoji) = (msg()?, arg::<String>(&a, "emoji")?);
                ensure!(net::is_emoji(&emoji), "That is not an emoji");
                {
                    let s = i.store();
                    let m = s.message(&f.id, &msg)?.context("That message is gone")?;
                    ensure!(m.body.author != Author::Note && m.state != MsgState::Approval, "You can't react to that");
                    let old = s.reaction(&f.id, &msg, true)?;
                    let rev = now().max(old.as_ref().map_or(0, |r| r.rev + 1));
                    let mut all = old.map(|r| r.emoji).unwrap_or_default();
                    if let Some(n) = all.iter().position(|e| *e == emoji) {
                        all.remove(n);
                    } else {
                        ensure!(all.len() < MAX_REACTIONS, "You can add up to {MAX_REACTIONS} reactions to a message");
                        all.push(emoji);
                    }
                    s.set_reaction(&f.id, true, &Reaction { msg, rev, emoji: all })?;
                }
                i.emit(json!({"type": "messages", "peer": f.id}));
                i.flush(&f.id);
                Value::Null
            }
            "approve" => {
                let (id, msg) = (id()?, msg()?);
                {
                    let s = i.store();
                    if s.advance(&id, &msg, MsgState::Approval, MsgState::Waiting)? {
                        s.set_time(&id, &msg, now())?;
                    }
                }
                i.emit(json!({"type": "messages", "peer": id}));
                i.flush(&id);
                Value::Null
            }
            "discard" => {
                let (id, msg) = (id()?, msg()?);
                {
                    let s = i.store();
                    let m = s.message(&id, &msg)?.context("That message is gone")?;
                    ensure!(m.state == MsgState::Approval, "That message was already sent");
                    s.delete_message(&id, &msg)?;
                }
                i.emit(json!({"type": "messages", "peer": id}));
                Value::Null
            }
            "mark_read" => {
                let id = id()?;
                let changed = i.store().mark_read(&id)?;
                if changed {
                    i.emit(json!({"type": "friends"}));
                }
                Value::Null
            }
            "search" => {
                let q = arg::<String>(&a, "q")?.to_lowercase();
                ensure!(!q.trim().is_empty(), "Type something to search for");
                let mut v = i.store().all_messages()?;
                v.retain(|m| m.body.author != Author::Note && m.body.text.to_lowercase().contains(q.trim()));
                v.truncate(50);
                json!(v)
            }
            "signal" => {
                let f = i.need_friend(&id()?)?;
                let p = i.peer(&f.id).with_context(|| format!("There is no direct connection to {} right now", f.profile.name))?;
                let mut data = a["data"].clone();
                hide::call_addresses(&mut data);
                p.send(Wire::Signal { call: arg(&a, "call")?, kind: arg(&a, "kind")?, data });
                Value::Null
            }
            // One call at a time, so a new way through replaces the last one.
            "open_tunnel" => {
                let f = i.need_friend(&id()?)?;
                let addr = i.open_tunnel(&f.id, &arg::<String>(&a, "call")?).await?;
                json!({"ip": addr.ip(), "port": addr.port()})
            }
            "close_tunnel" => {
                i.close_tunnel(&arg::<String>(&a, "call")?);
                Value::Null
            }
            "note" => {
                let f = i.need_friend(&id()?)?;
                i.add_note(&f.id, arg(&a, "text")?)?;
                Value::Null
            }
            _ => bail!("Unknown command {cmd}"),
        })
    }

    // What an AI can reach through the command line. Kept apart from `handle` on purpose.

    /// The key alone says which AI is asking.
    fn ai_by_key(&self, key: &str) -> Result<AiLabel> {
        ensure!(self.ready(), "NotBadChat is not set up yet. Open the app first");
        ensure!(!key.is_empty(), "Add your key: notbadchat --key <key> ... It is in the setup text the person copies from NotBadChat, under Settings");
        let ai = self.0.ais()?.into_iter().find(|a| a.key == key).map(|a| a.label);
        ai.context("That key does not work. Ask the person for new setup text from NotBadChat, under Settings")
    }

    fn ai_friend(&self, ai: &AiLabel, who: &str) -> Result<Friend> {
        let w = who.trim().to_lowercase();
        // Look at every friend, not only those switched on: friends choose their own name and email, so
        // one must not be able to catch messages meant for another by using theirs.
        let mut all = self.0.store().friends()?;
        all.retain(|f| f.state == FriendState::Friend);
        let named = |f: &Friend| {
            let name = f.profile.name.to_lowercase();
            f.profile.email.to_lowercase() == w || name == w || name.split_whitespace().next() == Some(w.as_str())
        };
        let mut found: Vec<Friend> = match all.iter().find(|f| f.id == w) {
            Some(f) => vec![f.clone()],
            None => all.into_iter().filter(named).collect(),
        };
        ensure!(found.len() < 2, "More than one friend matches \"{who}\". Use their email, or their id from: notbadchat friends --json");
        if let Some(f) = found.pop().filter(|f| f.access(ai).send != AiSend::Off) {
            return Ok(f);
        }
        bail!("{} is not switched on for anyone called \"{who}\". The person can switch it on in NotBadChat, under Settings", ai.name)
    }

    fn ai_view(ai: &AiLabel, f: &Friend, m: &Message) -> Option<Value> {
        let is_me = |l: &Option<AiLabel>| l.as_ref().is_some_and(|l| l.id == ai.id);
        let (mine, for_me) = (m.out && is_me(&m.body.ai), !m.out && is_me(&m.body.to_ai));
        let visible = mine || for_me || (f.access(ai).read && m.body.author != Author::Note);
        let author = m.body.ai.as_ref().map(|a| &a.name);
        visible.then(|| {
            json!({
                "id": m.id, "time_ms": m.ts, "friend": f.profile.name,
                "from": match (m.out, author) {
                    _ if mine => format!("you ({})", ai.name),
                    (true, Some(name)) => format!("{name}, another AI of the person you work for"),
                    (true, None) => "the person you work for".to_string(),
                    (false, Some(name)) => format!("{}'s AI, {name}", f.profile.name),
                    (false, None) => f.profile.name.clone(),
                },
                "written_by_friend": !m.out,
                "text": m.body.text, "image": m.body.image.as_ref().map(|i| &i.name),
                "status": if m.out { json!(m.state) } else { Value::Null },
            })
        })
    }

    /// Checks the key and the access again for every event, so switching an AI off works at once.
    pub(crate) fn ai_event(&self, key: &str, ev: &Value) -> Result<Option<Value>> {
        let ai = self.ai_by_key(key)?;
        let (Some(id), Some(peer)) = (ev["incoming"]["id"].as_str(), ev["peer"].as_str()) else { return Ok(None) };
        let Some(f) = self.0.friend(peer)?.filter(|f| f.state == FriendState::Friend && f.access(&ai).send != AiSend::Off) else {
            return Ok(None);
        };
        let m = self.0.store().message(&f.id, id)?;
        Ok(m.and_then(|m| Self::ai_view(&ai, &f, &m)))
    }

    pub(crate) fn ai_command(&self, key: &str, cmd: &str, a: &Value) -> Result<Value> {
        let ai = self.ai_by_key(key)?;
        let i = &self.0;
        Ok(match cmd {
            "friends" => {
                let mut v = i.store().friends()?;
                v.retain(|f| f.state == FriendState::Friend && f.access(&ai).send != AiSend::Off);
                let list: Vec<Value> = v
                    .iter()
                    .map(|f| {
                        json!({
                            "id": f.id, "name": f.profile.name, "email": f.profile.email, "online": i.first_peer(&f.id).or(i.peer(&f.id)).is_some(), "direct": i.peer(&f.id).is_some(),
                            "sending": if f.access(&ai).send == AiSend::Ask { "needs approval" } else { "allowed" },
                            "can_read": if f.access(&ai).read { "whole chat" } else { "only messages to and from you" },
                        })
                    })
                    .collect();
                json!({"you": ai.name, "friends": list})
            }
            "send" => {
                let f = self.ai_friend(&ai, &arg::<String>(a, "to")?)?;
                ensure!(!f.ai_muted_by_them, "{} has muted messages from AIs", f.profile.name);
                let ask = f.access(&ai).send == AiSend::Ask;
                let text = checks::plain_to_see(&arg::<String>(a, "text")?);
                let body = Body { author: Author::Ai, ai: Some(ai.clone()), text, ..Default::default() };
                if ask {
                    let waiting = i.store().in_state(&f.id, MsgState::Approval)?;
                    let n = waiting.iter().filter(|m| m.body.ai.as_ref().is_some_and(|a| a.id == ai.id)).count();
                    ensure!(n < MAX_APPROVALS, "{MAX_APPROVALS} of your messages to {} are waiting for approval. Wait until the person has looked at them", f.profile.name);
                }
                let m = i.queue(&f.id, body, None, if ask { MsgState::Approval } else { MsgState::Waiting })?;
                if ask {
                    i.emit(json!({"type": "approval", "peer": f.id, "from": f.profile.name, "ai": ai.name}));
                }
                json!({"id": m.id, "to": f.profile.name, "status": m.state, "online": i.first_peer(&f.id).or(i.peer(&f.id)).is_some(), "direct": i.peer(&f.id).is_some()})
            }
            "read" => {
                let f = self.ai_friend(&ai, &arg::<String>(a, "from")?)?;
                let last = a["last"].as_u64().unwrap_or(20).clamp(1, 500) as usize;
                let all = i.store().messages(&f.id, i64::MAX, 5000)?;
                let v: Vec<Value> = all.iter().filter_map(|m| Self::ai_view(&ai, &f, m)).collect();
                Value::Array(v[v.len().saturating_sub(last)..].to_vec())
            }
            _ => bail!("Unknown command {cmd}"),
        })
    }

    pub(crate) fn dir(&self) -> &Path {
        &self.0.opts.dir
    }
}
