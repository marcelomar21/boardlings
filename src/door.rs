//! The doors: a program that watches for errors leaves them here, and can do nothing else. See `docs/doors.md`.
//! Each door has a password of its own, opens one space, and answers the same whether the error was known or not.
use crate::access::Access;
use crate::http::App;
use crate::scrub;
use crate::spaces::no_space;
use crate::store::{fail, squeeze, text, Fail, Res, NOTE, TITLE};
use crate::util::{self, lock};
use axum::body::Body;
use axum::http::{header, HeaderMap, Request, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::time::Duration;
use tokio::time::Instant;

/// The only address a door opens.
pub const PATH: &str = "/door/errors";
/// Reports at once, for all doors. They have places of their own, so they do not hold up the board.
pub const PLACES: usize = 8;
const BODY: usize = 32 * 1024;
const PATIENCE: Duration = Duration::from_secs(4);
/// No answer leaves sooner than this, so the time it took does not tell what was on the board.
const EVEN: Duration = Duration::from_millis(100);
pub const PER_HOUR: i64 = 60;
const MOST_PER_HOUR: i64 = 1000;
const DOORS: i64 = 50;
const TIMES: i64 = 1_000_000;
const PRINT: usize = 200;
const PROJECT: usize = 80;
const ANSWER: usize = 2000;
const ANSWERS: usize = 6;
const FIELDS: [&str; 9] = ["fingerprint", "title", "detail", "project", "link", "times", "first", "last", "brief"];

/// What to do when an error comes back after its card is done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WhenDone {
    Reopen,
    New,
}
impl WhenDone {
    pub fn key(self) -> &'static str {
        match self {
            Self::Reopen => "reopen",
            Self::New => "new",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        [Self::Reopen, Self::New].into_iter().find(|w| w.key() == s)
    }
}
/// Why a report did not become a card.
#[derive(Clone, Copy, Debug)]
pub enum Why {
    Limit,
    Full,
}
impl Why {
    pub fn key(self) -> &'static str {
        match self {
            Self::Limit => "limit",
            Self::Full => "full",
        }
    }
}
/// What is known about a door. Its password is not.
#[derive(Clone, Debug)]
pub struct Door {
    pub name: String,
    pub space: String,
    pub created: String,
    pub per_hour: i64,
    pub when_done: WhenDone,
}
impl Door {
    pub fn json(&self) -> Value {
        json!({ "name": self.name, "created": self.created, "perHour": self.per_hour, "whenDone": self.when_done.key() })
    }
    fn read(r: &rusqlite::Row) -> rusqlite::Result<Self> {
        let when: String = r.get(4)?;
        Ok(Self { name: r.get(0)?, space: r.get(1)?, created: r.get(2)?, per_hour: r.get(3)?, when_done: WhenDone::parse(&when).unwrap_or(WhenDone::Reopen) })
    }
}
/// How a door works, as asked for. What was not said stays as it was.
#[derive(Clone, Copy, Debug, Default)]
pub struct Terms {
    pub per_hour: Option<i64>,
    pub when_done: Option<WhenDone>,
}
impl Terms {
    fn fair(self) -> Res<Self> {
        if self.per_hour.is_some_and(|n| !(1..=MOST_PER_HOUR).contains(&n)) {
            return fail(422, "bad_limit", "A door takes from 1 to 1000 reports an hour.");
        }
        Ok(self)
    }
    fn parse(body: &Value) -> Res<Self> {
        let per_hour = match &body["perHour"] {
            Value::Null => None,
            n => Some(n.as_i64().unwrap_or(0)),
        };
        let when_done = match &body["whenDone"] {
            Value::Null => None,
            w => Some(w.as_str().and_then(WhenDone::parse).ok_or(Fail(422, "bad_field", "whenDone is reopen or new.".into()))?),
        };
        Self { per_hour, when_done }.fair()
    }
}

