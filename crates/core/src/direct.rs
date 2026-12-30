//! The direct connection between two friends. All chats and calls use it.
//!
//! The first connection to anyone goes through a relay and only introduces the two apps. It has no socket of its own
//! to the internet, so it can't show anybody this computer's address. The second one is direct. It has a key made fresh
//! each time the app runs, friends learn its address over the first, and nobody else is told that it exists. It meets
//! at the relay as well, to open the way, but carries nothing of ours until it is direct.
use crate::{
    net::{self, ALPN, Peer},
    node::{Inner, lock},
    store::{Friend, FriendState},
};
use iroh::{Endpoint, EndpointAddr, EndpointId, SecretKey, Signature, Watcher};
use n0_future::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

/// Opening the way takes a few seconds, or never works.
const OPEN_WITHIN: Duration = Duration::from_secs(20);
const BACK_WITHIN: Duration = Duration::from_secs(5);
const SAY_AFTER: Duration = Duration::from_secs(30);

#[derive(Clone, Serialize, Deserialize)]
pub struct Direct {
    addr: EndpointAddr,
    /// The direct key says whose it is. Otherwise someone could name another friend's key and pass for them.
    proof: Signature,
}

#[derive(Default)]
pub struct Directs {
    ours: Mutex<Option<Ours>>,
    theirs: Mutex<HashMap<String, EndpointAddr>>,
    dials: Mutex<HashMap<String, (u32, Instant)>>,
    /// Since when a friend is online without a direct connection.
    waiting: Mutex<HashMap<String, Instant>>,
    /// Since when the relay is out of reach.
    no_helper: Mutex<Option<Instant>>,
}

struct Ours {
    ep: Endpoint,
    key: SecretKey,
    /// The address our friends know.
    told: Option<EndpointAddr>,
    /// Everyone who learned this key.
    known_by: HashSet<String>,
}

fn statement(owner: &EndpointId) -> Vec<u8> {
    [b"notbadchat direct key 1".as_slice(), owner.as_bytes()].concat()
}

impl Direct {
    fn new(key: &SecretKey, addr: EndpointAddr, owner: &EndpointId) -> Self {
        Self { addr, proof: key.sign(&statement(owner)) }
    }
    fn is_from(&self, owner: &EndpointId) -> bool {
        self.addr.id != *owner && self.addr.id.verify(&statement(owner), &self.proof).is_ok()
    }
}

impl Inner {
    /// What to tell this person: nothing, unless they are a friend.
    pub fn our_direct(&self, f: &Friend) -> Option<Direct> {
        if !f.open() {
            return None;
        }
        let me = lock(&self.endpoint).as_ref()?.id();
        let mut ours = lock(&self.directs.ours);
        let ours = ours.as_mut()?;
        ours.known_by.insert(f.id.clone());
        Some(Direct::new(&ours.key, ours.ep.addr(), &me))
    }

    /// `owner` is the key this came from, on the connection everyone uses.
    pub fn their_direct(&self, f: &Friend, owner: &EndpointId, d: Option<Direct>) {
        // Kept while we have not agreed ourselves, because they won't say it again when we do.
        let d = d.filter(|d| f.state == FriendState::Friend && owner.to_string() == f.id && d.is_from(owner));
        let new = d.as_ref().map(|d| d.addr.id);
        let old = match d {
            Some(d) => lock(&self.directs.theirs).insert(f.id.clone(), self.usable(d.addr, true)),
            None => lock(&self.directs.theirs).remove(&f.id),
        };
        if new.is_some() && new != old.map(|a| a.id) {
            // A fresh start, so no wait left over from the last one.
            lock(&self.directs.dials).remove(&f.id);
        }
    }

    /// For someone who is no longer a friend.
    pub fn forget_direct(&self, id: &str) {
        lock(&self.directs.theirs).remove(id);
        lock(&self.directs.dials).remove(id);
        self.close_direct(id);
    }

