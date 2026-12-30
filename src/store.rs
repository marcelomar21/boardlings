//! The domain: every change goes through here, becomes a numbered event and only then reaches the page.
use crate::util::{self, clip, lock};
use rusqlite::{params, Connection, OpenFlags, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Mutex;
use tokio::sync::broadcast;

/// Status, short code and a plain sentence.
#[derive(Debug, Clone, PartialEq)]
pub struct Fail(pub u16, pub &'static str, pub String);
pub type Res<T> = Result<T, Fail>;
pub fn fail<T>(status: u16, code: &'static str, message: &str) -> Res<T> {
    Err(Fail(status, code, message.into()))
}
impl From<rusqlite::Error> for Fail {
    fn from(e: rusqlite::Error) -> Self {
        crate::err!("database error: {e}");
        Fail(503, "storage", "The board could not reach its database. Try again.".into())
    }
}
impl From<serde_json::Error> for Fail {
    fn from(_: serde_json::Error) -> Self {
        crate::err!("a stored record is malformed");
        Fail(503, "storage", "A stored record is malformed.".into())
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    You,
    Agent,
    T3,
    Demo,
}
impl Source {
    fn key(self) -> &'static str {
        match self {
            Source::You => "you",
            Source::Agent => "agent",
            Source::T3 => "t3",
            Source::Demo => "demo",
        }
    }
}
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Column {
    You,
    Next,
    Working,
    Waiting,
    Done,
}
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Working,
    Waiting,
    Idle,
    Away,
}
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Reason {
    Input,
    Failed,
    Background,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Pull {
    pub url: String,
    pub state: Option<String>,
}
/// Who is on a card.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Worker {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub model: Option<String>,
    pub state: State,
    pub step: String,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    pub id: String,
    pub source: Source,
    pub title: String,
    pub note: String,
    pub column: Column,
    pub project: Option<String>,
    pub link: Option<String>,
    pub pulls: Vec<Pull>,
    pub agent: Option<Worker>,
    pub reason: Option<Reason>,
    pub read_only: bool,
    pub created_at: String,
    pub updated_at: String,
    pub done_at: Option<String>,
    pub version: i64,
    /// The name of the machine it came from. `None`: the one T3 Code is connected at, and every card that is not from T3 Code.
    #[serde(default)]
    pub machine: Option<String>,
    /// That machine stopped answering, and this is when it last did. The card stays as it was.
    #[serde(default)]
    pub lost_since: Option<String>,
    /// The T3 Code project it came from, by `access::project_key`. It decides the space, and only `put` writes it: it never leaves the server.
    /// Version 0.1.0 does not know it, so a card that it wrote or changed is left without one.
    #[serde(default, skip_serializing)]
    pub t3_project: Option<String>,
    /// The fields that still have the words of the example, `title` and `note`: the page translates those, and only those.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub example: Vec<String>,
    /// T3 Code sent no title, so the one here is ours.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub untitled: bool,
    /// Who made the card, and who changed it last, when that is known. They are in a column of their own: a version that does not know them
    /// writes `data` again without them. What leaves the server goes through `App::sign` first, which turns people into names.
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub made_by: Option<Who>,
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub changed_by: Option<Who>,
}
impl Card {
    pub fn new(id: String, source: Source, title: String, column: Column) -> Self {
        let now = util::now();
        Self {
            id,
            source,
            title,
            note: String::new(),
            column,
            project: None,
            link: None,
            pulls: vec![],
            agent: None,
            reason: None,
            read_only: source == Source::T3,
            created_at: now.clone(),
            done_at: (column == Column::Done).then(|| now.clone()),
            updated_at: now,
            version: 1,
            machine: None,
            lost_since: None,
            t3_project: None,
            example: vec![],
            untitled: false,
            made_by: None,
            changed_by: None,
        }
    }
    /// The same to someone looking at the board: when it was made or last touched, and by whom, does not count.
    fn looks_like(&self, o: &Card) -> bool {
        Card { created_at: o.created_at.clone(), updated_at: o.updated_at.clone(), version: o.version, t3_project: o.t3_project.clone(), changed_by: o.changed_by.clone(), ..self.clone() } == *o
    }
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Agent {
    #[serde(flatten)]
    pub worker: Worker,
    pub card: Option<String>,
    pub seen_at: String,
    /// Set when the step is a sentence of the board. Without it, the step is what the agent wrote.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub said: Option<Said>,
}

/// What the board writes in the step of an agent that left its card. The page translates by the code.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum Said {
    Finished {
        title: String,
        /// The title is one of the example's.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        example: bool,
    },
    Silent,
}
impl Said {
    fn sentence(&self) -> String {
        match self {
            Self::Finished { title, .. } => format!("Finished: {title}"),
            Self::Silent => "No signal for 20 minutes".into(),
        }
    }
}
impl Agent {
    /// The step becomes what the board says, or nothing.
    fn tell(&mut self, said: Option<Said>) {
        self.worker.step = said.as_ref().map(Said::sentence).unwrap_or_default();
        self.said = said;
    }
}

/// Who is making a change.
#[derive(Clone, Debug, PartialEq)]
pub enum Actor {
    /// A person, by the id of their account on the list. `None`: at this computer, or with the access key.
    You(Option<String>),
    Agent(String),
}
impl Actor {
    fn who(&self) -> Option<Who> {
        match self {
            Actor::You(id) => id.clone().map(|id| Who::Person { id }),
            Actor::Agent(name) => Some(Who::Agent { name: name.clone() }),
        }
    }
}
/// Somebody who can be told apart, as the board keeps them.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Who {
    Person { id: String },
    Agent { name: String },
}
/// The column `authors` of a card.
#[derive(Serialize, Deserialize)]
struct Authors {
    made: Option<Who>,
    changed: Option<Who>,
    /// The version of the card that `changed` is about. A version of the program that does not know this column raises the other one alone.
    version: i64,
}

