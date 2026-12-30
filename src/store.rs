//! The domain: every change goes through here, becomes a numbered event and only then reaches the page.
use crate::rules::{self, Rules, NAME};
use crate::util::{self, clip, lock};
use rusqlite::{params, Connection, OpenFlags, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use tokio::sync::broadcast;

mod reports;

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
/// Who a card is for. A card from before this has none.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Audience {
    You,
    Agent,
}
/// Why a card shows in a column where nobody put it.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    OnlyYou,
}
/// What a card may say besides its title and note. Each one is left out of the answers while it is empty.
/// It is stored apart from the rest of the card, where an earlier version neither reads it nor writes over it.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct More {
    #[serde(rename = "for", skip_serializing_if = "Option::is_none")]
    pub audience: Option<Audience>,
    /// A day, `2027-01-31`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub due: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_step: Option<String>,
    /// Only while the card is waiting.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub waiting_for: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assignee: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// The answers to what the space asks, by the id of the question.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub brief: BTreeMap<String, String>,
    /// The person said that it is the turn of the agents, whatever the rule about cards for a person says. It never leaves the server.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub said: bool,
    /// What shows that it is done: a link or a sentence. Only while the card is done.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proof: Option<String>,
    /// How many comments it has.
    #[serde(skip_serializing_if = "zero")]
    pub comments: i64,
    /// The door it came through. Then its text was written by a program outside, and nobody here answers for it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub door: Option<reports::Through>,
}
fn zero(n: &i64) -> bool {
    *n == 0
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
    #[serde(flatten)]
    pub more: More,
    /// Worked out by `Rules::shown`, never stored.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<Why>,
    /// What it still has to say before an agent can take it. Worked out too.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missing: Vec<String>,
    /// Since when it is in the archive. Kept in a column of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archived: Option<String>,
    /// The fields that still have the words of the example, `title` and `note`: the page translates those, and only those.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub example: Vec<String>,
    /// T3 Code sent no title, so the one here is ours.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub untitled: bool,
    /// Who made the card, who changed it last, who gave its proof and who put it in the archive, when that is known. They are in a column of their own: a version that does not know them
    /// writes `data` again without them. What leaves the server goes through `App::sign` first, which turns people into names.
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub made_by: Option<Who>,
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub changed_by: Option<Who>,
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub proved_by: Option<Who>,
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub archived_by: Option<Who>,
    /// A conversation that stopped and that nobody closed. It is not done: its column is only where the versions that do not know this
    /// field have always shown it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub resting: bool,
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
            more: More::default(),
            why: None,
            missing: vec![],
            archived: None,
            example: vec![],
            untitled: false,
            made_by: None,
            changed_by: None,
            proved_by: None,
            archived_by: None,
            resting: false,
        }
    }
    /// The same to someone looking at the board: when it was made or last touched, and by whom, does not count.
    fn looks_like(&self, o: &Card) -> bool {
        Card { created_at: o.created_at.clone(), updated_at: o.updated_at.clone(), version: o.version, t3_project: o.t3_project.clone(), changed_by: o.changed_by.clone(), proved_by: o.proved_by.clone(), ..self.clone() } == *o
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
        /// The card came through this door. Then the title is empty: other agents read this, with nothing to say that a program
        /// outside wrote it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        door: Option<String>,
    },
    Silent,
}
impl Said {
    fn sentence(&self) -> String {
        match self {
            Self::Finished { door: Some(name), .. } => format!("Finished a card from the door {name}"),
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
    /// The person the board, or this space, belongs to, by the id of their account on the list. `None`: at this computer, or with the access key.
    You(Option<String>),
    /// Somebody else, by the id of their account: they do not settle what only the person settles.
    Guest(String),
    Agent(String),
    /// A program that can only report an error.
    Door(String),
}
impl Actor {
    /// As it is written next to a comment and in the history.
    fn json(&self) -> Value {
        match self {
            Actor::You(_) | Actor::Guest(_) => json!({ "kind": "you" }),
            Actor::Agent(name) => json!({ "kind": "agent", "name": name }),
            Actor::Door(name) => json!({ "kind": "door", "name": name }),
        }
    }
    /// The person's account. An agent has none, and neither has whoever came in without one.
    fn account(&self) -> Option<&str> {
        match self {
            Actor::You(id) => id.as_deref(),
            Actor::Guest(id) => Some(id),
            Actor::Agent(_) | Actor::Door(_) => None,
        }
    }
    fn who(&self) -> Option<Who> {
        match self {
            Actor::Agent(name) => Some(Who::Agent { name: name.clone() }),
            Actor::Door(name) => Some(Who::Door { name: name.clone() }),
            _ => self.account().map(|id| Who::Person { id: id.into() }),
        }
    }
}
/// Somebody who can be told apart, as the board keeps them.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Who {
    Person {
        id: String,
    },
    Agent {
        name: String,
    },
    /// A program outside, by the door it has.
    Door {
        name: String,
    },
}
/// The column `authors` of a card.
#[derive(Serialize, Deserialize)]
struct Authors {
    made: Option<Who>,
    changed: Option<Who>,
    /// The version of the card that `changed` and `proved` are about. A version of the program that does not know this column raises the
    /// other one alone.
    version: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    proved: Option<Who>,
    /// And when that was, since the archive does not touch the version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    archived: Option<(Who, String)>,
}

pub const TITLE: usize = 200;
pub const NOTE: usize = 4000;
const PROJECT: usize = 80;
const STEP: usize = 120;
const NEXT_STEP: usize = 200;
const ANSWER: usize = 2000;
const TAGS: usize = 10;
const CARDS: i64 = 2000;
const PROOF: usize = 500;
const COMMENT: usize = 4000;
const COMMENTS: i64 = 500;
/// The history of a card keeps its last changes.
const HISTORY: i64 = 300;
/// A text in the history is cut here. It says what changed; it is not a copy.
const TRACE: usize = 200;
const ARCHIVE: i64 = 20_000;
/// Cards of the archive in one answer.
const DRAWER: usize = 50;
/// An agent that says nothing for this long is no longer working: the board does not pretend.
const SILENT_S: i64 = 20 * 60;
const GONE_S: i64 = 24 * 3600;
const KEEP_EVENTS: i64 = 1000;
const REPLAY: i64 = 300;
/// More new cards than this at once, or cards that go to rest without having moved, arrive as one `reset` instead of a parade.
const BULK: usize = 12;

pub struct Store {
    con: Mutex<Connection>,
    /// The rules as the open pages know them.
    told: Mutex<rules::Kept>,
    /// Something of T3 Code that left may still be in the bytes of the file. See `scrub`.
    stained: AtomicBool,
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
/// The cards as they are stored. `rest` is what comes after the name of the table.
fn cards(t: &Connection, rest: &str, p: impl rusqlite::Params) -> Res<Vec<Card>> {
    let mut v = vec![];
    for r in t.prepare(&format!("SELECT data,more,archived,authors FROM cards {rest}"))?.query_map(p, |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, Option<String>>(2)?, r.get::<_, Option<String>>(3)?)))? {
        let (data, more, archived, authors) = r?;
        let mut c: Card = serde_json::from_str(&data)?;
        c.archived = archived;
        if let Some(a) = authors.and_then(|a| serde_json::from_str::<Authors>(&a).ok()) {
            if a.version == c.version {
                (c.changed_by, c.proved_by) = (a.changed, a.proved);
            }
            c.archived_by = a.archived.filter(|(_, at)| c.archived.as_ref() == Some(at)).map(|(who, _)| who);
            c.made_by = a.made;
        }
        if let Some(m) = more {
            c.more = serde_json::from_str(&m)?;
            // Also of a card from before anybody was written down.
            if let Some(d) = &c.more.door {
                c.made_by = Some(Who::Door { name: d.name.clone() });
            }
            // An earlier version moves a card without knowing what is here.
            if c.column != Column::Waiting {
                c.more.waiting_for = None;
            }
            if c.column != Column::Done {
                c.more.proof = None;
            }
            if matches!(c.column, Column::You | Column::Done) {
                c.more.said = false;
            }
        }
        v.push(c);
    }
    Ok(v)
}
fn find(t: &Connection, id: &str) -> Res<Option<Card>> {
    Ok(cards(t, "WHERE id=?1", [id])?.pop())
}
fn setting(t: &Connection, k: &str) -> Res<Option<String>> {
    Ok(t.query_row("SELECT v FROM settings WHERE k=?1", [k], |r| r.get(0)).optional()?)
}
fn kept_rules(t: &Connection) -> rusqlite::Result<rules::Kept> {
    let one = |k: &str| t.query_row("SELECT v FROM settings WHERE k=?1", [k], |r| r.get(0)).optional();
    Ok([one(rules::SETTING)?, one(rules::HIDDEN)?])
}
fn rules_of(t: &Connection) -> Res<Rules> {
    Rules::parse(&kept_rules(t)?)
}
fn card(t: &Connection, id: &str) -> Res<Card> {
    find(t, id)?.ok_or(Fail(404, "not_found", "This card does not exist.".into()))
}
/// The fields of a card that say who. `App::sign` turns them into names.
pub const BY: [&str; 4] = ["madeBy", "changedBy", "provedBy", "archivedBy"];
fn put(t: &Transaction, c: &Card) -> Res<()> {
    let mut data = serde_json::to_value(Card { more: More::default(), why: None, missing: vec![], archived: None, ..c.clone() })?;
    if let Some(p) = &c.t3_project {
        data["t3Project"] = json!(p);
    }
    if let Some(o) = data.as_object_mut() {
        o.retain(|k, _| !BY.contains(&k.as_str()));
    }
    let authors = Authors { made: c.made_by.clone(), changed: c.changed_by.clone(), version: c.version, proved: c.proved_by.clone(), archived: c.archived_by.clone().zip(c.archived.clone()) };
    let known = authors.made.is_some() || authors.changed.is_some() || authors.proved.is_some() || authors.archived.is_some();
    let authors = known.then(|| serde_json::to_string(&authors)).transpose()?;
    let more = (c.more != More::default()).then(|| serde_json::to_string(&c.more)).transpose()?;
    t.execute("INSERT INTO cards(id,source,data,more,authors) VALUES(?1,?2,?3,?4,?5) ON CONFLICT(id) DO UPDATE SET data=?3, more=?4, authors=?5", params![c.id, c.source.key(), data.to_string(), more, authors])?;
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
/// Names what happened to a card, stores it and announces it. `who`: whose change it is, also for the history. `None`: the board itself, or the place a card mirrors.
fn save(t: &Transaction, evs: &mut Events, who: Option<&Actor>, old: &Card, new: &mut Card) -> Res<()> {
    if old.looks_like(new) {
        new.updated_at = old.updated_at.clone(); // what is answered is what is stored
        return Ok(());
    }
    new.changed_by = who.and_then(Actor::who);
    if new.more.proof != old.more.proof {
        new.proved_by = new.changed_by.clone().filter(|_| new.more.proof.is_some());
    }
    new.version = old.version + 1;
    put(t, new)?;
    let rules = rules_of(t)?;
    let (before, after) = (rules.shown(old).column, rules.shown(new));
    trace(t, who, old, new, before, after.column)?;
    let kind = match (before, after.column) {
        (a, b) if a == b && Card { agent: old.agent.clone(), ..new.clone() }.looks_like(old) => "progress",
        (a, b) if a == b => "edited",
        (_, Column::Done) => "done",
        (Column::Done, _) => "sent_back",
        _ => "moved",
    };
    event(t, evs, Some(new.source), kind, json!({ "card": after, "before": { "column": before } }))
}
/// Writes down what changed on a card. Those of the example and the mirrors have no history.
fn trace(t: &Transaction, who: Option<&Actor>, old: &Card, new: &Card, before: Column, after: Column) -> Res<()> {
    if !matches!(new.source, Source::You | Source::Agent) {
        return Ok(());
    }
    let (mut a, mut b) = (serde_json::to_value(old)?, serde_json::to_value(new)?);
    (a["column"], b["column"]) = (json!(before), json!(after));
    // Each answer of the brief is a field of its own.
    for v in [&mut a, &mut b] {
        for (k, x) in v["brief"].take().as_object().into_iter().flatten() {
            v[format!("brief.{k}")] = x.clone();
        }
        // Who is on it, and not each step along the way.
        v["agent"] = v["agent"]["name"].take();
    }
    let short = |v: &Value| match v {
        Value::String(s) => json!(clip(s, TRACE)),
        v => v.clone(),
    };
    let fields: std::collections::BTreeSet<&String> = [&a, &b].into_iter().filter_map(|v| v.as_object()).flat_map(|o| o.keys()).collect();
    let skip = ["version", "updatedAt", "createdAt", "doneAt", "said", "comments", "why", "missing", "archived", "reason", "pulls", "door"];
    let changes: Vec<Value> = fields.into_iter().filter(|k| !skip.contains(&k.as_str()) && !BY.contains(&k.as_str()) && a[*k] != b[*k]).map(|k| json!({ "field": k, "from": short(&a[k]), "to": short(&b[k]) })).collect();
    if changes.is_empty() {
        return Ok(());
    }
    note(t, &new.id, who, "changed", changes)
}
/// A line in the history of a card.
fn note(t: &Transaction, id: &str, who: Option<&Actor>, what: &str, changes: Vec<Value>) -> Res<()> {
    let by = who.map_or(json!({ "kind": "board" }), Actor::json);
    t.execute("INSERT INTO history(card,at,who,what,changes,account) VALUES(?1,?2,?3,?4,?5,?6)", params![id, util::now(), by.to_string(), what, json!(changes).to_string(), who.and_then(Actor::account)])?;
    t.execute("DELETE FROM history WHERE card=?1 AND id<=(SELECT id FROM history WHERE card=?1 ORDER BY id DESC LIMIT 1 OFFSET ?2)", params![id, HISTORY])?;
    Ok(())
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
    /// All these words are somewhere in it, whatever the accents.
    fn says(&self, words: &[&str]) -> bool {
        let m = &self.more;
        let mut all = vec![self.title.as_str(), &self.note];
        all.extend([&self.project, &m.next_step, &m.assignee, &m.proof].into_iter().flatten().map(String::as_str));
        all.extend(m.tags.iter().chain(m.brief.values()).chain(m.door.as_ref().map(|d| &d.name)).map(String::as_str));
        let all = util::plain(&all.join(" "));
        words.iter().all(|w| all.contains(w))
    }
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

pub fn text(v: &Value, name: &str, max: usize) -> Res<String> {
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
/// A text of one line.
pub fn squeeze(v: &Value, name: &str, max: usize) -> Res<String> {
    let s = text(v, name, usize::MAX)?.split_whitespace().collect::<Vec<_>>().join(" ");
    text(&json!(s), name, max)
}
/// A day that exists, as `2027-01-31`.
fn day(s: &str) -> bool {
    let part = |from: usize, to: usize| s.get(from..to).filter(|p| p.bytes().all(|b| b.is_ascii_digit())).and_then(|p| p.parse::<u16>().ok());
    let whole = s.len() == 10 && s.as_bytes()[4] == b'-' && s.as_bytes()[7] == b'-';
    let (Some(y), Some(m), Some(d)) = (part(0, 4), part(5, 7), part(8, 10)) else { return false };
    whole && y >= 1900 && time::Month::try_from(m as u8).is_ok_and(|m| time::Date::from_calendar_date(y.into(), m, d as u8).is_ok())
}
fn tags(v: &Value) -> Res<Vec<String>> {
    let empty = vec![];
    let list = match v {
        Value::Null => &empty,
        Value::Array(l) => l,
        _ => return fail(422, "bad_field", "tags has to be a list."),
    };
    let mut all: Vec<String> = vec![];
    for t in list {
        if let Some(t) = rules::tag(t)?.filter(|t| !all.iter().any(|a| a.to_lowercase() == t.to_lowercase())) {
            all.push(t);
        }
    }
    if all.len() > TAGS {
        return Err(Fail(422, "too_many_tags", format!("A card has up to {TAGS} tags.")));
    }
    Ok(all)
}
/// Changes only the answers that were sent. An empty one is taken out.
fn brief(old: &mut BTreeMap<String, String>, v: &Value, rules: &Rules) -> Res<()> {
    let empty = Map::new();
    let sent = match v {
        Value::Null => {
            old.clear();
            &empty
        }
        Value::Object(o) => o,
        _ => return fail(422, "bad_field", "brief has to be an object."),
    };
    let asks = rules.asks();
    for (id, v) in sent {
        let known = asks.iter().any(|a| a.id == *id) || rules::KNOWN.iter().any(|k| k.0 == id) || old.contains_key(id);
        if !known {
            let all = asks.iter().map(|a| a.id.as_str()).collect::<Vec<_>>().join(", ");
            return Err(Fail(422, "unknown_ask", format!("This space does not ask for {}. It asks for: {all}.", clip(id, 40))));
        }
        let name = asks.iter().find(|a| a.id == *id).map_or(id.as_str(), |a| a.name());
        let s = text(v, name, ANSWER)?;
        if s.is_empty() {
            old.remove(id);
        } else {
            old.insert(id.clone(), s);
        }
    }
    Ok(())
}
/// Applies the fields a caller sent, except the column. Fields nobody may write are refused by name.
fn apply(c: &mut Card, body: &Value, rules: &Rules) -> Res<()> {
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
            "for" => c.more.audience = serde_json::from_value(v.clone()).map_err(|_| Fail(422, "bad_for", "A card is for you or for an agent.".into()))?,
            "due" => {
                c.more.due = Some(text(v, "The date", 40)?).filter(|s| !s.is_empty());
                if c.more.due.as_deref().is_some_and(|d| !day(d)) {
                    return fail(422, "bad_due", "The date is a day, such as 2027-01-31.");
                }
            }
            "nextStep" => c.more.next_step = Some(squeeze(v, "The next step", NEXT_STEP)?).filter(|s| !s.is_empty()),
            "waitingFor" => c.more.waiting_for = Some(squeeze(v, "The name", NAME)?).filter(|s| !s.is_empty()),
            "assignee" => c.more.assignee = Some(squeeze(v, "The name", NAME)?).filter(|s| !s.is_empty()),
            "tags" => c.more.tags = tags(v)?,
            "brief" => brief(&mut c.more.brief, v, rules)?,
            "proof" => c.more.proof = Some(text(v, "The proof", PROOF)?).filter(|s| !s.is_empty()),
            "column" | "version" => {}
            _ => return Err(Fail(422, "unknown_field", format!("{} cannot be written.", clip(k, 40)))),
        }
    }
    if c.title.is_empty() {
        return fail(422, "no_title", "Give the card a title.");
    }
    Ok(())
}
/// Settles the column after `apply`, and refuses what an agent may not do. `old`: the card before, `None` for a new one.
/// What the caller says wins. A card that waits for somebody is waiting, and the name goes when the wait is over.
fn settle_column(c: &mut Card, who: &Actor, old: Option<&Card>, body: &Value, rules: &Rules) -> Res<()> {
    let from = old.map(|o| rules.shown(o).column); // where everyone saw it
    let sent: Option<Column> = match &body["column"] {
        Value::Null => None,
        v => Some(serde_json::from_value(v.clone()).map_err(|_| Fail(422, "bad_column", "The column is you, next, working, waiting or done.".into()))?),
    };
    let named = !body["waitingFor"].is_null() && c.more.waiting_for.is_some();
    // It was said about a tag and a person in charge. A card that did not have both before has nothing to keep.
    c.more.said = old.is_some_and(|o| o.more.said && rules.only_you(o));
    match sent {
        Some(column) if named && column != Column::Waiting => return fail(422, "bad_wait", "waitingFor goes with the column waiting."),
        None if named => c.column = Column::Waiting,
        // Where it already shows: nothing was said, even when a rule is what put it there.
        Some(column) if Some(column) == from => {}
        Some(column) => {
            c.column = column;
            // The word of the person is above the rule. An agent cannot say it, but works on without undoing it.
            c.more.said = if matches!(who, Actor::You(_)) { column == Column::Next && old.is_some() } else { c.more.said && column != Column::You };
            // Put where a rule puts it anyway: it leaves when the rule stops holding.
            if column == Column::You {
                c.column = Column::Next;
                if rules.shown(c).column != Column::You {
                    c.column = Column::You;
                }
            }
        }
        None => {}
    }
    if c.column != Column::Waiting {
        c.more.waiting_for = None;
    }
    // When the tag or the person in charge changes, the rule holds again.
    c.more.said &= rules.only_you(c) && !matches!(c.column, Column::You | Column::Done);
    match (who, old) {
        (Actor::Agent(_), Some(old)) => rules.agent_may(old, c, sent)?,
        (Actor::Guest(_), Some(old)) => rules.guest_may(old, c, sent)?,
        // A new one is never turned away. It is kept for the person, and not as something started or finished.
        (_, None) if matches!(c.column, Column::Working | Column::Done) && rules.open_to(who, c).is_err() => (c.column, c.more.proof) = (Column::Next, None),
        _ => {}
    }
    // After the above, so an agent is not asked for the proof of a card it cannot finish.
    if c.column != Column::Done {
        if !body["proof"].is_null() && c.more.proof.is_some() {
            return fail(422, "bad_proof", "proof goes with the column done.");
        }
        c.more.proof = None;
    } else if rules.proof && c.more.proof.is_none() && c.source != Source::Demo && (from != Some(Column::Done) || body.get("proof").is_some()) {
        // `null` takes it away as an empty text does. A card that was done before the rule, and says nothing of it, stays as it is.
        return fail(422, "needs_proof", "This space asks for proof when a card is done. Send it in proof: a link, or a sentence that says how it was checked.");
    }
    Ok(())
}
fn writable(c: &Card) -> Res<()> {
    if c.read_only {
        return fail(409, "read_only", "This card mirrors a T3 Code conversation. Change it there.");
    }
    if c.archived.is_some() {
        return fail(409, "archived", "This card is in the archive. Bring it back first.");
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
             CREATE TABLE IF NOT EXISTS settings(k TEXT PRIMARY KEY, v TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS comments(id INTEGER PRIMARY KEY AUTOINCREMENT, card TEXT NOT NULL, at TEXT NOT NULL, who TEXT NOT NULL, text TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS history(id INTEGER PRIMARY KEY AUTOINCREMENT, card TEXT NOT NULL, at TEXT NOT NULL, who TEXT NOT NULL, what TEXT NOT NULL, changes TEXT NOT NULL);
             CREATE INDEX IF NOT EXISTS comments_card ON comments(card);
             CREATE INDEX IF NOT EXISTS history_card ON history(card);",
        )?;
        // The agent that made the card. Empty for the others, and for cards from before this column.
        add_column(&c, "cards", "maker", "TEXT")?;
        // `Authors`, as JSON.
        add_column(&c, "cards", "authors", "TEXT")?;
        // The person who wrote the line, by the id of their account. Apart from `who`, which stays as earlier versions read it.
        add_column(&c, "comments", "account", "TEXT")?;
        add_column(&c, "history", "account", "TEXT")?;
        // `More`, as JSON. Empty for a card that has none of it.
        add_column(&c, "cards", "more", "TEXT")?;
        // When it went to the archive. Empty for the cards on the board.
        add_column(&c, "cards", "archived", "TEXT")?;
        // In the file and not here, so they also hold while an earlier version, which knows neither, is using it.
        c.execute_batch(
            "CREATE TRIGGER IF NOT EXISTS card_gone AFTER DELETE ON cards BEGIN DELETE FROM comments WHERE card=old.id; DELETE FROM history WHERE card=old.id; END;
             CREATE TRIGGER IF NOT EXISTS card_reopened AFTER UPDATE OF data ON cards WHEN new.archived IS NOT NULL AND new.data->>'$.column'<>'done' BEGIN UPDATE cards SET archived=NULL WHERE id=new.id; END;
             -- What goes with a column does not come back with the next visit to it.
             CREATE TRIGGER IF NOT EXISTS card_moved AFTER UPDATE OF data ON cards WHEN new.more IS NOT NULL AND new.data->>'$.column'<>old.data->>'$.column' BEGIN
               UPDATE cards SET more=json_remove(more, iif(new.data->>'$.column'='done','$.none','$.proof'), iif(new.data->>'$.column'='waiting','$.none','$.waitingFor'), iif(new.data->>'$.column' IN ('you','done'),'$.said','$.none')) WHERE id=new.id; END;
             -- An event quotes the comment. Before the delete, while it is still known that there was one.
             CREATE TRIGGER IF NOT EXISTS card_quoted BEFORE DELETE ON cards WHEN EXISTS(SELECT 1 FROM comments WHERE card=old.id) BEGIN
               UPDATE events SET body=json_remove(body,'$.comment') WHERE body->>'$.type'='commented' AND body->>'$.card.id'=old.id; END;",
        )?;
        reports::tables(&c)?;
        rename_agents(&mut c)?;
        let told = kept_rules(&c)?;
        Ok(Self { con: Mutex::new(c), told: Mutex::new(told), stained: AtomicBool::new(true), live: broadcast::channel(256).0 })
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
        setting(&lock(&self.con), k)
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
        let rules = rules_of(&t)?;
        let cards: Vec<Card> = cards(&t, "WHERE archived IS NULL AND (?1 OR source<>'t3') ORDER BY ord", [t3])?.iter().map(|c| rules.shown(c)).collect();
        let agents: Vec<Agent> = all(&t, "SELECT data FROM agents WHERE ?1 OR source<>'t3' ORDER BY rowid", [t3])?;
        Ok(json!({ "seq": seq(&t)?, "now": util::now(), "cards": cards, "agents": agents, "rules": rules.json(), "leftOut": reports::left_out(&t)? }))
    }
    pub fn card(&self, id: &str) -> Res<Card> {
        let c = lock(&self.con);
        Ok(rules_of(&c)?.shown(&card(&c, id)?))
    }

    // ---- the rules of the space ----
    pub fn rules(&self) -> Res<Rules> {
        rules_of(&lock(&self.con))
    }
    /// Changes the rules. Cards may show somewhere else, so every open page reads the board again.
    pub fn change_rules(&self, body: &Value) -> Res<Rules> {
        self.change(|t, evs| {
            let old = rules_of(t)?;
            let mut r = old.clone();
            r.change(body)?;
            let kept = r.kept()?;
            if kept_rules(t)? == kept {
                return Ok(r);
            }
            for (k, v) in [rules::SETTING, rules::HIDDEN].into_iter().zip(&kept) {
                match v {
                    Some(v) => t.execute("INSERT INTO settings VALUES(?1,?2) ON CONFLICT(k) DO UPDATE SET v=?2", [k, v])?,
                    None => t.execute("DELETE FROM settings WHERE k=?1", [k])?,
                };
            }
            // What the person passed on was about the tag and the name of before.
            if !r.same_person(&old) {
                t.execute("UPDATE cards SET more=json_remove(more,'$.said') WHERE more->>'$.said'", [])?;
            }
            *lock(&self.told) = kept;
            event(t, evs, None, "reset", Value::Null)?;
            Ok(r)
        })
    }
    /// Tells the open pages when a `boardlings space set` changed the rules in the file.
    pub fn follow_rules(&self) -> Res<()> {
        if kept_rules(&lock(&self.con))? == *lock(&self.told) {
            return Ok(());
        }
        self.change(|t, evs| {
            *lock(&self.told) = kept_rules(t)?;
            event(t, evs, None, "reset", Value::Null)
        })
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

    /// The accounts of whoever did something here, as `App::sign` may name them: on a card, also in the archive, in a comment or in the history.
    pub fn accounts(&self, t3: bool) -> Res<HashSet<String>> {
        let c = lock(&self.con);
        let mut q = c.prepare(
            "WITH seen AS (SELECT id,authors FROM cards WHERE ?1 OR source<>'t3')
             SELECT j.value FROM seen, json_tree(seen.authors) j WHERE j.key='id' AND j.type='text'
             UNION SELECT account FROM comments WHERE account IS NOT NULL AND card IN (SELECT id FROM seen)
             UNION SELECT account FROM history WHERE account IS NOT NULL AND card IN (SELECT id FROM seen)",
        )?;
        let all = q.query_map([t3], |r| r.get(0))?.collect::<Result<_, _>>()?;
        Ok(all)
    }

    // ---- your cards and the agents' ----
    pub fn create(&self, who: &Actor, body: &Value) -> Res<Card> {
        self.change(|t, evs| {
            let source = if matches!(who, Actor::Agent(_)) { Source::Agent } else { Source::You };
            let mut c = Card::new(util::new_id(), source, String::new(), Column::Next);
            if body.get("title").is_none() {
                return fail(422, "no_title", "Give the card a title.");
            }
            let rules = rules_of(t)?;
            apply(&mut c, body, &rules)?;
            if source == Source::Agent && rules.chosen() && c.more.audience.is_none() {
                c.more.audience = Some(Audience::Agent);
            }
            settle_column(&mut c, who, None, body, &rules)?;
            let n: i64 = t.query_row("SELECT count(*) FROM cards WHERE archived IS NULL AND source IN ('you','agent')", [], |r| r.get(0))?;
            if n >= CARDS {
                return fail(422, "board_full", "The board is full. Archive or delete some cards first.");
            }
            c.done_at = (c.column == Column::Done).then(util::now);
            c.made_by = who.who();
            c.proved_by = c.made_by.clone().filter(|_| c.more.proof.is_some());
            put(t, &c)?;
            if let Actor::Agent(name) = who {
                t.execute("UPDATE cards SET maker=?2 WHERE id=?1", [&c.id, name])?;
            }
            note(t, &c.id, Some(who), "created", vec![])?;
            let c = rules.shown(&c);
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
            let rules = rules_of(t)?;
            let mut c = old.clone();
            apply(&mut c, body, &rules)?;
            settle_column(&mut c, who, Some(&old), body, &rules)?;
            c.updated_at = util::now();
            if c.column != old.column {
                c.done_at = (c.column == Column::Done).then(util::now);
                c.reason = None;
                if c.column != Column::Working {
                    let said = (c.column == Column::Done).then(|| Said::Finished {
                        title: if c.more.door.is_some() { String::new() } else { clip(&c.title, 80) },
                        example: c.example.iter().any(|f| f == "title"),
                        door: c.more.door.as_ref().map(|d| d.name.clone()),
                    });
                    detach(t, evs, &mut c, State::Idle, said)?;
                }
            }
            touch(t, &c)?;
            save(t, evs, Some(who), &old, &mut c)?;
            Ok(rules.shown(&c))
        })
    }
    pub fn delete(&self, who: &Actor, id: &str) -> Res<()> {
        let mut talked = false;
        self.change(|t, evs| {
            let mut c = card(t, id)?;
            talked = c.more.comments > 0 || c.more.door.is_some();
            if c.archived.is_none() || !matches!(who, Actor::You(_) | Actor::Guest(_)) {
                writable(&c)?; // a person may delete from the archive too
            }
            if let Actor::Agent(name) = who {
                let maker: Option<String> = t.query_row("SELECT maker FROM cards WHERE id=?1", [id], |r| r.get(0))?;
                if maker.as_ref() != Some(name) {
                    return fail(403, "not_yours", "An agent can only delete the cards it made.");
                }
            }
            // Deleting it to make it again without the tag would be a way around the person.
            rules_of(t)?.open_to(who, &c)?;
            detach(t, evs, &mut c, State::Idle, None)?;
            touch(t, &c)?;
            t.execute("DELETE FROM cards WHERE id=?1", [id])?;
            event(t, evs, Some(c.source), "removed", json!({ "id": id }))
        })?;
        // What people said on it, or what a program outside wrote, does not stay in the file.
        if talked {
            self.settle()?;
        }
        Ok(())
    }
    pub fn work(&self, who: &Actor, id: &str, step: &Value) -> Res<Card> {
        let me = worker(who, step)?;
        if me.step.is_empty() {
            return fail(422, "no_step", "Say what you are doing.");
        }
        self.change(|t, evs| start(t, evs, who, me, card(t, id)?))
    }
    // ---- the queue ----
    /// What an agent can take now: the closest date first, then the oldest.
    pub fn queue(&self) -> Res<Vec<Card>> {
        queue(&lock(&self.con))
    }
    /// Puts an agent on a card of the queue: this one, or the first. `None`: there is nothing to take.
    /// Looking and taking are one step, so two agents never leave with the same card.
    pub fn take(&self, who: &Actor, id: Option<&str>, step: &Value) -> Res<Option<Card>> {
        let me = worker(who, step)?;
        self.change(|t, evs| {
            // Two programs may share a key. The second one must not get the card of the first, nor push it back.
            if let Some(on) = agent(t, &me.id)?.and_then(|a| a.card) {
                return Err(Fail(409, "on_a_card", format!("You are already on the card {on}. Finish it or stop working on it first.")));
            }
            let c = match id {
                None => match queue(t)?.into_iter().next() {
                    Some(c) => card(t, &c.id)?,
                    None => return Ok(None),
                },
                Some(id) => {
                    let c = card(t, id)?;
                    writable(&c)?;
                    if c.agent.is_some() {
                        return fail(409, "taken", "Another agent is on this card.");
                    }
                    if !rules::ready(&rules_of(t)?.shown(&c)) {
                        return fail(409, "not_ready", "This card is not in the queue.");
                    }
                    c
                }
            };
            start(t, evs, who, me, c).map(Some)
        })
    }
    // ---- comments and history ----
    pub fn comments(&self, id: &str) -> Res<Vec<Value>> {
        let c = lock(&self.con);
        card(&c, id)?;
        lines(&c, "SELECT id,at,who,text,NULL,account FROM comments WHERE card=?1 ORDER BY id", id, ["who", "text", ""])
    }
    pub fn history(&self, id: &str) -> Res<Vec<Value>> {
        let c = lock(&self.con);
        card(&c, id)?;
        lines(&c, "SELECT id,at,who,what,changes,account FROM history WHERE card=?1 ORDER BY id", id, ["who", "what", "changes"])
    }
    /// A comment does not touch the version of the card: whoever is editing it has nothing to redo.
    pub fn comment(&self, who: &Actor, id: &str, body: &Value) -> Res<Value> {
        self.change(|t, evs| {
            let mut c = card(t, id)?;
            writable(&c)?;
            if let Some(k) = body.as_object().into_iter().flatten().map(|(k, _)| k).find(|k| *k != "text") {
                return Err(Fail(422, "unknown_field", format!("{} cannot be written.", clip(k, 40))));
            }
            let text = text(&body["text"], "The comment", COMMENT)?;
            if text.is_empty() {
                return fail(422, "no_text", "Write the comment.");
            }
            if c.more.comments >= COMMENTS {
                return Err(Fail(422, "too_many_comments", format!("A card has up to {COMMENTS} comments.")));
            }
            let at = util::now();
            t.execute("INSERT INTO comments(card,at,who,text,account) VALUES(?1,?2,?3,?4,?5)", params![id, at, who.json().to_string(), text, who.account()])?;
            let mut comment = json!({ "id": t.last_insert_rowid(), "at": at, "who": who.json(), "text": text });
            if let Some(account) = who.account() {
                comment[ACCOUNT] = json!(account);
            }
            touch(t, &c)?;
            count_comments(t, &mut c)?;
            event(t, evs, Some(c.source), "commented", json!({ "card": rules_of(t)?.shown(&c), "comment": comment }))?;
            Ok(comment)
        })
    }
    /// `only`: the account of whoever may take out just what they wrote. `None`: an owner, who may take out any.
    pub fn delete_comment(&self, id: &str, comment: i64, only: Option<&str>) -> Res<()> {
        self.change(|t, evs| {
            let mut c = card(t, id)?;
            writable(&c)?;
            let account: Option<Option<String>> = t.query_row("SELECT account FROM comments WHERE card=?1 AND id=?2", params![id, comment], |r| r.get(0)).optional()?;
            let Some(account) = account else { return fail(404, "not_found", "This comment does not exist.") };
            if only.is_some() && account.as_deref() != only {
                return fail(403, "not_yours", "You can only delete what you wrote.");
            }
            t.execute("DELETE FROM comments WHERE id=?1", [comment])?;
            // An event quotes the text. Those are kept for a while, so this one has to go from there as well.
            t.execute("UPDATE events SET body=json_remove(body,'$.comment') WHERE body->>'$.type'='commented' AND body->>'$.card.id'=?1 AND body->>'$.comment.id'=?2", params![id, comment])?;
            count_comments(t, &mut c)?;
            event(t, evs, Some(c.source), "commented", json!({ "card": rules_of(t)?.shown(&c) }))
        })?;
        self.settle()
    }

    // ---- the archive ----
    /// Puts a card that is done in the archive.
    pub fn archive(&self, who: &Actor, id: &str) -> Res<Card> {
        self.change(|t, evs| {
            let c = card(t, id)?;
            writable(&c)?;
            if c.column != Column::Done {
                return fail(409, "not_done", "Only a card that is done goes to the archive.");
            }
            store_away(t, evs, who, &c)?;
            card(t, id)
        })
    }
    /// All that is done, except what mirrors T3 Code and the example.
    pub fn archive_done(&self, who: &Actor) -> Res<usize> {
        self.change(|t, evs| {
            let done = cards(t, "WHERE archived IS NULL AND source IN ('you','agent') AND data->>'$.column'='done' ORDER BY ord", [])?;
            for c in &done {
                store_away(t, evs, who, c)?;
            }
            if done.len() > BULK {
                evs.clear();
                event(t, evs, None, "reset", Value::Null)?;
            }
            Ok(done.len())
        })
    }
    /// Back to the board, still done.
    pub fn unarchive(&self, who: &Actor, id: &str) -> Res<Card> {
        self.change(|t, evs| {
            let c = card(t, id)?;
            if c.archived.is_none() {
                return Ok(c);
            }
            let n: i64 = t.query_row("SELECT count(*) FROM cards WHERE archived IS NULL AND source IN ('you','agent')", [], |r| r.get(0))?;
            if n >= CARDS {
                return fail(422, "board_full", "The board is full. Archive or delete some cards first.");
            }
            t.execute("UPDATE cards SET archived=NULL WHERE id=?1", [id])?;
            note(t, id, Some(who), "unarchived", vec![])?;
            let c = card(t, id)?;
            event(t, evs, Some(c.source), "unarchived", json!({ "card": c }))?;
            Ok(c)
        })
    }
    /// What is in the archive, the last to enter first. `after`: how many to skip. Also says how many there are.
    pub fn archived(&self, search: &str, after: usize) -> Res<Value> {
        let all = cards(&lock(&self.con), "WHERE archived IS NOT NULL ORDER BY julianday(archived) DESC, ord DESC", [])?;
        let search = util::plain(search);
        let words: Vec<&str> = search.split_whitespace().collect();
        let found: Vec<Card> = all.into_iter().filter(|c| words.is_empty() || c.says(&words)).collect();
        let total = found.len();
        Ok(json!({ "total": total, "cards": found.into_iter().skip(after).take(DRAWER).collect::<Vec<_>>() }))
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
            Ok(rules_of(t)?.shown(&card(t, id)?))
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
            reports::tell(t, evs)?;
            t.execute("DELETE FROM events WHERE seq<=?1", [seq(t)? - KEEP_EVENTS])?;
            Ok(())
        })
    }

    // ---- cards that mirror another place ----
    /// Makes the cards of `source` match `cards`, announcing only what changed.
    pub fn mirror(&self, source: Source, cards: Vec<Card>) -> Res<()> {
        let left = self.change(|t, evs| {
            let old = self::cards(t, "WHERE source=?1", [source.key()])?;
            let mut old: HashMap<String, Card> = old.into_iter().map(|c| (c.id.clone(), c)).collect();
            // The first reading after an update finds, all at once, that much of what was called done is only resting.
            let sorted_out = |c: &Card, o: &Card| c.column == o.column && c.resting != o.resting;
            let bulk = cards.iter().filter(|c| old.get(&c.id).is_none_or(|o| sorted_out(c, o))).count() > BULK;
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
            let left = source == Source::T3 && !old.is_empty();
            if left {
                // What was said of a conversation goes with it: older events quote the title.
                let ids = json!(old.keys().collect::<Vec<_>>()).to_string();
                t.execute(&format!("DELETE FROM events WHERE source='t3' AND {QUOTED} IN (SELECT value FROM json_each(?1))"), [ids])?;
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
            Ok(left)
        })?;
        if left {
            self.scrub();
        }
        Ok(())
    }
    // ---- conversations that change spaces, or that stay off the board ----
    // The old space keeps no trace: a `removed` event would name the card, and older events quote it. Those of the other
    // conversations go too, and an open page reads the board again.
    /// Lets go of the cards that are in another space now, or in none, by id.
    pub fn let_go(&self, ids: &HashSet<String>) -> Res<()> {
        let mut any = false;
        self.change(|t, evs| {
            let mut q = t.prepare(&format!("SELECT id FROM cards WHERE source='t3' UNION SELECT {QUOTED} FROM events WHERE source='t3'"))?;
            let here = q.query_map([], |r| r.get::<_, Option<String>>(0))?.collect::<Result<Vec<_>, _>>()?;
            for id in here.iter().flatten().filter(|id| ids.contains(*id)) {
                any = true;
                t.execute("DELETE FROM cards WHERE id=?1", [id])?;
                t.execute("DELETE FROM agents WHERE id=?1", [id])?;
            }
            if any {
                forget_t3_events(t, evs, true)?;
            }
            Ok(())
        })?;
        if any || self.stained.load(Ordering::Relaxed) {
            self.scrub();
        }
        Ok(())
    }
    /// The person changed what stays off the board. Older events may quote a conversation that is not here any more, so all of them go.
    /// `tell`: the open pages read the board again even when another `boardlings` already took the cards out.
    pub fn leave_out(&self, takes: impl Fn(&Card) -> bool, tell: bool) -> Res<()> {
        self.change(|t, evs| {
            let mut gone = tell;
            for c in cards(t, "WHERE source='t3'", [])?.iter().filter(|c| takes(c)) {
                gone = true;
                t.execute("DELETE FROM cards WHERE id=?1", [&c.id])?;
                t.execute("DELETE FROM agents WHERE id=?1", [&c.id])?;
            }
            forget_t3_events(t, evs, gone)
        })?;
        self.scrub();
        Ok(())
    }
    /// Takes out the cards of a T3 Code project, to give them to another space.
    pub fn take_project(&self, project: &str) -> Res<Vec<Card>> {
        let cards = self.change(|t, evs| {
            let cards = cards(t, "WHERE source='t3' AND data->>'$.t3Project'=?1 ORDER BY ord", [project])?;
            for c in &cards {
                t.execute("DELETE FROM cards WHERE id=?1", [&c.id])?;
                t.execute("DELETE FROM agents WHERE id=?1", [&c.id])?;
            }
            // Even with no card left: the events do not say the project of a conversation that is gone.
            forget_t3_events(t, evs, !cards.is_empty())?;
            Ok(cards)
        })?;
        self.scrub();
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
            forget_t3_events(t, evs, false)
        })?;
        self.settle()
    }
    /// The write-ahead log would keep the old pages around.
    fn settle(&self) -> Res<()> {
        Ok(lock(&self.con).query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?)
    }
    /// Writes the file again without what left. `secure_delete` clears the place of a row, but not a copy of it that SQLite leaves behind when
    /// it moves rows inside a page. If something is in the way, the next reading of T3 Code tries again.
    fn scrub(&self) {
        let c = lock(&self.con);
        // In memory: nothing of the board goes through a file of the system on the way.
        let done = c.execute_batch("PRAGMA temp_store=MEMORY; VACUUM;").and_then(|()| c.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get::<_, i64>(0)));
        let before = self.stained.swap(!matches!(done, Ok(0)), Ordering::Relaxed);
        if let Some(e) = done.err().filter(|_| !before) {
            crate::err!("could not write the file of a space again: {e}");
        }
    }
    /// The cards that came from T3 Code, as they were left.
    pub fn mirrored(&self) -> Res<Vec<Card>> {
        all(&lock(&self.con), "SELECT data FROM cards WHERE source='t3' ORDER BY ord", [])
    }
    /// The place being mirrored went quiet: its agents stop moving, the cards stay.
    pub fn mirror_away(&self, source: Source) -> Res<()> {
        let mut cards = cards(&lock(&self.con), "WHERE source=?1 ORDER BY ord", [source.key()])?;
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
        if source == Source::T3 {
            self.scrub();
        }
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
/// The card or the agent that an event of T3 Code is about.
const QUOTED: &str = "coalesce(body->>'$.card.id', body->>'$.agent.id', body->>'$.id')";
/// An agent as it is while it works. Only a key makes one.
fn worker(who: &Actor, step: &Value) -> Res<Worker> {
    let Actor::Agent(name) = who else { return fail(403, "agents_only", "Only an agent with a key can say it is working.") };
    Ok(Worker { id: format!("{KEY_AGENT}{name}"), name: name.clone(), kind: "agent".into(), model: None, state: State::Working, step: text(step, "The step", STEP)? })
}
fn queue(t: &Connection) -> Res<Vec<Card>> {
    let rules = rules_of(t)?;
    let mut v: Vec<Card> = cards(t, "WHERE archived IS NULL AND source IN ('you','agent') ORDER BY ord", [])?.iter().map(|c| rules.shown(c)).filter(rules::ready).collect();
    v.sort_by_key(|c| (c.more.due.is_none(), c.more.due.clone()));
    Ok(v)
}
/// Puts an agent to work on a card, at a step.
fn start(t: &Transaction, evs: &mut Events, who: &Actor, me: Worker, old: Card) -> Res<Card> {
    writable(&old)?;
    if old.column == Column::Done {
        return fail(409, "done", "This card is done. Move it back before working on it.");
    }
    if old.agent.as_ref().is_some_and(|a| a.id != me.id) {
        return fail(409, "taken", "Another agent is on this card.");
    }
    rules_of(t)?.open_to_agents(&old)?;
    // An agent is in one place at a time.
    if let Some(other) = agent(t, &me.id)?.and_then(|a| a.card).filter(|c| *c != old.id) {
        stop(t, evs, Some(who), &other, State::Idle, None)?;
    }
    let mut c = old.clone();
    c.agent = Some(me.clone());
    c.column = Column::Working;
    c.reason = None;
    c.more.waiting_for = None;
    c.updated_at = util::now();
    touch(t, &c)?;
    save(t, evs, Some(who), &old, &mut c)?;
    put_agent(t, evs, Source::Agent, &Agent { worker: me, card: Some(c.id.clone()), seen_at: util::now(), said: None })?;
    Ok(rules_of(t)?.shown(&c))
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
/// `gone`: a card left too. An open page has to hear of it even when the one that left before took all the events along.
fn forget_t3_events(t: &Transaction, evs: &mut Events, gone: bool) -> Res<()> {
    if t.execute("DELETE FROM events WHERE source='t3'", [])? > 0 || gone {
        event(t, evs, None, "reset", Value::Null)?;
    }
    Ok(())
}
/// Brings the number on the card up to date, and nothing else of it.
fn count_comments(t: &Transaction, c: &mut Card) -> Res<()> {
    c.more.comments = t.query_row("SELECT count(*) FROM comments WHERE card=?1", [&c.id], |r| r.get(0))?;
    put(t, c)
}
fn store_away(t: &Transaction, evs: &mut Events, who: &Actor, c: &Card) -> Res<()> {
    if t.query_row("SELECT count(*) FROM cards WHERE archived IS NOT NULL", [], |r| r.get::<_, i64>(0))? >= ARCHIVE {
        return fail(422, "archive_full", "The archive is full. Delete some of its cards first.");
    }
    if c.source == Source::Demo {
        return fail(409, "example_card", "The example has no archive.");
    }
    let c = Card { archived: Some(util::now()), archived_by: who.who(), ..c.clone() };
    t.execute("UPDATE cards SET archived=?2 WHERE id=?1", params![c.id, c.archived])?;
    put(t, &c)?;
    note(t, &c.id, Some(who), "archived", vec![])?;
    event(t, evs, Some(c.source), "archived", json!({ "id": c.id }))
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
/// Next to a comment and a line of the history: the account of the person. It never leaves the server, see `App::sign`.
pub const ACCOUNT: &str = "account";
/// The lines of a card in one of its two tables, from the first to the last.
fn lines(t: &Connection, sql: &str, card: &str, names: [&str; 3]) -> Res<Vec<Value>> {
    let mut v = vec![];
    for r in t.prepare(sql)?.query_map([card], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, Option<String>>(4)?, r.get::<_, Option<String>>(5)?)))? {
        let (id, at, who, a, b, account) = r?;
        let mut l = json!({ "id": id, "at": at, names[0]: serde_json::from_str::<Value>(&who)?, names[1]: a });
        if let Some(b) = b {
            l[names[2]] = serde_json::from_str(&b)?;
        }
        if let Some(account) = account {
            l[ACCOUNT] = json!(account);
        }
        v.push(l);
    }
    Ok(v)
}
