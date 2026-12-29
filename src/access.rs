//! Keys and sessions, kept only as SHA-256 digests. Every secret here has 256 bits of entropy, so a plain digest is enough.
use crate::store::{add_column, fail, Res};
use crate::util::{self, lock};
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;
use std::sync::Mutex;

pub const SESSION_DAYS: i64 = 7;

/// What is known about an agent key. The key itself is not.
pub struct Key {
    pub name: String,
    pub created: String,
    pub t3: bool,
}
pub struct Access {
    con: Mutex<Connection>,
}
impl Access {
    pub fn open(path: Option<&Path>) -> rusqlite::Result<Self> {
        let c = match path {
            Some(p) => Connection::open(p)?,
            None => Connection::open_in_memory()?,
        };
        c.execute_batch(
            "PRAGMA busy_timeout=5000; PRAGMA journal_mode=WAL; PRAGMA secure_delete=ON;
             CREATE TABLE IF NOT EXISTS keys(hash TEXT PRIMARY KEY, name TEXT NOT NULL UNIQUE, created TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS sessions(hash TEXT PRIMARY KEY, expires INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS access_key(one INTEGER PRIMARY KEY CHECK(one=1), hash TEXT NOT NULL);",
        )?;
        // Keys from before this column see no T3 Code either.
        add_column(&c, "keys", "t3", "INTEGER NOT NULL DEFAULT 0")?;
        Ok(Self { con: Mutex::new(c) })
    }
    // ---- agent keys ----
    /// `t3`: the agent also sees the cards that come from T3 Code.
    pub fn new_key(&self, name: &str, t3: bool) -> Res<String> {
        let ok = !name.is_empty() && name.len() <= 40 && name.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
        if !ok {
            return fail(422, "bad_name", "A key name has up to 40 letters, numbers, dots, dashes or underscores.");
        }
        let c = lock(&self.con);
        if c.query_row("SELECT 1 FROM keys WHERE name=?1", [name], |_| Ok(())).optional()?.is_some() {
            return fail(409, "name_taken", "There is already a key with this name. Revoke it first.");
        }
        let key = format!("bl_{}", util::random(32));
        c.execute("INSERT INTO keys(hash,name,created,t3) VALUES(?1,?2,?3,?4)", params![util::sha(&key), name, util::now(), t3])?;
        Ok(key)
    }
    pub fn keys(&self) -> Res<Vec<Key>> {
        let c = lock(&self.con);
        let mut q = c.prepare("SELECT name,created,t3 FROM keys ORDER BY created")?;
        let r = q.query_map([], |r| Ok(Key { name: r.get(0)?, created: r.get(1)?, t3: r.get(2)? }))?.collect::<Result<_, _>>()?;
        Ok(r)
    }
    pub fn revoke(&self, name: &str) -> Res<bool> {
        Ok(lock(&self.con).execute("DELETE FROM keys WHERE name=?1", [name])? > 0)
    }
    /// The name behind an agent key, and whether it sees T3 Code.
    pub fn agent(&self, key: &str) -> Res<Option<(String, bool)>> {
        Ok(lock(&self.con).query_row("SELECT name,t3 FROM keys WHERE hash=?1", [util::sha(key)], |r| Ok((r.get(0)?, r.get(1)?))).optional()?)
    }
    // ---- the access key, for `--host` ----
    pub fn has_access_key(&self) -> Res<bool> {
        Ok(lock(&self.con).query_row("SELECT 1 FROM access_key", [], |_| Ok(())).optional()?.is_some())
    }
    /// Replaces the access key and ends every session opened with the old one.
    pub fn new_access_key(&self) -> Res<String> {
        let key = util::random(32);
        let mut c = lock(&self.con);
        let t = c.transaction()?;
        t.execute("INSERT INTO access_key VALUES(1,?1) ON CONFLICT(one) DO UPDATE SET hash=?1", [util::sha(&key)])?;
        t.execute("DELETE FROM sessions", [])?;
        t.commit()?;
        Ok(key)
    }
    /// Trades the access key for a session.
    pub fn enter(&self, key: &str) -> Res<Option<String>> {
        let c = lock(&self.con);
        if c.query_row("SELECT 1 FROM access_key WHERE hash=?1", [util::sha(key.trim())], |_| Ok(())).optional()?.is_none() {
            return Ok(None);
        }
        let s = util::random(32);
        c.execute("DELETE FROM sessions WHERE expires<?1", [util::now_s()])?;
        c.execute("INSERT INTO sessions VALUES(?1,?2)", params![util::sha(&s), util::now_s() + SESSION_DAYS * 86400])?;
        Ok(Some(s))
    }
    pub fn leave(&self, s: &str) -> Res<()> {
        lock(&self.con).execute("DELETE FROM sessions WHERE hash=?1", [util::sha(s)])?;
        Ok(())
    }
    pub fn session(&self, s: &str) -> Res<bool> {
        Ok(lock(&self.con).query_row("SELECT 1 FROM sessions WHERE hash=?1 AND expires>?2", params![util::sha(s), util::now_s()], |_| Ok(())).optional()?.is_some())
    }
}