pub const TITLE: usize = 200;
pub const NOTE: usize = 4000;
const PROJECT: usize = 80;
const STEP: usize = 120;
const CARDS: i64 = 2000;
/// An agent that says nothing for this long is no longer working: the board does not pretend.
const SILENT_S: i64 = 20 * 60;
const GONE_S: i64 = 24 * 3600;
const KEEP_EVENTS: i64 = 1000;
const REPLAY: i64 = 300;
/// More new cards than this at once arrive as one `reset` instead of a parade.
const BULK: usize = 12;

pub struct Store {
    con: Mutex<Connection>,
    pub live: broadcast::Sender<News>,
}

/// A numbered event. `t3`: it tells something about T3 Code, so not every key may see it.
#[derive(Clone, Debug)]
pub struct News {
    pub t3: bool,
    pub body: Value,
}
impl News {
    fn new(source: Option<&str>, body: Value) -> Self {
        Self { t3: source == Some(Source::T3.key()) || body["type"] == "t3", body }
    }
}
type Events = Vec<News>;

/// Adds a column to a table made by an earlier version.
pub fn add_column(c: &Connection, table: &str, name: &str, kind: &str) -> rusqlite::Result<()> {
    let there = || c.query_row("SELECT count(*) FROM pragma_table_info(?1) WHERE name=?2", [table, name], |r| r.get::<_, i64>(0)).map(|n| n > 0);
    if there()? {
        return Ok(());
    }
    match c.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {name} {kind}")) {
        // Another `boardlings` command did it at the same moment.
        Err(_) if there()? => Ok(()),
        r => r,
    }
}

