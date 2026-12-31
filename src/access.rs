//! Who may enter, and where: keys, sessions and the list of spaces. Secrets are kept only as SHA-256 digests: each one has 256 bits
//! of entropy, so a plain digest is enough.
use crate::people::Book;
use crate::spaces::no_space;
use crate::store::{add_column, fail, Res};
use crate::util::{self, lock};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde_json::json;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::Mutex;
use tokio::sync::watch;

pub const SESSION_DAYS: i64 = 7;
/// The space every board has. It lives in `board.db`, next to the keys, and cannot be deleted.
pub const MAIN: &str = "main";
const SPACE_NAME: usize = 40;
/// Between the id of a machine and the id of a project, in the name of a rule. No id has it: `t3.rs` refuses the ones with control characters.
const OF: char = '\u{1f}';
/// How a project is named in a rule. Project ids repeat between machines, so the machine goes in front. The machine at home, the one whose
/// T3 Code is found on this computer, has no name in front (`""`): that is how rules were written before there were others, and how version
/// 0.2.0 reads them.
pub fn project_key(machine: &str, project: &str) -> String {
    if machine.is_empty() {
        project.into()
    } else {
        format!("{machine}{OF}{project}")
    }
}
/// The machine in a name made by `project_key`.
pub fn machine_in(key: &str) -> &str {
    key.split_once(OF).map_or("", |k| k.0)
}
/// The project in it.
pub fn project_in(key: &str) -> &str {
    key.split_once(OF).map_or(key, |k| k.1)
}