// ---- the doors of the person ----
pub const TABLE: &str = "CREATE TABLE IF NOT EXISTS doors(name TEXT PRIMARY KEY, hash TEXT NOT NULL UNIQUE, space TEXT NOT NULL, created TEXT NOT NULL, per_hour INTEGER NOT NULL, when_done TEXT NOT NULL);";
/// A door of a space that was deleted is gone, also when an earlier version, which knows no doors, deleted it.
const OPEN: &str = "SELECT name,space,created,per_hour,when_done FROM doors WHERE space IN (SELECT id FROM spaces WHERE gone=0)";
impl Access {
    /// Makes a door and returns its password, which is not kept.
    pub fn new_door(&self, name: &str, space: &str, terms: Terms) -> Res<String> {
        let ok = name.len() <= 40 && name.starts_with(|c: char| c.is_ascii_alphanumeric()) && name.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
        if !ok {
            return fail(422, "bad_name", "The name of a door has up to 40 letters, numbers, dots, dashes or underscores, and starts with a letter or a number.");
        }
        let terms = terms.fair()?;
        let mut c = lock(&self.con);
        let t = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if t.query_row("SELECT 1 FROM spaces WHERE id=?1 AND gone=0", [space], |_| Ok(())).optional()?.is_none() {
            return Err(no_space());
        }
        t.execute("DELETE FROM doors WHERE space NOT IN (SELECT id FROM spaces WHERE gone=0)", [])?;
        if t.query_row("SELECT 1 FROM doors WHERE name=?1", [name], |_| Ok(())).optional()?.is_some() {
            return fail(409, "name_taken", "There is already a door with this name. Revoke it first.");
        }
        if t.query_row("SELECT count(*) FROM doors", [], |r| r.get::<_, i64>(0))? >= DOORS {
            return fail(422, "too_many_doors", "A board has up to 50 doors. Revoke one first.");
        }
        let password = format!("bd_{}", util::random(32));
        let (per_hour, when_done) = (terms.per_hour.unwrap_or(PER_HOUR), terms.when_done.unwrap_or(WhenDone::Reopen));
        t.execute("INSERT INTO doors VALUES(?1,?2,?3,?4,?5,?6)", params![name, util::sha(&password), space, util::now(), per_hour, when_done.key()])?;
        t.commit()?;
        Ok(password)
    }
    pub fn doors(&self) -> Res<Vec<Door>> {
        let c = lock(&self.con);
        let mut q = c.prepare(&format!("{OPEN} ORDER BY created,name"))?;
        let r = q.query_map([], Door::read)?.collect::<Result<_, _>>()?;
        Ok(r)
    }
    /// The door of a space, by its name. `None` looks in every space.
    pub fn door(&self, name: &str, space: Option<&str>) -> Res<Door> {
        self.doors()?.into_iter().find(|d| d.name == name && space.is_none_or(|s| s == d.space)).ok_or(Fail(404, "no_door", "There is no door with this name.".into()))
    }
    pub fn change_door(&self, name: &str, terms: Terms) -> Res<()> {
        let terms = terms.fair()?;
        lock(&self.con).execute("UPDATE doors SET per_hour=coalesce(?2,per_hour), when_done=coalesce(?3,when_done) WHERE name=?1", params![name, terms.per_hour, terms.when_done.map(WhenDone::key)])?;
        Ok(())
    }
    pub fn revoke_door(&self, name: &str) -> Res<()> {
        lock(&self.con).execute("DELETE FROM doors WHERE name=?1", [name])?;
        Ok(())
    }
    fn knocks(&self, password: &str) -> Res<Option<Door>> {
        Ok(lock(&self.con).query_row(&format!("{OPEN} AND hash=?1"), [util::sha(password)], Door::read).optional()?)
    }
}
/// `/api/doors`, for the page. The guard lets only the person get here.
pub fn list(access: &Access, space: &str) -> Res<Value> {
    Ok(json!({ "doors": access.doors()?.iter().filter(|d| d.space == space).map(Door::json).collect::<Vec<_>>() }))
}
fn only(body: &Value, fields: &[&str]) -> Res<()> {
    match body.as_object() {
        None => fail(400, "bad_json", "Send a JSON object."),
        Some(o) if o.keys().any(|k| !fields.contains(&k.as_str())) => Err(Fail(422, "unknown_field", format!("The fields are: {}.", fields.join(", ")))),
        Some(_) => Ok(()),
    }
}
/// The only answer with the password in it.
pub fn create(access: &Access, space: &str, body: &Value) -> Res<Value> {
    only(body, &["name", "perHour", "whenDone"])?;
    let name = body["name"].as_str().unwrap_or("").trim();
    let password = access.new_door(name, space, Terms::parse(body)?)?;
    Ok(json!({ "door": access.door(name, Some(space))?.json(), "password": password }))
}
pub fn change(access: &Access, space: &str, name: &str, body: &Value) -> Res<Value> {
    only(body, &["perHour", "whenDone"])?;
    access.door(name, Some(space))?;
    access.change_door(name, Terms::parse(body)?)?;
    Ok(access.door(name, Some(space))?.json())
}
pub fn revoke(access: &Access, space: &str, name: &str) -> Res<()> {
    access.door(name, Some(space))?;
    access.revoke_door(name)
}