fn seq(t: &Connection) -> Res<i64> {
    Ok(t.query_row("SELECT seq FROM sqlite_sequence WHERE name='events'", [], |r| r.get(0)).optional()?.unwrap_or(0))
}
fn event(t: &Transaction, evs: &mut Events, source: Option<Source>, kind: &str, more: Value) -> Res<()> {
    let mut b = Map::new();
    b.insert("at".into(), json!(util::now()));
    b.insert("type".into(), json!(kind));
    if let Value::Object(m) = more {
        b.extend(m);
    }
    t.execute("INSERT INTO events(source,body) VALUES(?1,?2)", params![source.map(Source::key), Value::Object(b.clone()).to_string()])?;
    b.insert("seq".into(), json!(t.last_insert_rowid()));
    evs.push(News::new(source.map(Source::key), Value::Object(b)));
    Ok(())
}
fn find(t: &Connection, id: &str) -> Res<Option<Card>> {
    let found = t.query_row("SELECT data,authors FROM cards WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
    found.map(|(data, authors)| whole(data, authors)).transpose()
}
/// A card with who made it and who changed it.
fn whole(data: String, authors: Option<String>) -> Res<Card> {
    let mut c: Card = serde_json::from_str(&data)?;
    if let Some(a) = authors.and_then(|a| serde_json::from_str::<Authors>(&a).ok()) {
        c.changed_by = a.changed.filter(|_| a.version == c.version);
        c.made_by = a.made;
    }
    Ok(c)
}
fn card(t: &Connection, id: &str) -> Res<Card> {
    find(t, id)?.ok_or(Fail(404, "not_found", "This card does not exist.".into()))
}
fn put(t: &Transaction, c: &Card) -> Res<()> {
    let mut data = serde_json::to_value(c)?;
    if let Some(p) = &c.t3_project {
        data["t3Project"] = json!(p);
    }
    if let Some(o) = data.as_object_mut() {
        o.retain(|k, _| k != "madeBy" && k != "changedBy");
    }
    let authors = Authors { made: c.made_by.clone(), changed: c.changed_by.clone(), version: c.version };
    let authors = (authors.made.is_some() || authors.changed.is_some()).then(|| serde_json::to_string(&authors)).transpose()?;
    t.execute("INSERT INTO cards(id,source,data,authors) VALUES(?1,?2,?3,?4) ON CONFLICT(id) DO UPDATE SET data=?3, authors=?4", params![c.id, c.source.key(), data.to_string(), authors])?;
    Ok(())
}
fn agent(t: &Connection, id: &str) -> Res<Option<Agent>> {
    let d: Option<String> = t.query_row("SELECT data FROM agents WHERE id=?1", [id], |r| r.get(0)).optional()?;
    Ok(d.map(|d| serde_json::from_str(&d)).transpose()?)
}
fn all<T: serde::de::DeserializeOwned>(t: &Connection, sql: &str, p: impl rusqlite::Params) -> Res<Vec<T>> {
    let mut v = vec![];
    for d in t.prepare(sql)?.query_map(p, |r| r.get::<_, String>(0))? {
        v.push(serde_json::from_str(&d?)?);
    }
    Ok(v)
}
/// Version 0.2.0 stored the nickname of the account in the name of an agent. Here every name comes from its `kind` again,
/// without waiting for T3 Code. Nothing else changes, so that version still opens the file.
fn rename_agents(c: &mut Connection) -> rusqlite::Result<()> {
    if misnamed(c)?.is_empty() {
        return Ok(());
    }
    // Reads again with the file held, since a board may be running on it.
    let t = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    for (write, data, id) in misnamed(&t)? {
        t.execute(write, params![data, id])?;
    }
    // A page that stayed open has the old names: it reads the board again.
    t.execute("INSERT INTO events(source,body) VALUES(NULL,?1)", [json!({ "at": util::now(), "type": "reset" }).to_string()])?;
    t.commit()
}
/// What to write, the corrected record and its row.
fn misnamed(c: &Connection) -> rusqlite::Result<Vec<(&'static str, String, i64)>> {
    let mut wrong = vec![];
    for (read, write, places) in [
        ("SELECT rowid,data FROM cards WHERE source='t3'", "UPDATE cards SET data=?1 WHERE rowid=?2", &["/agent"][..]),
        ("SELECT rowid,data FROM agents WHERE source='t3'", "UPDATE agents SET data=?1 WHERE rowid=?2", &[""]),
        ("SELECT rowid,body FROM events WHERE source='t3'", "UPDATE events SET body=?1 WHERE rowid=?2", &["/agent", "/card/agent"]),
    ] {
        for row in c.prepare(read)?.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
            let (id, text) = row?;
            let Ok(mut v) = serde_json::from_str::<Value>(&text) else { continue };
            let mut changed = false;
            for place in places {
                let Some(agent) = v.pointer_mut(place) else { continue };
                let Some(name) = agent["kind"].as_str().map(crate::t3::known_name) else { continue };
                if agent["name"] != name.as_str() {
                    agent["name"] = json!(name);
                    changed = true;
                }
            }
            if changed {
                wrong.push((write, v.to_string(), id));
            }
        }
    }
    Ok(wrong)
}
/// Stores the agent and announces it when something visible changed.
fn put_agent(t: &Transaction, evs: &mut Events, source: Source, a: &Agent) -> Res<()> {
    let old = agent(t, &a.worker.id)?;
    t.execute("INSERT INTO agents(id,source,data) VALUES(?1,?2,?3) ON CONFLICT(id) DO UPDATE SET data=?3", params![a.worker.id, source.key(), serde_json::to_string(a)?])?;
    if old.is_none_or(|o| o.worker != a.worker || o.card != a.card || o.said != a.said) {
        event(t, evs, Some(source), "agent", json!({ "agent": a }))?;
    }
    Ok(())
}
fn drop_agent(t: &Transaction, evs: &mut Events, source: Source, id: &str) -> Res<()> {
    if t.execute("DELETE FROM agents WHERE id=?1", [id])? > 0 {
        event(t, evs, Some(source), "agent_gone", json!({ "id": id }))?;
    }
    Ok(())
}
/// Names what happened to a card, stores it and announces it. `who`: whose change it is. `None`: the board itself, or the place a card mirrors.
fn save(t: &Transaction, evs: &mut Events, who: Option<&Actor>, old: &Card, new: &mut Card) -> Res<()> {
    if old.looks_like(new) {
        return Ok(());
    }
    new.changed_by = who.and_then(Actor::who);
    new.version = old.version + 1;
    put(t, new)?;
    let kind = match (old.column, new.column) {
        (a, b) if a == b && Card { agent: old.agent.clone(), ..new.clone() }.looks_like(old) => "progress",
        (a, b) if a == b => "edited",
        (_, Column::Done) => "done",
        (Column::Done, _) => "sent_back",
        _ => "moved",
    };
    event(t, evs, Some(new.source), kind, json!({ "card": new, "before": { "column": old.column } }))
}
/// Takes whoever is on the card off it.
fn detach(t: &Transaction, evs: &mut Events, c: &mut Card, state: State, said: Option<Said>) -> Res<()> {
    let Some(w) = c.agent.take() else { return Ok(()) };
    if let Some(mut a) = agent(t, &w.id)? {
        a.card = None;
        a.worker.state = state;
        a.tell(said);
        put_agent(t, evs, c.source_of_agent(&w), &a)?;
    }
    Ok(())
}
impl Card {
    fn source_of_agent(&self, w: &Worker) -> Source {
        // A key's agent can work on a card of yours or of the example.
        if w.id.starts_with(KEY_AGENT) {
            Source::Agent
        } else {
            self.source
        }
    }
}
const KEY_AGENT: &str = "agent-";

