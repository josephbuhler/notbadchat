//! Local history. Names, messages and images are encrypted before they reach SQLite.
use crate::crypto::{self, Key};
use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{collections::HashMap, path::Path};

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub name: String,
    pub email: String,
    pub avatar: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FriendState {
    #[default]
    PendingOut,
    PendingIn,
    Friend,
    Blocked,
}

/// An AI the person added. Whoever holds its key speaks as it, and nothing else decides the label.
#[derive(Clone, Serialize, Deserialize)]
pub struct Ai {
    #[serde(flatten)]
    pub label: AiLabel,
    pub key: String,
}

/// How an AI is shown, on both sides of a chat.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct AiLabel {
    pub id: String,
    pub name: String,
    /// A place in the window's list of AI colors. 0 is Claude's.
    pub color: u8,
}

/// Whether an AI may write to one friend.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiSend {
    #[default]
    Off,
    Ask,
    Send,
}

/// What one AI may do with one friend.
#[derive(Clone, Copy, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AiAccess {
    pub send: AiSend,
    /// It may read the whole chat, not only messages to and from itself.
    pub read: bool,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Friend {
    pub id: String,
    pub state: FriendState,
    pub profile: Profile,
    /// Last known addresses, as iroh's `EndpointAddr`.
    pub addr: Option<serde_json::Value>,
    /// The invite token we present while our request is pending.
    pub token: String,
    /// By AI id. One that is not here may do nothing.
    pub ais: HashMap<String, AiAccess>,
    /// We do not want messages from this friend's AIs.
    pub mute_ai: bool,
    /// This friend does not want messages from our AIs.
    pub ai_muted_by_them: bool,
}

