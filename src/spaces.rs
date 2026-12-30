//! Spaces: each one is a board of its own, in a file of its own. A `Store` knows nothing about the others.
//! The list of spaces lives in `board.db`, with the keys (`access.rs`), so other `boardlings` commands can change it under a running board.
use crate::access::{Access, Row, MAIN};
use crate::demo::Demo;
use crate::leave_out::LeaveOut;
use crate::paths;
use crate::store::{fail, Card, Fail, Res, Source, Store};
use crate::util::{self, lock};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tokio::sync::watch;

pub struct Space {
    pub id: String,
    pub store: Arc<Store>,
    pub demo: Demo,
}
pub struct Spaces {
    /// `None` keeps everything in memory, and then there is only the main one.
    dir: Option<PathBuf>,
    access: Arc<Access>,
    open: Mutex<HashMap<String, Arc<Space>>>,
    /// Those that did not open the last time, so the log hears of it once.
    bad: Mutex<HashSet<String>>,
    seen: Mutex<Vec<Row>>,
    /// Goes up when a space is made, renamed or deleted.
    pub changes: watch::Sender<u64>,
}
/// The same answer whether the space never existed or belongs to somebody else.
pub fn no_space() -> Fail {
    Fail(404, "no_space", "This space does not exist.".into())
}
fn broken(id: &str) -> impl Fn(rusqlite::Error) -> Fail + '_ {
    move |e| {
        crate::err!("could not open the space {id}: {e}");
        storage()
    }
}
fn storage() -> Fail {
    Fail(503, "storage", "The board could not reach its database. Try again.".into())
}

impl Spaces {
    /// Opens every space. `example`: show the example even on a board that was used. `connected`: T3 Code is, so there is no example.
    pub fn open(dir: Option<PathBuf>, access: Arc<Access>, example: bool, connected: bool) -> Res<Self> {
        let main = Arc::new(Store::open(dir.as_ref().map(|d| d.join(paths::DATABASE)).as_deref()).map_err(broken(MAIN))?);
        let main = Space { id: MAIN.into(), demo: Demo::new(main.clone(), example, connected)?, store: main };
        let s = Self { dir, access, open: Mutex::new(HashMap::from([(MAIN.into(), Arc::new(main))])), bad: Default::default(), seen: Default::default(), changes: watch::channel(0).0 };
        s.sync()?;
        for r in s.list()?.iter().filter(|r| r.id != MAIN) {
            // One that does not open leaves the others alone: whoever asks for it gets the error.
            if let Ok(x) = s.get(&r.id) {
                if connected {
                    x.demo.set(false)?;
                }
            }
        }
        Ok(s)
    }
    /// Nothing is in a file, as in `boardlings demo`.
    pub fn in_memory(&self) -> bool {
        self.dir.is_none()
    }
    pub fn list(&self) -> Res<Vec<Row>> {
        self.access.spaces()
    }
    /// The space behind an id. What was deleted by another command is gone here at once.
    pub fn get(&self, id: &str) -> Res<Arc<Space>> {
        let mut open = lock(&self.open);
        if id != MAIN && !self.access.has_space(id)? {
            open.remove(id);
            return Err(no_space());
        }
        if let Some(s) = open.get(id) {
            return Ok(s.clone());
        }
        let file = self.dir.as_ref().ok_or_else(no_space)?.join(paths::space_file(id));
        let store = Store::open_existing(&file).map_err(|e| if lock(&self.bad).insert(id.into()) { broken(id)(e) } else { storage() })?;
        if lock(&self.bad).remove(id) {
            crate::err!("the space {id} opens again");
        }
        let store = Arc::new(store);
        let s = Arc::new(Space { id: id.into(), demo: Demo::new(store.clone(), false, false)?, store });
        open.insert(id.into(), s.clone());
        Ok(s)
    }
    pub fn main(&self) -> Arc<Space> {
        lock(&self.open)[MAIN].clone()
    }
    /// The spaces that open, and the ids of those that do not.
    pub fn all(&self) -> Res<(Vec<Arc<Space>>, Vec<String>)> {
        let (mut open, mut bad) = (vec![], vec![]);
        for r in self.list()? {
            match self.get(&r.id) {
                Ok(s) => open.push(s),
                Err(e) if e.0 == 404 => {}
                Err(_) => bad.push(r.id),
            }
        }
        Ok((open, bad))
    }
    /// Does the same in every space, and reports the first failure only after trying them all.
    pub fn each(&self, f: impl Fn(&Space) -> Res<()>) -> Res<()> {
        let (open, bad) = self.all()?;
        let mut done = if bad.is_empty() { Ok(()) } else { fail(503, "storage", "A space did not open.") };
        for s in open {
            done = done.and(f(&s));
        }
        done
    }
    /// Follows a rule that changed, in the spaces that open. Says whether that was all of them.
    pub fn place(&self, rule: &LeaveOut, tell: bool) -> Res<bool> {
        let (open, bad) = self.all()?;
        let open: Vec<_> = open.iter().map(|s| (s.id.as_str(), &*s.store)).collect();
        place(&open, rule, tell).map(|()| bad.is_empty())
    }
    /// Catches up with what the `boardlings space` commands did.
    pub fn sync(&self) -> Res<()> {
        let now = self.list()?;
        let mut seen = lock(&self.seen);
        if *seen != now {
            lock(&self.open).retain(|id, _| now.iter().any(|r| r.id == *id));
            *seen = now;
            self.changes.send_modify(|n| *n += 1);
        }
        drop(seen);
        let open: Vec<_> = lock(&self.open).values().cloned().collect();
        for s in open {
            // One that broke is told of by whoever asks for it.
            let _ = s.store.follow_rules();
        }
        if let Some(d) = &self.dir {
            clean(d, &self.access)?;
        }
        Ok(())
    }
}