fn text(v: &Value, name: &str, max: usize) -> Res<String> {
    let s = match v {
        Value::Null => "",
        Value::String(s) => s.trim(),
        _ => return Err(Fail(422, "bad_field", format!("{name} has to be text."))),
    };
    if s.chars().count() > max {
        return Err(Fail(422, "too_long", format!("{name} is longer than {max} characters.")));
    }
    Ok(s.into())
}
/// Applies the fields a caller sent. Fields nobody may write are refused by name.
fn apply(c: &mut Card, body: &Value) -> Res<()> {
    let Some(o) = body.as_object() else { return fail(400, "bad_json", "Send a JSON object.") };
    for (k, v) in o {
        // Written by someone now, even if the words are the same.
        c.example.retain(|field| field != k);
        match k.as_str() {
            "title" => c.title = text(v, "The title", TITLE)?,
            "note" => c.note = text(v, "The note", NOTE)?,
            "project" => c.project = Some(text(v, "The project", PROJECT)?).filter(|s| !s.is_empty()),
            "link" => {
                let l = text(v, "The link", 2000)?;
                c.link = if l.is_empty() { None } else { Some(util::web_link(&l).ok_or(Fail(422, "bad_link", "A link starts with http:// or https://.".into()))?) };
            }
            "column" => c.column = serde_json::from_value(v.clone()).map_err(|_| Fail(422, "bad_column", "The column is you, next, working, waiting or done.".into()))?,
            "version" => {}
            _ => return Err(Fail(422, "unknown_field", format!("{} cannot be written.", clip(k, 40)))),
        }
    }
    if c.title.is_empty() {
        return fail(422, "no_title", "Give the card a title.");
    }
    Ok(())
}
fn writable(c: &Card) -> Res<()> {
    if c.read_only {
        return fail(409, "read_only", "This card mirrors a T3 Code conversation. Change it there.");
    }
    Ok(())
}