// ---- a report ----
/// An error, clean and within the limits.
pub struct Report {
    pub fingerprint: String,
    pub title: String,
    pub detail: String,
    pub project: Option<String>,
    pub link: Option<String>,
    pub times: i64,
    pub first: Option<i64>,
    pub last: Option<i64>,
    pub brief: BTreeMap<String, String>,
    /// How many private pieces were taken out of it.
    pub removed: i64,
}
impl Report {
    /// The first and the last time it happened.
    pub fn when(&self, now: i64) -> (i64, i64) {
        let last = self.last.unwrap_or(now.max(self.first.unwrap_or(now)));
        (self.first.unwrap_or(last), last)
    }
    /// Refuses by the name of the field, and never repeats what was in it.
    pub fn parse(body: &Value, now: i64) -> Res<Self> {
        only(body, &FIELDS)?;
        let unclean = |name: &str| Fail(422, "private", format!("{name} has something private that could not be taken out. Nothing was kept."));
        let mut removed = 0;
        let mut clean = |s: String, name: &str, most: usize| -> Res<String> {
            let c = scrub::clean_to(&s, most).ok_or_else(|| unclean(name))?;
            removed += c.removed;
            Ok(c.text)
        };
        let title = clean(squeeze(&body["title"], "title", TITLE)?, "title", TITLE)?;
        if title.is_empty() {
            return fail(422, "no_title", "Send a title.");
        }
        let detail = clean(text(&body["detail"], "detail", NOTE)?, "detail", NOTE)?;
        let project = Some(clean(squeeze(&body["project"], "project", PROJECT)?, "project", PROJECT)?).filter(|s| !s.is_empty());
        let mut brief = BTreeMap::new();
        if !body["brief"].is_null() {
            let bad = || Fail(422, "bad_field", format!("brief is an object with up to {ANSWERS} answers, each by the id of its question."));
            let sent = body["brief"].as_object().filter(|o| o.len() <= ANSWERS).ok_or_else(bad)?;
            for (id, v) in sent {
                // Kept even when the space does not ask it: saying so would tell what the space asks.
                if id.is_empty() || id.len() > 40 || !id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') {
                    return Err(bad());
                }
                let answer = clean(text(v, "An answer in brief", ANSWER)?, "brief", ANSWER)?;
                if !answer.is_empty() {
                    brief.insert(clean(id.clone(), "brief", 40)?, answer);
                }
            }
        }
        // A mark in one of these would break it, so they have to come clean.
        let whole = |name: &str, most: usize| -> Res<String> {
            let s = squeeze(&body[name], name, most)?;
            scrub::clean(&s).filter(|c| c.removed == 0).map(|c| c.text).ok_or_else(|| unclean(name))
        };
        let fingerprint = whole("fingerprint", PRINT)?;
        if fingerprint.is_empty() {
            return fail(422, "no_fingerprint", "Send a fingerprint: the same text each time the same error happens.");
        }
        let link = match whole("link", 2000)? {
            l if l.is_empty() => None,
            l => Some(util::web_link(&l).ok_or(Fail(422, "bad_link", "A link starts with http:// or https://.".into()))?),
        };
        let times = match &body["times"] {
            Value::Null => 1,
            n => n.as_i64().filter(|n| (1..=TIMES).contains(n)).ok_or(Fail(422, "bad_times", format!("times is a number from 1 to {TIMES}.")))?,
        };
        let moment = |k: &str| match &body[k] {
            Value::Null => Ok(None),
            v => v.as_str().filter(|s| s.len() <= 40).and_then(util::seconds_of).filter(|s| (0..=now + 300).contains(s)).map(Some).ok_or(Fail(422, "bad_time", format!("{k} is a moment that has passed, such as 2027-01-31T10:00:00Z."))),
        };
        let (first, last) = (moment("first")?, moment("last")?);
        if first.zip(last).is_some_and(|(f, l)| f > l) {
            return fail(422, "bad_time", "first comes before last.");
        }
        Ok(Self { fingerprint, title, detail, project, link, times, first, last, brief, removed })
    }
}