    pub fn close_direct(&self, id: &str) {
        for p in self.direct_peers(id) {
            p.conn.close(0u32.into(), b"bye");
        }
    }

    fn direct_peers(&self, id: &str) -> Vec<Peer> {
        lock(&self.peers).get(id).map(|v| v.iter().filter(|p| p.second).cloned().collect()).unwrap_or_default()
    }

    /// Closes the connection if it does not become direct, or stops being so. Then the dialer starts afresh.
    pub async fn watch_direct(self: Arc<Self>, id: String, peer: Peer) {
        let mut paths = peer.conn.paths_stream();
        let good = async { while !peer.direct() && paths.next().await.is_some() {} };
        if tokio::time::timeout(OPEN_WITHIN, good).await.is_err() {
            return peer.conn.close(7u32.into(), b"no direct way");
        }
        lock(&self.directs.dials).remove(&id);
        self.emit(json!({"type": "friends"}));
        self.flush(&id);
        loop {
            while peer.direct() && paths.next().await.is_some() {}
            // Often it finds another direct path right away. Nothing is sent until then.
            let again = async { while !peer.direct() && paths.next().await.is_some() {} };
            if tokio::time::timeout(BACK_WITHIN, again).await.is_err() || peer.conn.close_reason().is_some() {
                return peer.conn.close(8u32.into(), b"no longer direct");
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// Why chats and calls with a friend have to wait, other than that they are offline. None when they don't, or while
    /// it is too early to say.
    pub fn trouble(&self, f: &Friend) -> Option<&'static str> {
        if matches!(f.state, FriendState::Friend | FriendState::PendingOut) && self.first_peer(&f.id).is_none() && self.peer(&f.id).is_none() && self.no_helper() {
            return Some("helper");
        }
        if f.state != FriendState::Friend || self.first_peer(&f.id).is_none() || self.peer(&f.id).is_some() {
            lock(&self.directs.waiting).remove(&f.id);
            return None;
        }
        if f.agreed == Some(false) {
            return Some("agree");
        }
        if f.directs == Some(false) {
            return Some("old");
        }
        let since = *lock(&self.directs.waiting).entry(f.id.clone()).or_insert_with(Instant::now);
        if since.elapsed() < SAY_AFTER {
            return None;
        }
        let report = lock(&self.directs.ours).as_ref().and_then(|o| o.ep.net_report().get());
        Some(match report {
            Some(r) if !r.udp_v4 && !r.udp_v6 => "blocked",
            Some(r) if r.mapping_varies_by_dest() == Some(true) => "strict",
            _ => "unknown",
        })
    }

    /// The relay that introduces us to friends is out of reach. Either it is down, or this computer is offline.
    pub fn no_helper(&self) -> bool {
        if self.opts.local_only && self.opts.relays.is_none() {
            return false;
        }
        let there = lock(&self.endpoint).as_ref().is_some_and(|e| e.home_relay_status().get().iter().any(|r| r.is_connected()));
        let mut gone = lock(&self.directs.no_helper);
        if there {
            *gone = None;
            return false;
        }
        gone.get_or_insert_with(Instant::now).elapsed() > SAY_AFTER
    }

    /// Up to 0.1.5 an IP address could be hidden from everyone. Whoever did that agrees for each friend first.
    pub fn ask_again(&self) -> anyhow::Result<()> {
        if self.store().get::<bool>("hide_ip")? != Some(true) {
            return Ok(());
        }
        let friends = self.store().friends()?;
        for mut f in friends {
            f.agreed = Some(false);
            self.store().save_friend(&f)?;
        }
        self.store().set("hide_ip", &false)
    }

    pub async fn end_directs(&self) {
        let ours = lock(&self.directs.ours).take();
        if let Some(o) = ours {
            o.ep.close().await;
        }
    }

    /// Called again and again. Brings the direct connections in line with who is a friend.
    pub async fn tend_directs(self: &Arc<Self>, friends: &[Friend]) {
        // Tests without a relay are direct from the start.
        if self.opts.local_only && self.opts.relays.is_none() {
            return;
        }
        let open: Vec<&Friend> = friends.iter().filter(|f| f.open()).collect();
        for f in friends.iter().filter(|f| !f.open()) {
            if !self.direct_peers(&f.id).is_empty() {
                self.close_direct(&f.id);
            }
        }
        // Someone who is no longer a friend could still knock on a key they know, and the answer may show our address.
        // So the others get a new one.
        let known_to_others = lock(&self.directs.ours).as_ref().is_some_and(|o| o.known_by.iter().any(|id| !open.iter().any(|f| f.id == *id)));
        if open.is_empty() || known_to_others {
            self.end_directs().await;
        }
        if open.is_empty() {
            return;
        }
        if lock(&self.directs.ours).is_none() {
            let key = SecretKey::generate();
            // Tried again on the next round.
            let Ok(ep) = self.bind(&key, true).await else { return };
            if lock(&self.endpoint).is_none() {
                return ep.close().await;
            }
            *lock(&self.directs.ours) = Some(Ours { ep: ep.clone(), key, told: None, known_by: Default::default() });
            self.clone().accept_on(ep, true);
        }
        let news = {
            let mut ours = lock(&self.directs.ours);
            let Some(o) = ours.as_mut() else { return };
            let addr = o.ep.addr();
            let news = o.told.as_ref() != Some(&addr);
            o.told = Some(addr);
            news
        };
        for f in open {
            if news {
                self.broadcast_hello(Some(&f.id));
            }
            self.dial_direct(f);
        }
    }

    /// One of the two dials, so there is one connection and not two.
    fn dial_direct(self: &Arc<Self>, f: &Friend) {
        let Some(me) = lock(&self.endpoint).as_ref().map(|e| e.id().to_string()) else { return };
        let addr = lock(&self.directs.theirs).get(&f.id).cloned();
        let ep = lock(&self.directs.ours).as_ref().map(|o| o.ep.clone());
        let (Some(addr), Some(ep)) = (addr, ep) else { return };
        if me > f.id || !self.direct_peers(&f.id).is_empty() {
            return;
        }
        {
            let mut d = lock(&self.directs.dials);
            let (n, next) = d.entry(f.id.clone()).or_insert((0, Instant::now()));
            if Instant::now() < *next {
                return;
            }
            *next = Instant::now() + Duration::from_secs((5 << (*n).min(4)).min(60));
            *n += 1;
        }
        let (inner, id) = (self.clone(), f.id.clone());
        tokio::spawn(async move {
            if let Ok(Ok(conn)) = tokio::time::timeout(Duration::from_secs(20), ep.connect(addr, ALPN)).await {
                net::run(inner, conn, Some(id)).await;
            }
        });
    }

    /// Whose direct key this is. None for anyone who is not a friend.
    pub fn owner_of(&self, direct: &EndpointId) -> Option<String> {
        let id = lock(&self.directs.theirs).iter().find(|(_, a)| a.id == *direct).map(|(id, _)| id.clone())?;
        matches!(self.friend(&id), Ok(Some(f)) if f.open()).then_some(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nobody_can_claim_another_friends_direct_key() {
        let [ann, bob, key] = [(); 3].map(|_| SecretKey::generate());
        let d = Direct::new(&key, EndpointAddr::new(key.public()), &ann.public());
        assert!(d.is_from(&ann.public()));
        assert!(!d.is_from(&bob.public()), "Bob passes Ann's on as his own");
        let forged = Direct { addr: EndpointAddr::new(key.public()), proof: bob.sign(&statement(&bob.public())) };
        assert!(!forged.is_from(&bob.public()), "Bob signs for a key that is not his");
        let main = Direct::new(&bob, EndpointAddr::new(bob.public()), &bob.public());
        assert!(!main.is_from(&bob.public()), "the direct key is never the one everyone knows");
    }
}