impl Store {
    /// `None` keeps the board in memory only.
    pub fn open(path: Option<&Path>) -> rusqlite::Result<Self> {
        Self::ready(match path {
            Some(p) => Connection::open(p)?,
            None => Connection::open_in_memory()?,
        })
    }
    /// Never makes the file: one that is missing is an error, not an empty board.
    pub fn open_existing(path: &Path) -> rusqlite::Result<Self> {
        Self::ready(Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX)?)
    }
    fn ready(mut c: Connection) -> rusqlite::Result<Self> {
        c.execute_batch(
            "PRAGMA busy_timeout=5000; PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA secure_delete=ON;
             CREATE TABLE IF NOT EXISTS cards(ord INTEGER PRIMARY KEY AUTOINCREMENT, id TEXT NOT NULL UNIQUE, source TEXT NOT NULL, data TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS agents(id TEXT PRIMARY KEY, source TEXT NOT NULL, data TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS events(seq INTEGER PRIMARY KEY AUTOINCREMENT, source TEXT, body TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS touched(id TEXT PRIMARY KEY);
             CREATE TABLE IF NOT EXISTS settings(k TEXT PRIMARY KEY, v TEXT NOT NULL);",
        )?;
        // The agent that made the card. Empty for the others, and for cards from before this column.
        add_column(&c, "cards", "maker", "TEXT")?;
        add_column(&c, "cards", "authors", "TEXT")?;
        rename_agents(&mut c)?;
        Ok(Self { con: Mutex::new(c), live: broadcast::channel(256).0 })
    }
    /// A space made by hand starts empty, and its events do not start at 1: see `spaces::first_number`.
    pub fn begin(&self) -> Res<()> {
        lock(&self.con).execute("INSERT INTO sqlite_sequence(name,seq) VALUES('events',?1)", [crate::spaces::first_number()])?;
        self.set("demo", "off")
    }
    /// A change happens whole or not at all, and is announced only once stored. The announcement leaves with the lock
    /// still held, so the channel follows the order of the numbers.
    fn change<T>(&self, f: impl FnOnce(&Transaction, &mut Events) -> Res<T>) -> Res<T> {
        let mut c = lock(&self.con);
        let t = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let mut evs = vec![];
        let r = f(&t, &mut evs)?;
        t.commit()?;
        for e in evs {
            let _ = self.live.send(e);
        }
        Ok(r)
    }
    pub fn setting(&self, k: &str) -> Res<Option<String>> {
        Ok(lock(&self.con).query_row("SELECT v FROM settings WHERE k=?1", [k], |r| r.get(0)).optional()?)
    }
    pub fn set(&self, k: &str, v: &str) -> Res<()> {
        lock(&self.con).execute("INSERT INTO settings VALUES(?1,?2) ON CONFLICT(k) DO UPDATE SET v=?2", [k, v])?;
        Ok(())
    }
    pub fn count(&self, source: Option<Source>) -> Res<i64> {
        Ok(lock(&self.con).query_row("SELECT count(*) FROM cards WHERE ?1 IS NULL OR source=?1", [source.map(Source::key)], |r| r.get(0))?)
    }
    pub fn board(&self) -> Res<Value> {
        self.view(true)
    }
    /// The board, with or without what came from T3 Code.
    pub fn view(&self, t3: bool) -> Res<Value> {
        let mut c = lock(&self.con);
        let t = c.transaction()?;
        let rows: Vec<_> = t.prepare("SELECT data,authors FROM cards WHERE ?1 OR source<>'t3' ORDER BY ord")?.query_map([t3], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
        let cards = rows.into_iter().map(|(data, authors)| whole(data, authors)).collect::<Res<Vec<_>>>()?;
        let agents: Vec<Agent> = all(&t, "SELECT data FROM agents WHERE ?1 OR source<>'t3' ORDER BY rowid", [t3])?;
        Ok(json!({ "seq": seq(&t)?, "now": util::now(), "cards": cards, "agents": agents }))
    }
    pub fn card(&self, id: &str) -> Res<Card> {
        card(&lock(&self.con), id)
    }
    /// What the page missed. `None` means it missed too much and should load the board again.
    pub fn since(&self, from: i64) -> Res<Option<Events>> {
        let c = lock(&self.con);
        let last = seq(&c)?;
        if from < 0 || from > last || last - from > REPLAY {
            return Ok(None);
        }
        let mut v = vec![];
        for l in c.prepare("SELECT seq,body,source FROM events WHERE seq>?1 ORDER BY seq")?.query_map([from], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?)))? {
            let (n, b, source) = l?;
            let mut e: Value = serde_json::from_str(&b)?;
            e["seq"] = json!(n);
            v.push(News::new(source.as_deref(), e));
        }
        // A hole means those events were wiped (T3 Code was disconnected, the example ended).
        let whole = v.len() as i64 == last - from && !v.iter().any(|e| e.body["type"] == "reset");
        Ok(whole.then_some(v))
    }
    /// Announces something that is not a card, such as the state of the T3 Code connection.
    pub fn announce(&self, kind: &str, more: Value) -> Res<()> {
        self.change(|t, evs| event(t, evs, None, kind, more))
    }

    // ---- your cards and the agents' ----
    pub fn create(&self, who: &Actor, body: &Value) -> Res<Card> {
        self.change(|t, evs| {
            let source = if matches!(who, Actor::You(_)) { Source::You } else { Source::Agent };
            let mut c = Card::new(util::new_id(), source, String::new(), Column::Next);
            if body.get("title").is_none() {
                return fail(422, "no_title", "Give the card a title.");
            }
            apply(&mut c, body)?;
            let n: i64 = t.query_row("SELECT count(*) FROM cards WHERE source IN ('you','agent')", [], |r| r.get(0))?;
            if n >= CARDS {
                return fail(422, "board_full", "The board is full. Delete some cards first.");
            }
            c.done_at = (c.column == Column::Done).then(util::now);
            c.made_by = who.who();
            put(t, &c)?;
            if let Actor::Agent(name) = who {
                t.execute("UPDATE cards SET maker=?2 WHERE id=?1", [&c.id, name])?;
            }
            event(t, evs, Some(source), "created", json!({ "card": c }))?;
            Ok(c)
        })
    }
    pub fn edit(&self, who: &Actor, id: &str, body: &Value) -> Res<Card> {
        self.change(|t, evs| {
            let old = card(t, id)?;
            writable(&old)?;
            match body.get("version") {
                None | Some(Value::Null) => {}
                Some(v) if v.as_i64() == Some(old.version) => {}
                Some(_) => return fail(409, "stale", "Someone changed this card first. Load it again."),
            }
            let mut c = old.clone();
            apply(&mut c, body)?;
            c.updated_at = util::now();
            if c.column != old.column {
                c.done_at = (c.column == Column::Done).then(util::now);
                c.reason = None;
                if c.column != Column::Working {
                    let said = (c.column == Column::Done).then(|| Said::Finished { title: clip(&c.title, 80), example: c.example.iter().any(|f| f == "title") });
                    detach(t, evs, &mut c, State::Idle, said)?;
                }
            }
            touch(t, &c)?;
            save(t, evs, Some(who), &old, &mut c)?;
            Ok(c)
        })
    }
    pub fn delete(&self, who: &Actor, id: &str) -> Res<()> {
        self.change(|t, evs| {
            let mut c = card(t, id)?;
            writable(&c)?;
            if let Actor::Agent(name) = who {
                let maker: Option<String> = t.query_row("SELECT maker FROM cards WHERE id=?1", [id], |r| r.get(0))?;
                if maker.as_ref() != Some(name) {
                    return fail(403, "not_yours", "An agent can only delete the cards it made.");
                }
            }
            detach(t, evs, &mut c, State::Idle, None)?;
            touch(t, &c)?;
            t.execute("DELETE FROM cards WHERE id=?1", [id])?;
            event(t, evs, Some(c.source), "removed", json!({ "id": id }))
        })
    }
    pub fn work(&self, who: &Actor, id: &str, step: &Value) -> Res<Card> {
        let Actor::Agent(name) = who else { return fail(403, "agents_only", "Only an agent with a key can say it is working.") };
        let step = text(step, "The step", STEP)?;
        if step.is_empty() {
            return fail(422, "no_step", "Say what you are doing.");
        }
        let me = Worker { id: format!("{KEY_AGENT}{name}"), name: name.clone(), kind: "agent".into(), model: None, state: State::Working, step };
        self.change(|t, evs| {
            let old = card(t, id)?;
            writable(&old)?;
            if old.column == Column::Done {
                return fail(409, "done", "This card is done. Move it back before working on it.");
            }
            if old.agent.as_ref().is_some_and(|a| a.id != me.id) {
                return fail(409, "taken", "Another agent is on this card.");
            }
            // An agent is in one place at a time.
            if let Some(other) = agent(t, &me.id)?.and_then(|a| a.card).filter(|c| c != id) {
                stop(t, evs, Some(who), &other, State::Idle, None)?;
            }
            let mut c = old.clone();
            c.agent = Some(me.clone());
            c.column = Column::Working;
            c.reason = None;
            c.updated_at = util::now();
            touch(t, &c)?;
            save(t, evs, Some(who), &old, &mut c)?;
            put_agent(t, evs, Source::Agent, &Agent { worker: me, card: Some(id.into()), seen_at: util::now(), said: None })?;
            Ok(c)
        })
    }
    pub fn stop_work(&self, who: &Actor, id: &str) -> Res<Card> {
        self.change(|t, evs| {
            let c = card(t, id)?;
            writable(&c)?;
            if let (Actor::Agent(n), Some(a)) = (who, &c.agent) {
                if a.id != format!("{KEY_AGENT}{n}") {
                    return fail(403, "not_yours", "Another agent is on this card.");
                }
            }
            touch(t, &c)?;
            stop(t, evs, Some(who), id, State::Idle, None)?;
            card(t, id)
        })
    }
    /// Silent agents stop working, agents without a key leave, and old events go.
    pub fn sweep(&self, now: i64, keys: &[String]) -> Res<()> {
        self.change(|t, evs| {
            let agents: Vec<Agent> = all(t, "SELECT data FROM agents WHERE source='agent'", [])?;
            for mut a in agents {
                let quiet = now - util::seconds_of(&a.seen_at).unwrap_or(0);
                let known = keys.iter().any(|k| format!("{KEY_AGENT}{k}") == a.worker.id);
                if known && quiet <= SILENT_S {
                    continue;
                }
                if let Some(c) = a.card.take() {
                    stop(t, evs, None, &c, State::Away, Some(Said::Silent))?;
                    a.tell(Some(Said::Silent));
                }
                if !known || quiet > GONE_S {
                    drop_agent(t, evs, Source::Agent, &a.worker.id)?;
                } else if a.worker.state != State::Away {
                    a.worker.state = State::Away;
                    put_agent(t, evs, Source::Agent, &a)?;
                }
            }
            t.execute("DELETE FROM events WHERE seq<=?1", [seq(t)? - KEEP_EVENTS])?;
            Ok(())
        })
    }

    // ---- cards that mirror another place ----
    /// Makes the cards of `source` match `cards`, announcing only what changed.
    pub fn mirror(&self, source: Source, cards: Vec<Card>) -> Res<()> {
        self.change(|t, evs| {
            let old: Vec<Card> = all(t, "SELECT data FROM cards WHERE source=?1", [source.key()])?;
            let mut old: HashMap<String, Card> = old.into_iter().map(|c| (c.id.clone(), c)).collect();
            let bulk = cards.iter().filter(|c| !old.contains_key(&c.id)).count() > BULK;
            let mut busy = HashSet::new();
            for mut c in cards {
                match old.remove(&c.id) {
                    Some(o) => {
                        save(t, evs, None, &o, &mut c)?;
                        // Not in what `save` compares: nobody sees it.
                        if c.t3_project != o.t3_project {
                            t.execute("UPDATE cards SET data=json_set(data,'$.t3Project',?2) WHERE id=?1", params![c.id, c.t3_project])?;
                        }
                        if let Some(w) = c.agent.clone() {
                            put_agent(t, evs, source, &Agent { worker: w, card: Some(c.id.clone()), seen_at: c.updated_at.clone(), said: None })?;
                        }
                    }
                    None => arrive(t, evs, &c)?,
                }
                busy.extend(c.agent.map(|w| w.id));
            }
            for id in old.into_keys() {
                t.execute("DELETE FROM cards WHERE id=?1", [&id])?;
                event(t, evs, Some(source), "removed", json!({ "id": id }))?;
            }
            let agents: Vec<Agent> = all(t, "SELECT data FROM agents WHERE source=?1", [source.key()])?;
            for a in agents.iter().filter(|a| !busy.contains(&a.worker.id)) {
                drop_agent(t, evs, source, &a.worker.id)?;
            }
            if bulk {
                evs.clear();
                event(t, evs, None, "reset", Value::Null)?;
            }
            Ok(())
        })
    }
    // ---- conversations that change spaces ----
    // The old space keeps no trace: a `removed` event would name the card, and older events quote it. Those of the other
    // conversations go too, and an open page reads the board again.
    /// Lets go of the cards that are in another space now, by id.
    pub fn let_go(&self, ids: &HashSet<String>) -> Res<()> {
        let mut any = false;
        self.change(|t, evs| {
            let mut q = t.prepare("SELECT id FROM cards WHERE source='t3' UNION SELECT coalesce(body->>'$.card.id', body->>'$.agent.id', body->>'$.id') FROM events WHERE source='t3'")?;
            let here = q.query_map([], |r| r.get::<_, Option<String>>(0))?.collect::<Result<Vec<_>, _>>()?;
            for id in here.iter().flatten().filter(|id| ids.contains(*id)) {
                any = true;
                t.execute("DELETE FROM cards WHERE id=?1", [id])?;
                t.execute("DELETE FROM agents WHERE id=?1", [id])?;
            }
            if any {
                forget_t3_events(t, evs)?;
            }
            Ok(())
        })?;
        if any {
            self.settle()?;
        }
        Ok(())
    }
    /// Takes out the cards of a T3 Code project, to give them to another space.
    pub fn take_project(&self, project: &str) -> Res<Vec<Card>> {
        let cards = self.change(|t, evs| {
            let cards: Vec<Card> = all(t, "SELECT data FROM cards WHERE source='t3' AND data->>'$.t3Project'=?1 ORDER BY ord", [project])?;
            for c in &cards {
                t.execute("DELETE FROM cards WHERE id=?1", [&c.id])?;
                t.execute("DELETE FROM agents WHERE id=?1", [&c.id])?;
            }
            // Even with no card left: the events do not say the project of a conversation that is gone.
            forget_t3_events(t, evs)?;
            Ok(cards)
        })?;
        self.settle()?;
        Ok(cards)
    }
    pub fn adopt(&self, cards: &[Card]) -> Res<()> {
        self.change(|t, evs| {
            for c in cards.iter() {
                if find(t, &c.id)?.is_none() {
                    arrive(t, evs, c)?;
                }
            }
            if evs.len() > BULK {
                evs.clear();
                event(t, evs, None, "reset", Value::Null)?;
            }
            Ok(())
        })
    }
    /// Lets go of the T3 Code cards without a known project, which may belong to another space, and of every T3 Code event.
    pub fn forget_strays(&self) -> Res<()> {
        self.change(|t, evs| {
            t.execute("DELETE FROM cards WHERE source='t3' AND data->>'$.t3Project' IS NULL", [])?;
            t.execute("DELETE FROM agents WHERE source='t3' AND id NOT IN (SELECT id FROM cards)", [])?;
            forget_t3_events(t, evs)
        })?;
        self.settle()
    }
    /// The write-ahead log would keep the old pages around.
    fn settle(&self) -> Res<()> {
        Ok(lock(&self.con).query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?)
    }
    /// The cards that came from T3 Code, as they were left.
    pub fn mirrored(&self) -> Res<Vec<Card>> {
        all(&lock(&self.con), "SELECT data FROM cards WHERE source='t3' ORDER BY ord", [])
    }
    /// The place being mirrored went quiet: its agents stop moving, the cards stay.
    pub fn mirror_away(&self, source: Source) -> Res<()> {
        let mut cards: Vec<Card> = all(&lock(&self.con), "SELECT data FROM cards WHERE source=?1 ORDER BY ord", [source.key()])?;
        for a in cards.iter_mut().filter_map(|c| c.agent.as_mut()) {
            a.state = State::Away;
        }
        self.mirror(source, cards)
    }
    /// Forgets a source: its cards, its agents and every event that quoted them.
    pub fn purge(&self, source: Source) -> Res<()> {
        let k = source.key();
        self.change(|t, evs| {
            let n = t.execute("DELETE FROM cards WHERE source=?1", [k])? + t.execute("DELETE FROM agents WHERE source=?1", [k])? + t.execute("DELETE FROM events WHERE source=?1", [k])?;
            if source == Source::Demo {
                t.execute("DELETE FROM touched", [])?;
                // A key's agent may have been playing with an example card.
                let left: Vec<Agent> = all(t, "SELECT data FROM agents WHERE source='agent'", [])?;
                for mut a in left {
                    if a.card.as_deref().is_some_and(|c| matches!(find(t, c), Ok(None))) {
                        a.card = None;
                        a.worker.state = State::Idle;
                        a.tell(None);
                        put_agent(t, evs, Source::Agent, &a)?;
                    }
                }
            }
            if n > 0 {
                event(t, evs, None, "reset", Value::Null)?;
            }
            Ok(())
        })?;
        self.settle()
    }
    /// Changes one example card from the script, unless someone already played with it.
    pub fn play(&self, id: &str, f: impl FnOnce(&mut Card)) -> Res<()> {
        self.change(|t, evs| {
            if t.query_row("SELECT 1 FROM touched WHERE id=?1", [id], |_| Ok(())).optional()?.is_some() {
                return Ok(());
            }
            let Some(old) = find(t, id)? else { return Ok(()) };
            let mut c = old.clone();
            f(&mut c);
            c.updated_at = util::now();
            c.done_at = (c.column == Column::Done).then(|| old.done_at.clone().unwrap_or_else(util::now));
            save(t, evs, None, &old, &mut c)?;
            match (&old.agent, c.agent) {
                (_, Some(w)) => put_agent(t, evs, Source::Demo, &Agent { worker: w, card: Some(c.id), seen_at: c.updated_at, said: None }),
                (Some(w), None) => {
                    let idle = Worker { state: State::Idle, step: String::new(), ..w.clone() };
                    put_agent(t, evs, Source::Demo, &Agent { worker: idle, card: None, seen_at: c.updated_at, said: None })
                }
                _ => Ok(()),
            }
        })
    }
}
/// Puts a card that comes from another place on the board, with whoever is on it.
fn arrive(t: &Transaction, evs: &mut Events, c: &Card) -> Res<()> {
    put(t, c)?;
    event(t, evs, Some(c.source), "created", json!({ "card": c }))?;
    match &c.agent {
        Some(w) => put_agent(t, evs, c.source, &Agent { worker: w.clone(), card: Some(c.id.clone()), seen_at: c.updated_at.clone(), said: None }),
        None => Ok(()),
    }
}
fn forget_t3_events(t: &Transaction, evs: &mut Events) -> Res<()> {
    if t.execute("DELETE FROM events WHERE source='t3'", [])? > 0 {
        event(t, evs, None, "reset", Value::Null)?;
    }
    Ok(())
}
/// The example script leaves alone a card that a person or a real agent changed.
fn touch(t: &Transaction, c: &Card) -> Res<()> {
    if c.source == Source::Demo {
        t.execute("INSERT OR IGNORE INTO touched VALUES(?1)", [&c.id])?;
    }
    Ok(())
}
fn stop(t: &Transaction, evs: &mut Events, who: Option<&Actor>, id: &str, state: State, said: Option<Said>) -> Res<()> {
    let Some(old) = find(t, id)? else { return Ok(()) };
    let mut c = old.clone();
    detach(t, evs, &mut c, state, said)?;
    if c.column == Column::Working {
        c.column = Column::Next;
    }
    c.updated_at = util::now();
    save(t, evs, who, &old, &mut c)
}