/// Makes a space and returns its id, which comes from the name.
pub fn create(dir: &Path, access: &Access, name: &str) -> Res<String> {
    let base = slug(name);
    for n in 1..1000 {
        let id = if n == 1 { base.clone() } else { format!("{base}-{n}") };
        let file = dir.join(paths::space_file(&id));
        // The file comes first, so a running board never sees a space that it cannot open. It also decides who gets the id.
        if [MAIN, "all"].contains(&id.as_str()) || access.used_id(&id)? || !paths::create_private(&file).map_err(|e| Fail(503, "storage", format!("Could not create the file of the space: {e}")))? {
            continue;
        }
        let made = Store::open_existing(&file).map_err(broken(&id)).and_then(|s| s.begin()).and_then(|()| access.add_space(&id, name));
        if made.is_err() {
            let _ = remove_files(dir, &id);
        }
        return made.map(|()| id);
    }
    fail(409, "name_taken", "Choose another name.")
}
/// Deletes what came from T3 Code in every space. It only opens the files: a `Space` would start the example again, over what the person
/// changed in it.
pub fn forget_t3(dir: &Path, access: &Access) -> Res<()> {
    let mut done = access.keep_seen(&BTreeMap::new());
    for r in access.spaces()? {
        let file = if r.id == MAIN { paths::DATABASE.into() } else { paths::space_file(&r.id) };
        done = done.and(Store::open_existing(&dir.join(file)).map_err(broken(&r.id)).and_then(|s| s.purge(Source::T3)));
    }
    done
}
/// Follows the rule of the owner in every space, for a command. A running board notices the change by itself and tells its pages.
pub fn leave_out(dir: &Path, access: &Access) -> Res<()> {
    let (rule, mut open, mut done) = (access.leave_out()?, vec![], Ok(()));
    for r in access.spaces()? {
        let file = if r.id == MAIN { paths::DATABASE.into() } else { paths::space_file(&r.id) };
        match Store::open_existing(&dir.join(file)).map_err(broken(&r.id)) {
            Ok(s) => open.push((r.id, s)),
            Err(e) => done = done.and(Err(e)),
        }
    }
    let open: Vec<_> = open.iter().map(|(id, s)| (id.as_str(), s)).collect();
    done.and(place(&open, &rule, false))
}
/// Moves the conversations that are already on the boards to where the rule wants them. They leave every space first: for a moment one may be
/// nowhere, but never in two places. One that goes to a space that did not open leaves too, and comes with a later reading.
fn place(open: &[(&str, &Store)], rule: &LeaveOut, tell: bool) -> Res<()> {
    let (mut out, mut done) = (vec![], Ok(()));
    for (id, s) in open {
        match s.take_out(|c| !rule.stays(c, id), tell) {
            Ok(l) => out.extend(l),
            Err(e) => done = done.and(Err(e)),
        }
    }
    for (id, s) in open {
        let l: Vec<Card> = out.extract_if(.., |c| rule.space_of(c) == Some(*id)).collect();
        if !l.is_empty() {
            done = done.and(s.adopt(&l));
        }
    }
    done
}
fn remove_files(dir: &Path, id: &str) -> std::io::Result<()> {
    let file = paths::space_file(id);
    for end in ["-wal", "-shm", ""] {
        paths::remove(&dir.join(format!("{file}{end}")))?;
    }
    Ok(())
}
/// Deletes the files of the spaces that were deleted. `false`: something still holds one of them, as Windows does while a board has it open.
pub fn clean(dir: &Path, access: &Access) -> Res<bool> {
    let mut all = true;
    for id in access.gone_spaces()? {
        if remove_files(dir, &id).is_ok() {
            access.forget_space(&id)?;
        } else {
            all = false;
        }
    }
    Ok(all)
}
/// `Café & Co` becomes `cafe-co`.
pub fn slug(name: &str) -> String {
    let mut s = String::new();
    for c in name.to_lowercase().chars() {
        let c = match c {
            'à'..='å' => 'a',
            'ç' => 'c',
            'è'..='ë' => 'e',
            'ì'..='ï' => 'i',
            'ñ' => 'n',
            'ò'..='ö' => 'o',
            'ù'..='ü' => 'u',
            c => c,
        };
        if c.is_ascii_alphanumeric() {
            s.push(c);
        } else if !s.is_empty() && !s.ends_with('-') {
            s.push('-');
        }
    }
    s.truncate(24);
    let s = s.trim_end_matches('-');
    if s.is_empty() { "space" } else { s }.into()
}
/// Where the events of a new space start: the clock, in milliseconds. So a number from one space is never taken for one of another, and
/// whoever sends it reads the board again.
pub fn first_number() -> i64 {
    util::now_ms()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ids_come_from_names() {
        for (name, id) in [("Studio", "studio"), ("  Ação & Reação ", "acao-reacao"), ("日本", "space"), ("../board", "board"), ("A very long name for a space", "a-very-long-name-for-a-s")] {
            assert_eq!(slug(name), id);
        }
    }
}