/// What is known about an agent key. The key itself is not.
pub struct Key {
    pub name: String,
    pub created: String,
    pub t3: bool,
    /// The only space it opens.
    pub space: String,
}
/// A space, as the list knows it. The main one has no name until somebody gives it one.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub id: String,
    pub name: Option<String>,
}
impl Row {
    pub fn title(&self) -> &str {
        self.name.as_deref().unwrap_or("Main")
    }
}
/// How the digest of a key is kept. An earlier version does not know spaces and would open the main one to any key, so the keys of the
/// other spaces are written in a way that it does not accept.
fn kept(key: &str, space: &str) -> String {
    if space == MAIN {
        util::sha(key)
    } else {
        format!("space:{}", util::sha(key))
    }
}
pub(crate) fn has_space(c: &Connection, id: &str) -> Res<bool> {
    Ok(c.query_row("SELECT 1 FROM spaces WHERE id=?1 AND gone=0", [id], |_| Ok(())).optional()?.is_some())
}
fn spaces(c: &Connection) -> Res<Vec<Row>> {
    let mut q = c.prepare("SELECT id,name FROM spaces WHERE gone=0 ORDER BY ord")?;
    let r = q.query_map([], |r| Ok(Row { id: r.get(0)?, name: r.get(1)? }))?.collect::<Result<_, _>>()?;
    Ok(r)
}
/// The name without spaces around it, if the space `id` can have it.
fn free_name(c: &Connection, name: &str, id: &str) -> Res<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > SPACE_NAME || name.chars().any(char::is_control) {
        return fail(422, "bad_name", "The name of a space has 1 to 40 characters.");
    }
    if spaces(c)?.iter().any(|s| s.id != id && s.title().to_lowercase() == name.to_lowercase()) {
        return fail(409, "name_taken", "There is already a space with this name.");
    }
    Ok(name.into())
}
fn rename(t: &Connection, from: &str, to: &str) -> Res<()> {
    let (from, to) = (project_key(from, ""), project_key(to, ""));
    t.execute("UPDATE OR REPLACE t3_projects SET project=?2||substr(project,length(?1)+1) WHERE substr(project,1,length(?1))=?1", [from, to])?;
    Ok(())
}
pub struct Access {
    pub(crate) con: Mutex<Connection>,
    /// Goes up when the list of people changes, or a session of theirs ends. See `people.rs`.
    pub people: watch::Sender<u64>,
    pub(crate) people_seen: Mutex<String>,
    /// See `known` in `people.rs`.
    pub(crate) everybody: Mutex<Option<Book>>,
    pub(crate) looks: crate::names::Looks,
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
             CREATE TABLE IF NOT EXISTS access_key(one INTEGER PRIMARY KEY CHECK(one=1), hash TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS spaces(ord INTEGER PRIMARY KEY AUTOINCREMENT, id TEXT NOT NULL UNIQUE, name TEXT, gone INTEGER NOT NULL DEFAULT 0);
             CREATE TABLE IF NOT EXISTS t3_projects(project TEXT PRIMARY KEY, space TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS t3_machines(k TEXT PRIMARY KEY, v TEXT NOT NULL);
             INSERT OR IGNORE INTO spaces(id) VALUES('main');",
        )?;
        c.execute_batch(crate::people::TABLES)?;
        // People from before names. `clean_names` finds them one that can be shown.
        add_column(&c, "people_names", "mark", "TEXT")?;
        c.execute("INSERT INTO people_names(id,email,name) SELECT lower(hex(randomblob(8))),email,email FROM people WHERE email NOT IN (SELECT email FROM people_names WHERE email IS NOT NULL)", [])?;
        crate::people::clean_names(&c)?;
        c.execute_batch(crate::door::TABLE)?;
        c.execute_batch(crate::leave_out::TABLE)?;
        // Keys from before this column see no T3 Code either.
        add_column(&c, "keys", "t3", "INTEGER NOT NULL DEFAULT 0")?;
        // Keys from before this column open the main space.
        add_column(&c, "keys", "space", "TEXT NOT NULL DEFAULT 'main'")?;
        Ok(Self { con: Mutex::new(c), people: watch::channel(0).0, people_seen: Default::default(), everybody: Default::default(), looks: Default::default() })
    }
    // ---- agent keys ----
    /// `t3`: the agent also sees the cards that come from T3 Code. `space`: the only one it opens, for good.
    pub fn new_key(&self, name: &str, t3: bool, space: &str) -> Res<String> {
        let ok = !name.is_empty() && name.len() <= 40 && name.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
        if !ok {
            return fail(422, "bad_name", "A key name has up to 40 letters, numbers, dots, dashes or underscores.");
        }
        let mut c = lock(&self.con);
        let c = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if !has_space(&c, space)? {
            return Err(no_space());
        }
        if c.query_row("SELECT 1 FROM keys WHERE name=?1", [name], |_| Ok(())).optional()?.is_some() {
            return fail(409, "name_taken", "There is already a key with this name. Revoke it first.");
        }
        let key = format!("bl_{}", util::random(32));
        c.execute("INSERT INTO keys(hash,name,created,t3,space) VALUES(?1,?2,?3,?4,?5)", params![kept(&key, space), name, util::now(), t3, space])?;
        c.commit()?;
        Ok(key)
    }
    pub fn keys(&self) -> Res<Vec<Key>> {
        let c = lock(&self.con);
        let mut q = c.prepare("SELECT name,created,t3,space FROM keys ORDER BY created")?;
        let r = q.query_map([], |r| Ok(Key { name: r.get(0)?, created: r.get(1)?, t3: r.get(2)?, space: r.get(3)? }))?.collect::<Result<_, _>>()?;
        Ok(r)
    }
    pub fn revoke(&self, name: &str) -> Res<bool> {
        Ok(lock(&self.con).execute("DELETE FROM keys WHERE name=?1", [name])? > 0)
    }
    /// What is known about whoever holds this key.
    pub fn agent(&self, key: &str) -> Res<Option<Key>> {
        let read = |r: &rusqlite::Row| Ok(Key { name: r.get(0)?, created: r.get(1)?, t3: r.get(2)?, space: r.get(3)? });
        Ok(lock(&self.con).query_row("SELECT name,created,t3,space FROM keys WHERE (hash=?1 AND space='main') OR (hash=?2 AND space<>'main')", [kept(key, MAIN), kept(key, "")], read).optional()?)
    }
    // ---- spaces ----
    pub fn spaces(&self) -> Res<Vec<Row>> {
        spaces(&lock(&self.con))
    }
    pub fn has_space(&self, id: &str) -> Res<bool> {
        has_space(&lock(&self.con), id)
    }
    /// Also true for one that was deleted: an id is never used again, so nothing that still knows the old space mistakes the new one for it.
    pub fn used_id(&self, id: &str) -> Res<bool> {
        Ok(lock(&self.con).query_row("SELECT 1 FROM spaces WHERE id=?1", [id], |_| Ok(())).optional()?.is_some())
    }
    /// Two commands at the same moment do not get the same name: it is checked in the step that writes it.
    pub fn add_space(&self, id: &str, name: &str) -> Res<()> {
        let mut c = lock(&self.con);
        let t = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
        t.execute("INSERT INTO spaces(id,name) VALUES(?1,?2)", [id, &free_name(&t, name, id)?])?;
        Ok(t.commit()?)
    }
    /// Changes the name. The id, which keys and projects point to, stays.
    pub fn rename_space(&self, id: &str, name: &str) -> Res<()> {
        let mut c = lock(&self.con);
        let t = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if t.execute("UPDATE spaces SET name=?2 WHERE id=?1 AND gone=0", [id, &free_name(&t, name, id)?])? == 0 {
            return Err(no_space());
        }
        Ok(t.commit()?)
    }
    /// Closes a space: its keys stop working, and its projects go back to the main one. The files go next, with `spaces::clean`.
    pub fn delete_space(&self, id: &str) -> Res<()> {
        if id == MAIN {
            return fail(409, "main_space", "This is the main space. It cannot be deleted.");
        }
        let mut c = lock(&self.con);
        let t = c.transaction()?;
        if t.execute("UPDATE spaces SET gone=1 WHERE id=?1 AND gone=0", [id])? == 0 {
            return Err(no_space());
        }
        t.execute("DELETE FROM keys WHERE space=?1", [id])?;
        t.execute("DELETE FROM doors WHERE space=?1", [id])?;
        t.execute("DELETE FROM t3_projects WHERE space=?1", [id])?;
        // One that is left out stays out.
        t.execute("UPDATE t3_projects SET space='-main' WHERE space='-'||?1", [id])?;
        crate::leave_out::forget_space(&t)?;
        t.execute("DELETE FROM people_spaces WHERE space=?1", [id])?;
        Ok(t.commit()?)
    }
    pub fn gone_spaces(&self) -> Res<Vec<String>> {
        let c = lock(&self.con);
        let mut q = c.prepare("SELECT id FROM spaces WHERE gone=1")?;
        let r = q.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
        Ok(r)
    }
    /// Its files are gone too. Only the id stays, so that no other space gets it.
    pub fn forget_space(&self, id: &str) -> Res<()> {
        lock(&self.con).execute("UPDATE spaces SET gone=2, name=NULL WHERE id=?1 AND gone=1", [id])?;
        Ok(())
    }
    // ---- T3 Code: machines, and the space of each project ----
    /// The machine at home, by id, once its T3 Code said who it is.
    pub fn home(&self) -> Res<Option<String>> {
        Ok(lock(&self.con).query_row("SELECT v FROM t3_machines WHERE k='home'", [], |r| r.get(0)).optional()?)
    }
    /// This machine is home now. The rules of the one that was get its name in front, and those of the new one lose it, all in one step.
    pub fn move_home(&self, machine: &str) -> Res<()> {
        let mut c = lock(&self.con);
        let t = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let old: Option<String> = t.query_row("SELECT v FROM t3_machines WHERE k='home'", [], |r| r.get(0)).optional()?;
        if old.as_deref() == Some(machine) {
            return Ok(());
        }
        if let Some(old) = old {
            t.execute("UPDATE OR REPLACE t3_projects SET project=?1||project WHERE instr(project,char(31))=0", [project_key(&old, "")])?;
        }
        rename(&t, machine, "")?;
        t.execute("INSERT INTO t3_machines VALUES('home',?1) ON CONFLICT(k) DO UPDATE SET v=?1", [machine])?;
        Ok(t.commit()?)
    }
    /// The same machine under another name, such as the address it had before it said who it is.
    pub fn rename_machine(&self, from: &str, to: &str) -> Res<()> {
        let mut c = lock(&self.con);
        let t = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
        rename(&t, from, to)?;
        Ok(t.commit()?)
    }
    /// Copies to a machine the rules without one, where it has none of its own. It is for when nobody knows yet whose those are: better one
    /// project too many in a space than one of that space in the main one.
    pub fn inherit(&self, machine: &str) -> Res<()> {
        lock(&self.con).execute("INSERT OR IGNORE INTO t3_projects SELECT ?1||project,space FROM t3_projects WHERE instr(project,char(31))=0", [project_key(machine, "")])?;
        Ok(())
    }
    /// The machine behind the connection, kept with the digest of its token: another connection does not read it.
    pub fn connected(&self, token: &str) -> Res<Option<String>> {
        let kept: Option<String> = lock(&self.con).query_row("SELECT v FROM t3_machines WHERE k='connected'", [], |r| r.get(0)).optional()?;
        Ok(kept.and_then(|v| v.strip_prefix(&format!("{} ", util::sha(token))).map(String::from)))
    }
    pub fn set_connected(&self, token: &str, machine: &str) -> Res<()> {
        lock(&self.con).execute("INSERT INTO t3_machines VALUES('connected',?1) ON CONFLICT(k) DO UPDATE SET v=?1", [format!("{} {machine}", util::sha(token))])?;
        Ok(())
    }
    /// When each of the other machines last answered, by id.
    pub fn seen(&self) -> Res<BTreeMap<String, String>> {
        let kept: Option<String> = lock(&self.con).query_row("SELECT v FROM t3_machines WHERE k='seen'", [], |r| r.get(0)).optional()?;
        Ok(kept.and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default())
    }
    /// In place of what was kept before.
    pub fn keep_seen(&self, seen: &BTreeMap<&str, &str>) -> Res<()> {
        let c = lock(&self.con);
        if seen.is_empty() {
            c.execute("DELETE FROM t3_machines WHERE k='seen'", [])?;
        } else {
            c.execute("INSERT INTO t3_machines VALUES('seen',?1) ON CONFLICT(k) DO UPDATE SET v=?1", [json!(seen).to_string()])?;
        }
        Ok(())
    }
    /// Where the T3 Code projects go, by `project_key`. One that is not here goes to the main space. See `leave_out.rs` for those that go nowhere.
    pub fn projects(&self) -> Res<HashMap<String, String>> {
        let c = lock(&self.con);
        let mut q = c.prepare("SELECT project,space FROM t3_projects")?;
        let r = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
        Ok(r)
    }
    pub fn send_project(&self, project: &str, space: &str) -> Res<()> {
        let mut c = lock(&self.con);
        let t = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if !has_space(&t, space)? {
            return Err(no_space());
        }
        // Of another machine the main space is written down too, so that `inherit` does not bring back what was changed.
        if space == MAIN && machine_in(project).is_empty() {
            t.execute("DELETE FROM t3_projects WHERE project=?1", [project])?;
        } else {
            t.execute("INSERT INTO t3_projects VALUES(?1,?2) ON CONFLICT(project) DO UPDATE SET space=?2", [project, space])?;
        }
        Ok(t.commit()?)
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rules_follow_the_machine_that_moves_home() {
        let a = Access::open(None).unwrap();
        for id in ["studio", "garden"] {
            a.add_space(id, id).unwrap();
        }
        let rules = || {
            let mut l: Vec<_> = a.projects().unwrap().into_iter().map(|(p, s)| format!("{}={s}", p.replace(OF, "/"))).collect();
            l.sort();
            l.join(" ")
        };
        // From before machines: nobody said whose it is. While that lasts, it holds for whoever comes.
        a.send_project("p1", "studio").unwrap();
        a.inherit("far").unwrap();
        assert_eq!(rules(), "far/p1=studio p1=studio");
        a.send_project(&project_key("far", "p1"), MAIN).unwrap();
        a.inherit("far").unwrap();
        assert_eq!(rules(), "far/p1=main p1=studio", "what the person changed stays changed");
        a.move_home("near").unwrap();
        a.move_home("near").unwrap();
        assert_eq!((rules().as_str(), a.home().unwrap().as_deref()), ("far/p1=main p1=studio", Some("near")));
        a.send_project(&project_key("far", "p2"), "garden").unwrap();
        a.move_home("far").unwrap();
        assert_eq!(rules(), "near/p1=studio p1=main p2=garden");
        a.move_home("near").unwrap();
        assert_eq!(rules(), "far/p1=main far/p2=garden p1=studio");
        a.rename_machine("far", "farther").unwrap();
        assert_eq!(rules(), "farther/p1=main farther/p2=garden p1=studio");
        a.delete_space("garden").unwrap();
        assert_eq!(rules(), "farther/p1=main p1=studio");
    }
    #[test]
    fn the_machine_behind_a_token_is_not_told_to_another() {
        let a = Access::open(None).unwrap();
        a.set_connected("one", "near").unwrap();
        assert_eq!((a.connected("one").unwrap().as_deref(), a.connected("two").unwrap()), (Some("near"), None));
    }
}
