//! The way calls take.
//!
//! The window's call engine sends its already encrypted packets to a socket on this computer. We carry them over
//! the direct connection chat uses, and the friend's app hands them to its own call engine. Both engines are told
//! no other address, so a call shows ours to nobody but the friend and asks no server for it.
use crate::{net::Peer, node::Inner};
use anyhow::{Context, Result};
use bytes::Bytes;
use std::{
    collections::HashMap,
    net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket as StdUdp},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU16, Ordering},
    },
};
use tokio::{net::UdpSocket, task::AbortHandle};

/// Which call, a counter, and which part: 0 is whole, 1 and 2 are halves.
const HEAD: usize = 8 + 2 + 1;
const MAX_PACKET: usize = 2048;

pub struct Tunnel {
    peer: String,
    call: String,
    tag: [u8; 8],
    /// The same socket, for sending. It never waits: a packet that cannot go now is dropped.
    out: StdUdp,
    /// Where the call engine sends from. Known once it has sent something.
    engine: Arc<Mutex<Option<SocketAddr>>>,
    halves: Mutex<HashMap<u16, (u8, Bytes)>>,
    task: AbortHandle,
}

impl Drop for Tunnel {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Both sides know the call's id, so both get the same tag. It only sorts packets and is not a secret.
fn tag(call: &str) -> [u8; 8] {
    call.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3)).to_be_bytes()
}

/// The address this computer uses to reach others. Nothing is sent to find it.
fn own_ip() -> IpAddr {
    let ip = StdUdp::bind("0.0.0.0:0").and_then(|s| {
        s.connect("192.0.2.1:9")?;
        s.local_addr()
    });
    ip.map(|a| a.ip()).ok().filter(|ip| !ip.is_unspecified()).unwrap_or(Ipv4Addr::LOCALHOST.into())
}

fn packets(tag: [u8; 8], n: u16, data: &[u8], max: usize) -> Vec<Bytes> {
    let make = |part: u8, d: &[u8]| {
        let mut v = Vec::with_capacity(HEAD + d.len());
        v.extend(tag);
        v.extend(n.to_be_bytes());
        v.push(part);
        v.extend(d);
        Bytes::from(v)
    };
    if HEAD + data.len() <= max {
        return vec![make(0, data)];
    }
    let (a, b) = data.split_at(data.len().div_ceil(2));
    vec![make(1, a), make(2, b)]
}

impl Tunnel {
    /// Puts halves back together. A half whose other half is lost is dropped, like any lost packet.
    fn join(&self, n: u16, part: u8, data: Bytes) -> Option<Bytes> {
        if part == 0 {
            return Some(data);
        }
        let mut halves = self.halves.lock().unwrap_or_else(|e| e.into_inner());
        match halves.remove(&n) {
            Some((1, a)) if part == 2 => Some([a, data].concat().into()),
            Some((2, b)) if part == 1 => Some([data, b].concat().into()),
            _ => {
                if halves.len() > 256 {
                    halves.clear();
                }
                halves.insert(n, (part, data));
                None
            }
        }
    }
}

impl Inner {
    /// Opens the way for one call and returns the address to give to the call engine.
    pub async fn open_tunnel(self: &Arc<Self>, peer: &str, call: &str) -> Result<SocketAddr> {
        let ip = own_ip();
        let out = StdUdp::bind((ip, 0)).context("Could not open a way for the call")?;
        out.set_nonblocking(true)?;
        let socket = UdpSocket::from_std(out.try_clone()?)?;
        let addr = out.local_addr()?;
        let engine: Arc<Mutex<Option<SocketAddr>>> = Default::default();
        let tag = tag(call);
        let task = tokio::spawn({
            // Weak, or an open call would keep a closed app's core alive.
            let (inner, peer, socket, engine) = (Arc::downgrade(self), peer.to_string(), socket, engine.clone());
            async move {
                let (mut buf, n) = ([0u8; MAX_PACKET], AtomicU16::new(0));
                loop {
                    // Windows reports a closed port on the other end as an error here. It is not ours.
                    let Ok((len, from)) = socket.recv_from(&mut buf).await else {
                        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
                        continue;
                    };
                    // Only this computer may use it, not others on the same network.
                    if from.ip() != ip {
                        continue;
                    }
                    *engine.lock().unwrap_or_else(|e| e.into_inner()) = Some(from);
                    let Some(inner) = inner.upgrade() else { return };
                    // Asked for each packet: only while it is direct.
                    let Some(peer) = inner.peer(&peer) else { continue };
                    let Some(max) = peer.conn.max_datagram_size() else { continue };
                    for p in packets(tag, n.fetch_add(1, Ordering::Relaxed), &buf[..len], max) {
                        let _ = peer.conn.send_datagram(p);
                    }
                }
            }
        })
        .abort_handle();
        let t = Tunnel { peer: peer.into(), call: call.into(), tag, out, engine, halves: Default::default(), task };
        self.set_tunnel(Some(t));
        Ok(addr)
    }

    /// For someone who is no longer a friend.
    pub fn close_tunnel_to(&self, peer: &str) {
        self.with_tunnel(|t| {
            if t.as_ref().is_some_and(|t| t.peer == peer) {
                *t = None;
            }
        });
    }

    pub fn close_tunnel(&self, call: &str) {
        self.with_tunnel(|t| {
            if t.as_ref().is_some_and(|t| t.call == call) {
                *t = None;
            }
        });
    }

    /// Hands packets from this friend to the call engine, for the call that is open and no other.
    pub async fn carry_calls(self: Arc<Self>, id: String, peer: Peer) {
        while let Ok(d) = peer.conn.read_datagram().await {
            if !peer.second && !peer.direct() || d.len() <= HEAD || d.len() > MAX_PACKET {
                continue;
            }
            self.with_tunnel(|t| {
                let Some(t) = t.as_ref().filter(|t| t.peer == id && t.tag == d[..8]) else { return };
                let Some(p) = t.join(u16::from_be_bytes([d[8], d[9]]), d[10], d.slice(HEAD..)) else { return };
                if let Some(to) = *t.engine.lock().unwrap_or_else(|e| e.into_inner()) {
                    let _ = t.out.send_to(&p, to);
                }
            });
        }
    }
}