impl Friend {
    pub fn access(&self, ai: &AiLabel) -> AiAccess {
        self.ais.get(&ai.id).copied().unwrap_or_default()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ImageInfo {
    pub name: String,
    pub mime: String,
    pub w: u32,
    pub h: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Author {
    #[default]
    Person,
    #[serde(alias = "claude")]
    Ai,
    /// A local note, such as a missed call. Never sent.
    Note,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Body {
    pub author: Author,
    pub text: String,
    pub image: Option<ImageInfo>,
    /// Which AI wrote it.
    pub ai: Option<AiLabel>,
    /// Which of the receiver's AIs it answers.
    pub to_ai: Option<AiLabel>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MsgState {
    /// An AI wrote it and the person has not approved it yet.
    Approval,
    Waiting,
    Delivered,
    Unread,
    Read,
}

impl MsgState {
    fn as_str(self) -> &'static str {
        match self {
            Self::Approval => "approval",
            Self::Waiting => "waiting",
            Self::Delivered => "delivered",
            Self::Unread => "unread",
            Self::Read => "read",
        }
    }
    fn parse(s: &str) -> Self {
        match s {
            "approval" => Self::Approval,
            "waiting" => Self::Waiting,
            "delivered" => Self::Delivered,
            "unread" => Self::Unread,
            _ => Self::Read,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Message {
    pub peer: String,
    pub id: String,
    pub ts: i64,
    pub out: bool,
    pub state: MsgState,
    #[serde(flatten)]
    pub body: Body,
}

pub struct Store {
    db: Connection,
    key: Key,
}

type Row = (String, String, i64, bool, String, Vec<u8>);

impl Store {
    pub fn open(path: &Path, key: Key) -> Result<Self> {
        let db = Connection::open(path)?;
        db.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA secure_delete=ON;
             CREATE TABLE IF NOT EXISTS kv(k TEXT PRIMARY KEY, v BLOB NOT NULL);
             CREATE TABLE IF NOT EXISTS friends(id TEXT PRIMARY KEY, v BLOB NOT NULL);
             CREATE TABLE IF NOT EXISTS messages(
                peer TEXT NOT NULL, id TEXT NOT NULL, ts INTEGER NOT NULL, out INTEGER NOT NULL,
                state TEXT NOT NULL, v BLOB NOT NULL, PRIMARY KEY(peer, id));
             CREATE INDEX IF NOT EXISTS messages_ts ON messages(peer, ts);
             CREATE INDEX IF NOT EXISTS messages_state ON messages(peer, state);
             CREATE TABLE IF NOT EXISTS images(peer TEXT, id TEXT, v BLOB NOT NULL, PRIMARY KEY(peer, id));",
        )?;
        Ok(Self { db, key })
    }

    fn seal<T: Serialize>(&self, aad: &str, v: &T) -> Result<Vec<u8>> {
        Ok(crypto::seal(&self.key, aad, &serde_json::to_vec(v)?))
    }
    fn unseal<T: DeserializeOwned>(&self, aad: &str, v: &[u8]) -> Result<T> {
        Ok(serde_json::from_slice(&crypto::open(&self.key, aad, v)?)?)
    }

    pub fn get<T: DeserializeOwned>(&self, k: &str) -> Result<Option<T>> {
        let v: Option<Vec<u8>> =
            self.db.query_row("SELECT v FROM kv WHERE k=?", [k], |r| r.get(0)).optional()?;
        v.map(|v| self.unseal(&format!("kv/{k}"), &v)).transpose()
    }
    pub fn set<T: Serialize>(&self, k: &str, v: &T) -> Result<()> {
        let v = self.seal(&format!("kv/{k}"), v)?;
        self.db.execute("INSERT OR REPLACE INTO kv VALUES(?,?)", params![k, v])?;
        Ok(())
    }

    pub fn friends(&self) -> Result<Vec<Friend>> {
        let mut q = self.db.prepare_cached("SELECT id, v FROM friends")?;
        let rows = q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?)))?;
        rows.map(|r| {
            let (id, v) = r?;
            self.unseal(&format!("friend/{id}"), &v)
        })
        .collect()
    }
    pub fn friend(&self, id: &str) -> Result<Option<Friend>> {
        let v: Option<Vec<u8>> =
            self.db.query_row("SELECT v FROM friends WHERE id=?", [id], |r| r.get(0)).optional()?;
        v.map(|v| self.unseal(&format!("friend/{id}"), &v)).transpose()
    }
    pub fn save_friend(&self, f: &Friend) -> Result<()> {
        let v = self.seal(&format!("friend/{}", f.id), f)?;
        self.db.execute("INSERT OR REPLACE INTO friends VALUES(?,?)", params![f.id, v])?;
        Ok(())
    }
    pub fn delete_friend(&self, id: &str) -> Result<()> {
        for t in ["DELETE FROM friends WHERE id=?", "DELETE FROM messages WHERE peer=?", "DELETE FROM images WHERE peer=?"] {
            self.db.execute(t, [id])?;
        }
        Ok(())
    }

    /// Returns false when this message was already saved.
    pub fn add_message(&self, m: &Message, image: Option<&[u8]>) -> Result<bool> {
        let place = format!("{}/{}", m.peer, m.id);
        let v = self.seal(&format!("msg/{place}"), &m.body)?;
        let tx = self.db.unchecked_transaction()?;
        let n = tx.execute(
            "INSERT OR IGNORE INTO messages VALUES(?,?,?,?,?,?)",
            params![m.peer, m.id, m.ts, m.out, m.state.as_str(), v],
        )?;
        if let (1, Some(img)) = (n, image) {
            let v = crypto::seal(&self.key, &format!("img/{place}"), img);
            tx.execute("INSERT OR REPLACE INTO images VALUES(?,?,?)", params![m.peer, m.id, v])?;
        }
        tx.commit()?;
        Ok(n == 1)
    }

    fn message_rows(&self, sql: &str, p: impl rusqlite::Params) -> Result<Vec<Message>> {
        let mut q = self.db.prepare_cached(sql)?;
        let rows: Vec<Row> = q
            .query_map(p, |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))?
            .collect::<Result<_, _>>()?;
        rows.into_iter()
            .map(|(peer, id, ts, out, state, v)| {
                let body = self.unseal(&format!("msg/{peer}/{id}"), &v)?;
                Ok(Message { peer, id, ts, out, state: MsgState::parse(&state), body })
            })
            .collect()
    }

    /// Oldest first. `before` pages backwards.
    pub fn messages(&self, peer: &str, before: i64, limit: usize) -> Result<Vec<Message>> {
        let mut v = self.message_rows(
            "SELECT * FROM messages WHERE peer=? AND ts<? ORDER BY ts DESC, rowid DESC LIMIT ?",
            params![peer, before, limit as i64],
        )?;
        v.reverse();
        Ok(v)
    }
    pub fn message(&self, peer: &str, id: &str) -> Result<Option<Message>> {
        Ok(self.message_rows("SELECT * FROM messages WHERE peer=? AND id=?", params![peer, id])?.pop())
    }
    pub fn in_state(&self, peer: &str, state: MsgState) -> Result<Vec<Message>> {
        self.message_rows(
            "SELECT * FROM messages WHERE peer=? AND state=? ORDER BY ts, rowid",
            params![peer, state.as_str()],
        )
    }
    pub fn all_messages(&self) -> Result<Vec<Message>> {
        self.message_rows("SELECT * FROM messages ORDER BY ts DESC", [])
    }
    pub fn count(&self, peer: &str, state: MsgState) -> Result<i64> {
        Ok(self.db.query_row(
            "SELECT count(*) FROM messages WHERE peer=? AND state=?",
            params![peer, state.as_str()],
            |r| r.get(0),
        )?)
    }
    /// Moves a message from one state to another. False when it was not in `from`.
    pub fn advance(&self, peer: &str, id: &str, from: MsgState, to: MsgState) -> Result<bool> {
        Ok(self.db.execute(
            "UPDATE messages SET state=? WHERE peer=? AND id=? AND state=?",
            params![to.as_str(), peer, id, from.as_str()],
        )? == 1)
    }
    pub fn set_time(&self, peer: &str, id: &str, ts: i64) -> Result<()> {
        self.db.execute("UPDATE messages SET ts=? WHERE peer=? AND id=?", params![ts, peer, id])?;
        Ok(())
    }
    pub fn mark_read(&self, peer: &str) -> Result<bool> {
        Ok(self.db.execute("UPDATE messages SET state='read' WHERE peer=? AND state='unread'", [peer])? > 0)
    }
    pub fn delete_message(&self, peer: &str, id: &str) -> Result<()> {
        self.db.execute("DELETE FROM messages WHERE peer=? AND id=?", params![peer, id])?;
        self.db.execute("DELETE FROM images WHERE peer=? AND id=?", params![peer, id])?;
        Ok(())
    }
    pub fn image(&self, peer: &str, id: &str) -> Result<Option<Vec<u8>>> {
        let v: Option<Vec<u8>> = self
            .db
            .query_row("SELECT v FROM images WHERE peer=? AND id=?", params![peer, id], |r| r.get(0))
            .optional()?;
        v.map(|v| crypto::open(&self.key, &format!("img/{peer}/{id}"), &v)).transpose()
    }

    /// A consistent copy of the database file. Its contents stay encrypted.
    pub fn snapshot(&self, to: &Path) -> Result<()> {
        self.db.execute("VACUUM INTO ?", [to.to_string_lossy()])?;
        Ok(())
    }
}