fn no_password() -> Fail {
    Fail(401, "bad_password", "This door needs its password, in the header Authorization: Bearer <password>.".into())
}
/// Somebody is at the door. The password is looked at before the rest is even read.
pub async fn knock(a: &App, req: Request<Body>) -> Response {
    let came = Instant::now();
    let door = match who(a, req.headers()) {
        Ok(d) => d,
        Err(e) => return e.into_response(),
    };
    let answer = receive(a, &door, req).await;
    tokio::time::sleep_until(came + EVEN).await;
    match answer {
        Ok(true) => (StatusCode::ACCEPTED, Json(json!({ "ok": true }))).into_response(),
        Ok(false) => {
            let wait = 3600 - util::now_s() % 3600;
            let mut r = Fail(429, "over_limit", "This door had its reports for this hour. The board counts what was left out.".into()).into_response();
            r.headers_mut().insert(header::RETRY_AFTER, wait.into());
            r
        }
        Err(e) => e.into_response(),
    }
}
fn who(a: &App, h: &HeaderMap) -> Res<Door> {
    let sent = h.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer "));
    sent.map(|p| a.access.knocks(p.trim())).transpose()?.flatten().ok_or_else(no_password)
}
async fn receive(a: &App, door: &Door, req: Request<Body>) -> Res<bool> {
    let busy = |_| Fail(503, "busy", "Too many reports at once. Try again.".into());
    let _place = tokio::time::timeout(PATIENCE, a.doors.acquire()).await.map_err(busy)?;
    let json = req.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).is_some_and(|v| v.split(';').next().unwrap_or("").trim() == "application/json");
    if !json {
        return fail(400, "not_json", "Send JSON, with Content-Type: application/json.");
    }
    let body = tokio::time::timeout(PATIENCE, axum::body::to_bytes(req.into_body(), BODY)).await.map_err(busy)?;
    let body = body.map_err(|_| Fail(413, "too_large", format!("The report is larger than {} kB.", BODY / 1024)))?;
    let body: Value = serde_json::from_slice(&body).map_err(|_| Fail(400, "bad_json", "The report is not valid JSON.".into()))?;
    let now = util::now_s();
    let report = Report::parse(&body, now)?;
    a.spaces.get(&door.space).map_err(|e| if e.0 == 404 { no_password() } else { e })?.store.report(door, &report, now)
}
