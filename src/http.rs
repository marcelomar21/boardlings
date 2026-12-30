//! The doors: page, API, live events, T3 Code sign-in and MCP. Every request passes `guard` first.
use crate::access::{Access, Row, MAIN, SESSION_DAYS};
use crate::door;
use crate::leave_out::Change;
use crate::mcp;
use crate::people::{guest_may, owner_only, sign_in_first, Names, Person};
use crate::said::Notice;
use crate::signin::{self, SignIn};
use crate::spaces::{no_space, Space, Spaces};
use crate::store::{fail, Actor, Card, Fail, News, Res, Source, ACCOUNT, BY};
use crate::t3::T3;
use crate::util::lock;
use axum::body::Body;
use axum::extract::{Extension, Path, Query, State};
use axum::http::{header, HeaderMap, HeaderValue, Method, Request, StatusCode, Uri};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, patch, post};
use axum::{Json, Router};
use include_dir::{include_dir, Dir};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::convert::Infallible;
use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::{broadcast::error::RecvError, mpsc, Semaphore, SemaphorePermit};

static WEB: Dir = include_dir!("$CARGO_MANIFEST_DIR/web");
const COOKIE: &str = "boardlings_session";
/// Behind HTTPS. With `__Host-` a browser only takes it from this very name: a neighbor under the same domain cannot plant a session here.
const HOST_COOKIE: &str = "__Host-boardlings_session";
const LINES: usize = 12;
/// Requests running at the same time, and how many of one caller may be on their way. Together the callers may be more than the board runs:
/// what they send is read before, so a slow one waits in places of its own.
const REQUESTS: usize = 16;
const OF_ONE: usize = 8;
const BODY: usize = 64 * 1024;
const BODY_WAIT: Duration = Duration::from_secs(10);
/// The entry is open to anyone, so it has places of its own, and little patience: slow visitors only hold up other visitors.
const ENTRIES: usize = 32;
const ENTRY: usize = 1024;
const ENTRY_WAIT: Duration = Duration::from_secs(4);
const WRONG_KEYS_A_MINUTE: usize = 10;
/// Open without the access key, compared byte by byte: a path that only looks like one of these stays closed.
const OPEN: [&str; 9] = ["/enter", "/enter.js", "/enter.css", "/back.js", "/base.css", "/strings.js", "/theme.js", "/favicon.svg", "/health"];
const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; font-src 'self'; connect-src 'self'; manifest-src 'self'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'";
/// Used until `web/enter.html` exists. A plain form, so it works without a script.
const ENTER: &str = "<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><title>Boardlings</title><link rel=\"stylesheet\" href=\"/base.css\"><link rel=\"stylesheet\" href=\"/enter.css\"><main><h1>Boardlings</h1><form method=\"post\" action=\"/enter\"><label>Access key <input name=\"key\" type=\"password\" autocomplete=\"current-password\" required autofocus></label> <button>Enter</button></form></main></html>";

/// Which `Host` values are us.
#[derive(Clone)]
pub struct Hosts {
    pub port: u16,
    /// The name or address given with `--host`.
    pub extra: Option<String>,
    /// What `public_host` made of `--public-url`. It takes the place of `extra`.
    pub public: Option<String>,
}
/// The address of the proxy with HTTPS in front of the board, as a browser writes it in `Host`: `https://`, a name and maybe a port, nothing more.
pub fn public_host(url: &str) -> Option<String> {
    let url = url.trim();
    let rest = url.get(..8).filter(|p| p.eq_ignore_ascii_case("https://")).map(|_| &url[8..])?;
    let host = rest.strip_suffix('/').unwrap_or(rest).to_ascii_lowercase();
    let (name, port) = match host.rsplit_once(':') {
        Some((n, p)) if !p.contains(']') => (n, Some(p)),
        _ => (host.as_str(), None),
    };
    let named = !name.is_empty() && !name.starts_with('.') && !name.ends_with('.') && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"-.".contains(&b));
    let v6 = name.strip_prefix('[').and_then(|n| n.strip_suffix(']')).is_some_and(|n| n.parse::<std::net::Ipv6Addr>().is_ok());
    if !named && !v6 {
        return None;
    }
    match port {
        // A browser leaves out the usual port.
        None | Some("443") => Some(name.into()),
        Some(p) => p.bytes().all(|b| b.is_ascii_digit()).then(|| p.parse::<u16>().ok())?.filter(|p| *p > 0).map(|p| format!("{name}:{p}")),
    }
}
impl Hosts {
    /// The origin of a page served under this `Host`. `None`: the name is not ours.
    pub fn origin(&self, host: &str) -> Option<String> {
        if self.public.as_ref().is_some_and(|p| p.eq_ignore_ascii_case(host)) {
            return Some(format!("https://{host}"));
        }
        self.ours(host).then(|| format!("http://{host}"))
    }
    /// Is this one of the names the board answers to by itself, without a proxy?
    pub fn ours(&self, host: &str) -> bool {
        let Some(name) = host.strip_suffix(&format!(":{}", self.port)).or_else(|| (self.port == 80).then_some(host)) else { return false };
        let name = name.to_ascii_lowercase();
        if ["127.0.0.1", "localhost", "[::1]"].contains(&name.as_str()) {
            return true;
        }
        let Some(extra) = self.extra.as_ref().filter(|_| self.public.is_none()) else { return false };
        let bare = name.trim_start_matches('[').trim_end_matches(']');
        match extra.parse::<IpAddr>() {
            // Listening everywhere: any address will do, never a name. A hostile page can only rebind names.
            Ok(ip) if ip.is_unspecified() => bare.parse::<IpAddr>().is_ok(),
            Ok(ip) => bare.parse() == Ok(ip),
            Err(_) => name == extra.to_ascii_lowercase(),
        }
    }
}
pub struct App {
    pub spaces: Arc<Spaces>,
    pub access: Arc<Access>,
    pub t3: Arc<T3>,
    pub hosts: Hosts,
    /// `--host`, `--public-url` or `--require-key` was used: everything but `OPEN` needs the access key, or an account.
    pub locked: bool,
    /// The door for the people on the list. `None`: there is no such door, and nobody hears of it.
    pub signin: Option<SignIn>,
    /// The access key opens the board. It does unless there is a sign-in and nobody asked to keep the key too.
    key_door: bool,
    /// The live lines of each person. Whoever has no account, such as an agent, shares one count.
    lines: Mutex<HashMap<Option<String>, usize>>,
    slots: Semaphore,
    /// The places of each caller who is here now.
    places: Mutex<HashMap<Caller, Arc<Semaphore>>>,
    entries: Semaphore,
    pub(crate) doors: Semaphore,
    pub(crate) arriving: door::Arriving,
    wrong: Mutex<Vec<Instant>>,
}
/// Does what may take a while on a thread of its own. The ones that answer requests are few, and the others would all wait.
pub(crate) async fn aside<T: Send + 'static>(f: impl FnOnce() -> Res<T> + Send + 'static) -> Res<T> {
    tokio::task::spawn_blocking(f).await.unwrap_or_else(|_| fail(503, "busy", "Something went wrong. Try again."))
}
impl App {
    pub fn new(spaces: Arc<Spaces>, access: Arc<Access>, t3: Arc<T3>, hosts: Hosts, locked: bool) -> Self {
        Self {
            spaces,
            access,
            t3,
            hosts,
            locked,
            signin: None,
            key_door: true,
            lines: Default::default(),
            slots: Semaphore::new(REQUESTS),
            places: Default::default(),
            entries: Semaphore::new(ENTRIES),
            doors: Semaphore::new(door::PLACES),
            arriving: Default::default(),
            wrong: Default::default(),
        }
    }
    /// People enter with an account. `spare_key`: and the access key still opens the board, as an owner.
    /// Whoever was in with the key has to show it again: before the accounts that session was as good as any other, and now it is an owner's.
    pub fn with_sign_in(self, signin: SignIn, spare_key: bool) -> Res<Self> {
        self.access.end_every_session(None)?;
        Ok(Self { signin: Some(signin), key_door: spare_key, locked: true, ..self })
    }
    pub async fn board(&self, s: &Space, sees: &Sees) -> Res<Value> {
        let mut b = s.store.view(sees.t3)?;
        b["demo"] = json!(s.demo.on());
        b["locked"] = json!(self.locked);
        b["t3"] = if sees.t3 { json!(self.t3.status(Some(&s.id))) } else { Value::Null };
        b["rules"] = self.rules(s, sees, b["rules"].take());
        sees.trim(&mut b);
        let mut b = self.signed(sees, b).await;
        self.tell_who(&mut b, sees);
        Ok(b)
    }
    /// One card, as the answer to whoever changed it.
    pub async fn card(&self, sees: &Sees, c: &Card) -> Value {
        self.signed(sees, json!({ "card": c })).await["card"].take()
    }
    /// The same, for the routes. Without accounts it is the card itself, with its fields in the order they have always had.
    async fn shown(&self, sees: &Sees, mut c: Card) -> Json<Shown> {
        if self.signin.is_some() {
            return Json(Shown::Signed(self.card(sees, &c).await));
        }
        (c.made_by, c.changed_by, c.proved_by, c.archived_by) = (None, None, None, None);
        Json(Shown::Plain(Box::new(c)))
    }
    /// Everybody by id, as the others know them. Comparing the names of many people takes a while.
    pub(crate) async fn names(&self) -> Res<Names> {
        let access = self.access.clone();
        aside(move || access.known()).await
    }
    pub async fn signed(&self, sees: &Sees, mut v: Value) -> Value {
        // Nobody waits for the names to say that they did it themselves.
        let names = if self.signin.is_some() && names_others(&v, sees) { self.names().await.unwrap_or_default() } else { Names::default() };
        self.sign(&mut v, sees, &names);
        v
    }
    /// Says who did each thing in `v`: who made, changed, proved and put away a card, who wrote a comment and who is in a line of the history.
    /// `you` to that person, and to the others a name and what they are here. The name is one that the person chose, and the board puts more
    /// after it when it could be of somebody else: see `Known`. Somebody is only ever named to whoever sees something they did, and only so.
    /// Without accounts nobody is told apart, so all of it is as it was before them.
    fn sign(&self, v: &mut Value, sees: &Sees, names: &Names) {
        let me = sees.person.as_ref().map(|p| p.id.as_str());
        let person = |id: &str| -> Option<Value> {
            if me == Some(id) {
                return Some(json!({ "kind": "you" }));
            }
            // A name that cannot be read now is as good as not known. An id never takes its place.
            let k = names.get(id)?;
            let mut who = json!({ "kind": "person", "role": k.role });
            if let Some(name) = &k.name {
                who["name"] = json!(name);
            }
            Some(who)
        };
        for (key, all) in v.as_object_mut().into_iter().flatten() {
            let all: Vec<&mut Value> = match all {
                Value::Array(l) => l.iter_mut().collect(),
                one => vec![one],
            };
            let of_card = matches!(key.as_str(), "card" | "cards");
            if !of_card && !matches!(key.as_str(), "comment" | "comments" | "history") {
                continue;
            }
            for x in all.into_iter().filter_map(Value::as_object_mut) {
                for field in BY.iter().filter(|_| of_card) {
                    let Some(who) = x.remove(*field).filter(|_| self.signin.is_some()) else { continue };
                    let who = if who["kind"] == "person" { person(who["id"].as_str().unwrap_or_default()) } else { Some(who) };
                    if let Some(who) = who {
                        x.insert((*field).into(), who);
                    }
                }
                if !of_card {
                    let account = x.remove(ACCOUNT);
                    if self.signin.is_some() && x.get("who").is_some_and(|w| w["kind"] == "you") {
                        // From before accounts, or with the access key: it was a person, and that is all that is known.
                        let who = account.as_ref().and_then(Value::as_str).and_then(person);
                        x.insert("who".into(), who.unwrap_or(json!({ "kind": "person" })));
                    }
                }
            }
        }
    }
    /// Who has a name on the page of this caller, now: those who did something in what it opens. For an owner, everybody. `None`: there are no
    /// accounts, or it is an agent, which has no page.
    async fn on_page(&self, sees: &Sees) -> Res<Option<OnPage>> {
        if self.signin.is_none() || sees.space.is_some() {
            return Ok(None);
        }
        let (access, spaces, sees) = (self.access.clone(), self.spaces.clone(), sees.clone());
        aside(move || {
            let all = access.known()?;
            let theirs = match sees.person.as_ref().filter(|p| !p.owner) {
                None => all.clone(),
                Some(p) => {
                    let mut there = HashSet::new();
                    for id in &p.spaces {
                        // One that does not open shows nobody.
                        there.extend(spaces.get(id).and_then(|s| s.store.accounts(sees.t3)).unwrap_or_default());
                    }
                    // Of themselves they only read `you`.
                    Arc::new(all.iter().filter(|(id, _)| **id != p.id && there.contains(*id)).map(|(id, k)| (id.clone(), k.clone())).collect())
                }
            };
            Ok(Some(OnPage { all, theirs }))
        })
        .await
    }
    /// Has somebody on this page another name or role than `before`? What changed about the others is not news to a guest, not even that it did.
    async fn renamed(&self, sees: &Sees, before: &mut OnPage) -> bool {
        // When it cannot be read, the next change finds this one too.
        let Ok(Some(now)) = self.on_page(sees).await else { return false };
        let other = now.theirs.iter().any(|(id, k)| before.all.get(id).is_some_and(|b| b != k));
        *before = now;
        other
    }
    /// The rules of a space. A guest also hears whether they are the person that the space belongs to.
    fn rules(&self, s: &Space, sees: &Sees, mut rules: Value) -> Value {
        if sees.guest() {
            rules["yours"] = json!(self.settles(s, sees).unwrap_or(false));
        }
        rules
    }
    /// May this person settle what only the person settles? An owner always, and a guest when the space has their name.
    fn settles(&self, s: &Space, sees: &Sees) -> Res<bool> {
        let Some(guest) = sees.person.as_ref().filter(|p| !p.owner) else { return Ok(true) };
        let Some(name) = s.store.rules()?.owner else { return Ok(false) };
        Ok(self.access.called(&name)?.as_ref() == Some(&guest.email))
    }
    /// The spaces where each guest settles what only the person settles, by their address. An owner of the board should know it when they
    /// invite somebody: the name of the space may have been written long before.
    pub(crate) fn settlers(&self) -> Res<HashMap<String, Vec<String>>> {
        let mut all: HashMap<String, Vec<String>> = HashMap::new();
        for s in self.spaces.all()?.0 {
            // One that broke does not hide the list. Nobody settles anything there either.
            let Some(name) = s.store.rules().ok().and_then(|r| r.owner) else { continue };
            if let Some(email) = self.access.called(&name)? {
                all.entry(email).or_default().push(s.id.clone());
            }
        }
        Ok(all)
    }
    /// Who is looking, when there is more than one possible answer. An agent does not need it.
    fn tell_who(&self, b: &mut Value, sees: &Sees) {
        if self.signin.is_some() && sees.space.is_none() {
            b["signIn"] = json!(true);
            b["me"] = sees.person.as_ref().map_or(Value::Null, Person::me);
        }
    }
    /// Every space in one answer, each card and agent with the space it is in. Only for people, and to a guest only the spaces they open.
    async fn boards(&self, scope: &Scope, sees: &Sees) -> Res<Value> {
        let (mut seq, mut rules, mut left, mut cards, mut agents, mut demos, mut bad) = (serde_json::Map::new(), serde_json::Map::new(), serde_json::Map::new(), vec![], vec![], vec![], scope.bad.clone());
        for s in &scope.spaces {
            // One that broke does not hide the others, and the page says which one is missing.
            let Ok(mut b) = s.store.view(sees.t3) else {
                bad.push(s.id.clone());
                continue;
            };
            seq.insert(s.id.clone(), b["seq"].take());
            rules.insert(s.id.clone(), self.rules(s, sees, b["rules"].take()));
            left.insert(s.id.clone(), b["leftOut"].take());
            for (from, to) in [("cards", &mut cards), ("agents", &mut agents)] {
                for mut x in b[from].as_array_mut().map(std::mem::take).unwrap_or_default() {
                    x["space"] = json!(s.id);
                    to.push(x);
                }
            }
            if s.demo.on() {
                demos.push(s.id.clone());
            }
        }
        let rows = sees.only(self.spaces.list()?);
        let mark = page_mark(mark(&rows), self.on_page(sees).await?.as_ref());
        let list: Vec<Value> = rows.into_iter().map(|r| json!({ "demo": demos.contains(&r.id), "broken": bad.contains(&r.id), "id": r.id, "name": r.name })).collect();
        let mut t3 = if sees.t3 { json!(self.t3.status(None)) } else { Value::Null };
        if sees.guest() && sees.t3 {
            // The total would tell of conversations in spaces that this person does not open.
            t3["threads"] = json!(scope.spaces.iter().map(|s| self.t3.status(Some(&s.id)).threads).sum::<usize>());
        }
        let mut b = json!({ "seq": seq, "now": crate::util::now(), "locked": self.locked, "spaces": list, "list": mark, "rules": rules, "leftOut": left, "cards": cards, "agents": agents, "t3": t3 });
        sees.trim(&mut b);
        let mut b = self.signed(sees, b).await;
        self.tell_who(&mut b, sees);
        Ok(b)
    }
    /// Settles, before any route runs, which spaces a request may touch. The word `all` is for the person, to read.
    /// A key learns nothing here: every space but its own gets the answer of one that does not exist. A guest neither: `all` is all of theirs.
    fn scope(&self, sees: &Sees, asked: Option<&str>) -> Res<Scope> {
        // Read before the list, so a change in between is noticed.
        let version = *self.spaces.changes.borrow();
        let one = |s| Scope { spaces: vec![s], bad: vec![], all: false, version };
        let asked = asked.filter(|a| !a.is_empty());
        if let Some(own) = sees.person.as_ref().filter(|p| !p.owner).map(|p| &p.spaces) {
            return match asked {
                Some("all") => {
                    let (mut spaces, mut bad) = (vec![], vec![]);
                    for id in own {
                        match self.spaces.get(id) {
                            Ok(s) => spaces.push(s),
                            Err(e) if e.0 == 404 => {}
                            Err(_) => bad.push(id.clone()),
                        }
                    }
                    Ok(Scope { spaces, bad, all: true, version })
                }
                Some(a) => own.iter().find(|id| *id == a).ok_or_else(no_space).and_then(|id| self.spaces.get(id)).map(one),
                None => own.first().ok_or_else(no_space).and_then(|id| self.spaces.get(id)).map(one),
            };
        }
        match (&sees.space, asked) {
            (Some(own), None) => self.spaces.get(own).map(one),
            (Some(own), Some(a)) if own == a => self.spaces.get(own).map(one),
            (Some(_), Some(_)) => Err(no_space()),
            (None, Some("all")) => {
                let (spaces, bad) = self.spaces.all()?;
                Ok(Scope { spaces, bad, all: true, version })
            }
            (None, a) => self.spaces.get(a.unwrap_or(MAIN)).map(one),
        }
    }
    fn places(&self, who: Caller) -> Arc<Semaphore> {
        let mut all = lock(&self.places);
        all.retain(|_, p| Arc::strong_count(p) > 1);
        // Those without a name may be several, such as every program of this computer.
        let most = if who == Caller::Nameless { REQUESTS } else { OF_ONE };
        all.entry(who).or_insert_with(|| Arc::new(Semaphore::new(most))).clone()
    }
    fn cookie(&self) -> &'static str {
        if self.hosts.public.is_some() {
            HOST_COOKIE
        } else {
            COOKIE
        }
    }
    /// Every session the browser sent.
    fn cookies<'a>(&self, h: &'a HeaderMap) -> impl Iterator<Item = &'a str> {
        let name = self.cookie();
        h.get_all(header::COOKIE).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(';')).filter_map(move |p| p.trim().split_once('=').filter(|x| x.0 == name).map(|x| x.1))
    }
    /// Behind HTTPS the cookie never travels in the open.
    pub(crate) fn set_cookie(&self, r: &mut Response, value: &str, seconds: i64) {
        let secure = if self.hosts.public.is_some() { "; Secure" } else { "" };
        if let Ok(v) = HeaderValue::from_str(&format!("{}={value}; Path=/; HttpOnly; SameSite=Strict; Max-Age={seconds}{secure}", self.cookie())) {
            r.headers_mut().insert(header::SET_COOKIE, v);
        }
    }
    /// Who is calling. A key that is present but wrong never falls back to the session.
    fn caller(&self, h: &HeaderMap) -> Res<(Actor, Sees)> {
        if let Some(a) = h.get(header::AUTHORIZATION) {
            let key = a.to_str().ok().and_then(|a| a.strip_prefix("Bearer "));
            return match key.map(|k| self.access.agent(k.trim())).transpose()?.flatten() {
                Some(k) => Ok((Actor::Agent(k.name), Sees { t3: k.t3, space: Some(k.space), person: None })),
                None => Err(Fail(401, "bad_key", "This key is not valid.".into())),
            };
        }
        if self.locked {
            // Another service at this address can put a cookie of the same name in front of ours, so each one is tried.
            let mut inside = false;
            let mut person = None;
            for s in self.cookies(h) {
                inside = inside || (self.key_door && self.access.session(s)?);
                if person.is_none() && self.signin.is_some() {
                    person = self.access.session_person(s)?;
                }
            }
            if let Some(p) = person.filter(|_| !inside) {
                return Ok((if p.owner { Actor::You(Some(p.id.clone())) } else { Actor::Guest(p.id.clone()) }, Sees { t3: p.t3, space: None, person: Some(p) }));
            }
            if !inside {
                return Err(Fail(401, "enter", if self.signin.is_some() { "Sign in first." } else { "Enter with the access key first." }.into()));
            }
        }
        Ok((Actor::You(None), Sees { t3: true, space: None, person: None }))
    }
    /// Is this still the same caller, with the same rights? `None`: they may not be here any more.
    fn still(&self, h: &HeaderMap, sees: &Sees) -> Option<bool> {
        self.caller(h).ok().map(|(_, now)| now.person == sees.person)
    }
}
/// Those whose names are on a page, and everybody.
struct OnPage {
    all: Names,
    theirs: Names,
}
/// Is there anybody in it, of those that `App::sign` names, but whoever is looking?
fn names_others(v: &Value, sees: &Sees) -> bool {
    let me = sees.person.as_ref().map(|p| p.id.as_str());
    let other = |x: &Value| BY.iter().filter_map(|k| x[*k]["id"].as_str()).chain(x[ACCOUNT].as_str()).any(|id| me != Some(id));
    v.as_object().into_iter().flatten().any(|(_, all)| all.as_array().map_or_else(|| other(all), |l| l.iter().any(other)))
}
#[derive(serde::Serialize)]
#[serde(untagged)]
enum Shown {
    Plain(Box<Card>),
    Signed(Value),
}
/// Whose places a request takes.
#[derive(PartialEq, Eq, Hash)]
enum Caller {
    Person(String),
    Agent(String),
    /// At this computer, or with the access key.
    Nameless,
}
/// What the caller may look at. The person sees everything, unless they entered with the account of a guest.
#[derive(Clone)]
pub struct Sees {
    pub t3: bool,
    /// The only space of a key. `None`: every one.
    pub space: Option<String>,
    /// Whoever entered with an account. `None`: an agent, or the person at this computer or with the access key.
    pub person: Option<Person>,
}
impl Sees {
    pub fn guest(&self) -> bool {
        self.person.as_ref().is_some_and(|p| !p.owner)
    }
    /// The part of the list that this caller may know about.
    fn only(&self, mut rows: Vec<Row>) -> Vec<Row> {
        if let Some(p) = self.person.as_ref().filter(|p| !p.owner) {
            rows.retain(|r| p.spaces.contains(&r.id));
        }
        rows
    }
    /// May this event reach whoever is looking? What a door left out is for the owners, and `trim` says why.
    fn hears(&self, m: &News) -> bool {
        (self.t3 || !m.t3) && !(self.guest() && m.body["type"] == "left_out")
    }
    /// The address of T3 Code may carry the name of a machine, or of a person. On this computer it says nothing, so a key still gets that one.
    /// The same goes for a guest.
    fn trim(&self, v: &mut Value) {
        if (self.space.is_some() || self.guest()) && v["t3"]["origin"].as_str().is_some_and(|o| o.starts_with("https:")) {
            v["t3"]["origin"] = Value::Null;
        }
        // What a door left out is for whoever has the doors. A guest does not hear that there are any, past the name on a card.
        if let Some(o) = v.as_object_mut().filter(|_| self.guest()) {
            o.remove("leftOut");
        }
    }
}
/// The spaces one request may touch. Routes have no other way to a board.
#[derive(Clone)]
pub struct Scope {
    spaces: Vec<Arc<Space>>,
    /// Those that did not open.
    bad: Vec<String>,
    /// `?space=all`, even when there is only one.
    all: bool,
    version: u64,
}
impl Scope {
    /// Everything but reading happens in one space.
    fn one(&self) -> Res<&Space> {
        match self.spaces.as_slice() {
            [s] if !self.all => Ok(s),
            _ => Err(no_space()),
        }
    }
}
/// To a key that does not see T3 Code, its cards are as good as missing.
pub fn reach(s: &Space, sees: &Sees, id: &str) -> Res<()> {
    if !sees.t3 && s.store.card(id)?.source == Source::T3 {
        return Err(Fail(404, "not_found", "This card does not exist.".into()));
    }
    Ok(())
}
struct Line(Arc<App>, Option<String>);
impl Line {
    /// `None`: this person has too many already. Those of somebody else do not count.
    fn open(a: &Arc<App>, sees: &Sees) -> Option<Self> {
        let who = sees.person.as_ref().map(|p| p.email.clone());
        let mut all = lock(&a.lines);
        let n = all.entry(who.clone()).or_default();
        (*n < LINES).then(|| {
            *n += 1;
            Self(a.clone(), who)
        })
    }
}
impl Drop for Line {
    fn drop(&mut self) {
        let mut all = lock(&self.0.lines);
        if let Some(n) = all.get_mut(&self.1) {
            *n -= 1;
            if *n == 0 {
                all.remove(&self.1);
            }
        }
    }
}
impl IntoResponse for Fail {
    fn into_response(self) -> Response {
        (StatusCode::from_u16(self.0).unwrap_or(StatusCode::SERVICE_UNAVAILABLE), Json(json!({ "error": self.1, "message": self.2 }))).into_response()
    }
}
type S = State<Arc<App>>;
type E = Extension<Sees>;
type In = Extension<Scope>;
type Q = Query<HashMap<String, String>>;

/// The request's JSON. An empty body counts as an empty object.
pub(crate) struct Input(pub(crate) Value);
impl<T: Send + Sync> axum::extract::FromRequest<T> for Input {
    type Rejection = Fail;
    async fn from_request(r: Request<Body>, _: &T) -> Res<Self> {
        let b = axum::body::to_bytes(r.into_body(), BODY).await.map_err(|_| Fail(413, "too_large", "The request is larger than 64 kB.".into()))?;
        if b.is_empty() {
            return Ok(Self(json!({})));
        }
        serde_json::from_slice(&b).map(Self).map_err(|_| Fail(400, "bad_json", "The request is not valid JSON.".into()))
    }
}

// ---- API ----
async fn board(State(a): S, Extension(scope): In, Extension(sees): E) -> Res<Json<Value>> {
    if scope.all { a.boards(&scope, &sees).await } else { a.board(scope.one()?, &sees).await }.map(Json)
}
async fn create(State(a): S, Extension(scope): In, Extension(who): Extension<Actor>, Extension(sees): E, Input(b): Input) -> Res<Response> {
    Ok((StatusCode::CREATED, a.shown(&sees, scope.one()?.store.create(&who, &b)?).await).into_response())
}
async fn edit(State(a): S, Extension(scope): In, Extension(who): Extension<Actor>, Extension(sees): E, Path(id): Path<String>, Input(b): Input) -> Res<Response> {
    let s = scope.one()?;
    reach(s, &sees, &id)?;
    Ok(a.shown(&sees, s.store.edit(&who, &id, &b)?).await.into_response())
}
async fn remove(Extension(scope): In, Extension(who): Extension<Actor>, Extension(sees): E, Path(id): Path<String>) -> Res<Json<Value>> {
    let s = scope.one()?;
    reach(s, &sees, &id)?;
    s.store.delete(&who, &id)?;
    Ok(Json(json!({ "ok": true })))
}
async fn work(State(a): S, Extension(scope): In, Extension(who): Extension<Actor>, Extension(sees): E, Path(id): Path<String>, Input(b): Input) -> Res<Response> {
    let s = scope.one()?;
    reach(s, &sees, &id)?;
    Ok(a.shown(&sees, s.store.work(&who, &id, &b["step"])?).await.into_response())
}
async fn stop_work(State(a): S, Extension(scope): In, Extension(who): Extension<Actor>, Extension(sees): E, Path(id): Path<String>) -> Res<Response> {
    let s = scope.one()?;
    reach(s, &sees, &id)?;
    Ok(a.shown(&sees, s.store.stop_work(&who, &id)?).await.into_response())
}
async fn comments(State(a): S, Extension(scope): In, Extension(sees): E, Path(id): Path<String>) -> Res<Json<Value>> {
    let s = scope.one()?;
    reach(s, &sees, &id)?;
    Ok(Json(a.signed(&sees, json!({ "comments": s.store.comments(&id)? })).await))
}
async fn comment(State(a): S, Extension(scope): In, Extension(who): Extension<Actor>, Extension(sees): E, Path(id): Path<String>, Input(b): Input) -> Res<Response> {
    let s = scope.one()?;
    reach(s, &sees, &id)?;
    Ok((StatusCode::CREATED, Json(a.signed(&sees, json!({ "comment": s.store.comment(&who, &id, &b)? })).await["comment"].take())).into_response())
}
async fn delete_comment(Extension(scope): In, Extension(sees): E, Path((id, n)): Path<(String, i64)>) -> Res<Json<Value>> {
    let s = scope.one()?;
    reach(s, &sees, &id)?;
    let only = sees.person.as_ref().filter(|p| !p.owner).map(|p| p.id.as_str());
    s.store.delete_comment(&id, n, only)?;
    Ok(Json(json!({ "ok": true })))
}
async fn history(State(a): S, Extension(scope): In, Extension(sees): E, Path(id): Path<String>) -> Res<Json<Value>> {
    let s = scope.one()?;
    reach(s, &sees, &id)?;
    Ok(Json(a.signed(&sees, json!({ "history": s.store.history(&id)? })).await))
}
async fn archived(State(a): S, Extension(scope): In, Extension(sees): E, Query(q): Q) -> Res<Json<Value>> {
    let after = q.get("after").map_or(Ok(0), |a| a.parse()).map_err(|_| Fail(422, "bad_field", "after is a number.".into()))?;
    Ok(Json(a.signed(&sees, scope.one()?.store.archived(q.get("search").map_or("", String::as_str), after)?).await))
}
async fn archive_done(Extension(scope): In, Extension(who): Extension<Actor>) -> Res<Json<Value>> {
    Ok(Json(json!({ "archived": scope.one()?.store.archive_done(&who)? })))
}
async fn archive(State(a): S, Extension(scope): In, Extension(who): Extension<Actor>, Extension(sees): E, Path(id): Path<String>) -> Res<Json<Value>> {
    let s = scope.one()?;
    reach(s, &sees, &id)?;
    Ok(Json(a.card(&sees, &s.store.archive(&who, &id)?).await))
}
async fn unarchive(State(a): S, Extension(scope): In, Extension(who): Extension<Actor>, Extension(sees): E, Path(id): Path<String>) -> Res<Json<Value>> {
    let s = scope.one()?;
    reach(s, &sees, &id)?;
    Ok(Json(a.card(&sees, &s.store.unarchive(&who, &id)?).await))
}
async fn queue(State(a): S, Extension(scope): In, Extension(sees): E) -> Res<Json<Value>> {
    Ok(Json(a.signed(&sees, json!({ "now": crate::util::now(), "cards": scope.one()?.store.queue()? })).await))
}
async fn take(State(a): S, Extension(scope): In, Extension(who): Extension<Actor>, Extension(sees): E, Input(b): Input) -> Res<Json<Value>> {
    let s = scope.one()?;
    if !b["id"].is_null() && !b["id"].is_string() {
        return Err(Fail(422, "bad_field", "The id has to be text.".into()));
    }
    let id = b["id"].as_str();
    if let Some(id) = id {
        reach(s, &sees, id)?;
    }
    Ok(Json(a.signed(&sees, json!({ "card": s.store.take(&who, id, &b["step"])? })).await))
}
async fn rules(State(a): S, Extension(scope): In, Extension(sees): E) -> Res<Json<Value>> {
    let s = scope.one()?;
    Ok(Json(a.rules(s, &sees, s.store.rules()?.json())))
}
async fn change_rules(Extension(scope): In, Input(b): Input) -> Res<Json<Value>> {
    Ok(Json(scope.one()?.store.change_rules(&b)?.json()))
}
async fn doors(State(a): S, Extension(scope): In) -> Res<Json<Value>> {
    door::list(&a.access, &scope.one()?.id).map(Json)
}
async fn new_door(State(a): S, Extension(scope): In, Input(b): Input) -> Res<Response> {
    Ok((StatusCode::CREATED, Json(door::create(&a.access, &scope.one()?.id, &b)?)).into_response())
}
async fn change_door(State(a): S, Extension(scope): In, Path(name): Path<String>, Input(b): Input) -> Res<Json<Value>> {
    door::change(&a.access, &scope.one()?.id, &name, &b).map(Json)
}
async fn revoke_door(State(a): S, Extension(scope): In, Path(name): Path<String>) -> Res<Json<Value>> {
    door::revoke(&a.access, &scope.one()?.id, &name)?;
    Ok(Json(json!({ "ok": true })))
}
async fn saw_left_out(Extension(scope): In, Path(name): Path<String>) -> Res<Json<Value>> {
    scope.one()?.store.saw_left_out(&name)?;
    Ok(Json(json!({ "ok": true })))
}
async fn demo(Extension(scope): In, Input(b): Input) -> Res<Json<Value>> {
    let Some(on) = b["on"].as_bool() else { return Err(Fail(422, "bad_field", "Send { \"on\": true } or { \"on\": false }.".into())) };
    scope.one()?.demo.set(on)?;
    Ok(Json(json!({ "demo": on })))
}
async fn t3_projects(State(a): S) -> Res<Json<Value>> {
    a.t3.projects().map(Json)
}
async fn t3_send_project(State(a): S, Input(b): Input) -> Res<Json<Value>> {
    if let (Some(id), true) = (b["id"].as_str(), b["left"] == true) {
        a.t3.leave_project(id)?;
        return a.t3.projects().map(Json);
    }
    let (Some(id), Some(space)) = (b["id"].as_str(), b["space"].as_str()) else { return Err(Fail(422, "bad_field", "Send { \"id\": project, \"space\": space }.".into())) };
    a.t3.send_project(id, space)?;
    a.t3.projects().map(Json)
}
/// What of T3 Code stays off the board. The titles sent take the place of those there were.
async fn t3_leave_out(State(a): S, Input(b): Input) -> Res<Json<Value>> {
    let bad = || Fail(422, "bad_field", "Send { \"titles\": [text], \"onlyLive\": true or false }, or one of them.".into());
    let titles: Option<Vec<String>> = serde_json::from_value(b["titles"].clone()).map_err(|_| bad())?;
    let only_live: Option<bool> = serde_json::from_value(b["onlyLive"].clone()).map_err(|_| bad())?;
    if titles.is_none() && only_live.is_none() {
        return Err(bad());
    }
    a.t3.leave_out(&Change { forget_titles: titles.is_some(), titles: titles.unwrap_or_default(), only_live, ..Default::default() })?;
    a.t3.projects().map(Json)
}
async fn t3_find(State(a): S, Input(b): Input) -> Res<Response> {
    if !b["origin"].is_null() && !b["origin"].is_string() {
        return Err(Fail(422, "bad_origin", "The origin has to be text.".into()));
    }
    // On its own task: closing the tab in the middle must not leave the old access half revoked.
    let done = tokio::spawn(async move { a.t3.find(b["origin"].as_str(), b["replace"] == true).await }).await;
    Ok(Json(done.unwrap_or_else(|_| Err(Fail(503, "busy", "Something went wrong. Try again.".into())))?).into_response())
}
async fn t3_connect(State(a): S) -> Res<Json<Value>> {
    Ok(Json(json!({ "url": a.t3.connect().await? })))
}
async fn t3_disconnect(State(a): S) -> Res<Json<Value>> {
    Ok(Json(json!({ "revoked": a.t3.disconnect().await? })))
}
async fn t3_callback(State(a): S, Query(q): Q) -> Response {
    // On its own task: closing the tab must not leave a token behind that nobody kept or gave back.
    let done = tokio::spawn(async move { a.t3.callback(&q).await }).await;
    let (status, title, key, notice) = match done {
        Ok(Ok(())) => (StatusCode::OK, "Connected", "t3On", Notice::Done),
        Ok(Err(n)) => (StatusCode::BAD_REQUEST, "Not connected", "t3Off", n),
        Err(_) => (StatusCode::SERVICE_UNAVAILABLE, "Not connected", "t3Off", Notice::Failed),
    };
    // `back.js` puts it in the language of the browser.
    let (code, text) = (notice.code(), notice.sentence().replace('&', "&amp;").replace('<', "&lt;"));
    let page = format!("<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><title>{title} · Boardlings</title><link rel=\"stylesheet\" href=\"/base.css\"><link rel=\"stylesheet\" href=\"/enter.css\"><script type=\"module\" src=\"/back.js\" blocking=\"render\"></script><main><h1 data-t=\"{key}\">{title}</h1><p data-t=\"t3_{code}\">{text}</p></main></html>");
    (status, [(header::CONTENT_TYPE, "text/html; charset=utf-8"), (header::CACHE_CONTROL, "no-store")], page).into_response()
}
fn no_key() -> Fail {
    Fail(401, "no_key", "MCP needs a key, in the header Authorization: Bearer <key>. Create one with: boardlings key new <name>".into())
}
async fn mcp_door(State(a): S, Extension(scope): In, Extension(who): Extension<Actor>, Extension(sees): E, Input(m): Input) -> Res<Response> {
    if !matches!(who, Actor::Agent(_)) {
        return Err(no_key());
    }
    Ok(match mcp::answer(&a, scope.one()?, &who, &sees, &m).await {
        Some(v) => Json(v).into_response(),
        None => StatusCode::ACCEPTED.into_response(),
    })
}

/// Changes with the list of spaces. The page sends back the one it read, so a new name that came while it was not listening is not lost.
fn mark(rows: &[Row]) -> String {
    let all: Vec<_> = rows.iter().map(|r| (&r.id, &r.name)).collect();
    crate::util::sha(&json!(all).to_string())[..12].into()
}
/// And with the names that are on the page: one may have changed while it was not listening. Without accounts it is the list alone.
fn page_mark(list: String, on_page: Option<&OnPage>) -> String {
    let Some(names) = on_page else { return list };
    let mut names: Vec<_> = names.theirs.iter().map(|(id, k)| (id, &k.name, k.role)).collect();
    names.sort_unstable();
    crate::util::sha(&json!([list, names]).to_string())[..12].into()
}
/// Where each space was when the page last read it: `12`, or `main:12,studio:7` for all of them.
/// `None`: the spaces are not the same any more, or the number makes no sense.
fn cursor(scope: &Scope, text: &str) -> Option<Vec<i64>> {
    if !scope.all {
        return text.parse().ok().map(|n| vec![n]);
    }
    let sent: HashMap<&str, i64> = text.split(',').map(|p| p.split_once(':').and_then(|(id, n)| Some((id, n.parse().ok()?)))).collect::<Option<_>>()?;
    let at: Vec<i64> = scope.spaces.iter().filter_map(|s| sent.get(s.id.as_str()).copied()).collect();
    (sent.len() == at.len() && at.len() == scope.spaces.len()).then_some(at)
}
async fn live(State(a): S, Extension(scope): In, Extension(sees): E, h: HeaderMap, Query(q): Q) -> Res<Response> {
    let line = Line::open(&a, &sees).ok_or(Fail(429, "too_many_tabs", "Too many boards are open. Close one of them.".into()))?;
    let mut people = a.access.people.subscribe();
    let mut changes = a.spaces.changes.subscribe();
    let guest = sees.guest();
    // A guest does not hear that something changed in a space of others. What they open is looked at again below.
    let mut changed = *changes.borrow_and_update() != scope.version && !guest;
    let spaces = a.spaces.clone();
    let known = sees.clone();
    let list = move || spaces.list().map(|l| mark(&known.only(l)));
    let listed = list()?;
    let mut on_page = a.on_page(&sees).await?;
    if let Some(read) = q.get("list").filter(|_| scope.all) {
        changed |= *read != page_mark(listed.clone(), on_page.as_ref());
    }
    // Now that the line listens: what changed since the guard looked would not be news to it.
    changed |= !a.still(&h, &sees).ok_or_else(sign_in_first)?;
    // Listens before reading what was missed, so nothing falls in between. Each space has a channel of its own.
    let (send, mut news) = mpsc::channel::<(usize, Result<News, RecvError>)>(64);
    for (n, s) in scope.spaces.iter().enumerate() {
        let (send, mut channel) = (send.clone(), s.store.live.subscribe());
        tokio::spawn(async move {
            loop {
                let m = tokio::select! { m = channel.recv() => m, _ = send.closed() => return };
                let over = m.is_err();
                if send.send((n, m)).await.is_err() || over {
                    return;
                }
            }
        });
    }
    drop(send);
    let from = h.get("last-event-id").and_then(|v| v.to_str().ok()).or(q.get("since").map(String::as_str)).and_then(|s| cursor(&scope, s)).filter(|_| !changed);
    let mut missed = vec![];
    if let Some(from) = &from {
        for (n, s) in scope.spaces.iter().enumerate() {
            missed.push(s.store.since(from[n])?);
        }
    }
    let missed: Option<Vec<_>> = missed.into_iter().collect::<Option<_>>().filter(|_| from.is_some());
    let mut at = from.unwrap_or_default();
    let (ids, all): (Vec<String>, bool) = (scope.spaces.iter().map(|s| s.id.clone()).collect(), scope.all);
    // The line must not keep a deleted space open.
    drop(scope);
    let who = sees.clone();
    let change = move |at: &[i64], n: usize, mut v: Value| {
        who.trim(&mut v);
        let id = if all {
            v["space"] = json!(ids[n]);
            ids.iter().zip(at).map(|(id, s)| format!("{id}:{s}")).collect::<Vec<_>>().join(",")
        } else {
            at[n].to_string()
        };
        Event::default().event("change").id(id).data(v.to_string())
    };
    let stream = async_stream::stream! {
        let _line = line;
        let reload = || Ok::<_, Infallible>(Event::default().event("reload").data("{}"));
        yield Ok(Event::default().retry(Duration::from_secs(1)).comment("hello"));
        let Some(missed) = missed else { yield reload(); return };
        let signed = sees.person.is_some();
        for (n, l) in missed.into_iter().enumerate() {
            for m in l {
                at[n] = m.body["seq"].as_i64().unwrap_or(at[n]);
                if sees.hears(&m) {
                    let said = a.signed(&sees, m.body).await;
                    yield Ok(change(&at, n, said));
                }
            }
        }
        let mut check = tokio::time::interval(Duration::from_secs(20));
        loop {
            tokio::select! {
                biased;
                // Whoever lost access with the board open stops receiving, and whoever got other rights reads the board again.
                // So does whoever has a name before them that is another one now.
                _ = people.changed() => match a.still(&h, &sees) {
                    Some(true) => if let Some(before) = &mut on_page { if a.renamed(&sees, before).await { yield reload(); return } },
                    Some(false) => { yield reload(); return }
                    None => return,
                },
                _ = check.tick() => if a.caller(&h).is_err() { return },
                // The page of the person shows the spaces themselves.
                r = changes.changed(), if all => {
                    if r.is_ok() && guest && list().is_ok_and(|l| l == listed) { continue }
                    if r.is_ok() { yield reload() }
                    return
                },
                m = news.recv() => match m {
                    Some((n, Ok(m))) => {
                        // Asked of the list each time: a `boardlings people remove` counts from the very next event.
                        match if signed { a.still(&h, &sees) } else { Some(true) } { Some(true) => {}, Some(false) => { yield reload(); return } None => return }
                        let s = m.body["seq"].as_i64().unwrap_or(0);
                        if s > at[n] {
                            at[n] = s;
                            if sees.hears(&m) {
                                let said = a.signed(&sees, m.body).await;
                                yield Ok(change(&at, n, said));
                            }
                        }
                    }
                    // Closed: the space was deleted.
                    Some((_, Err(e))) => { if all || e != RecvError::Closed { yield reload() } return }
                    None => return,
                }
            }
        }
    };
    Ok(Sse::new(stream).keep_alive(KeepAlive::new().interval(Duration::from_secs(20))).into_response())
}

// ---- the access key ----
async fn enter_page(State(a): S) -> Response {
    let mut page = asset("enter.html").unwrap_or_else(|| ENTER.as_bytes().to_vec());
    if a.signin.is_some() {
        // The page shows the account first. Without this mark it is the one with the key alone.
        let doors = if a.key_door { "<body data-doors=\"account key\">" } else { "<body data-doors=\"account\">" };
        page = String::from_utf8_lossy(&page).replacen("<body>", doors, 1).into_bytes();
    }
    ([(header::CONTENT_TYPE, "text/html; charset=utf-8"), (header::CACHE_CONTROL, "no-cache")], page).into_response()
}
fn from_form(b: &[u8]) -> Option<String> {
    let v = std::str::from_utf8(b).ok()?.split('&').find_map(|p| p.strip_prefix("key="))?;
    // Our keys only have unreserved characters, so there is nothing to decode.
    Some(v.to_string())
}
async fn enter(State(a): S, h: HeaderMap, body: axum::body::Bytes) -> Response {
    if !a.key_door {
        return Fail(403, "no_access_key", "This board opens with an account, not with an access key.".into()).into_response();
    }
    let form = is_form(&h);
    let key = if form { from_form(&body) } else { serde_json::from_slice::<Value>(&body).ok().and_then(|v| v["key"].as_str().map(String::from)) };
    let session = match a.access.enter(&key.unwrap_or_default()) {
        Ok(s) => s,
        Err(e) => return e.into_response(),
    };
    let Some(s) = session else {
        let mut w = lock(&a.wrong);
        w.retain(|t| t.elapsed() < Duration::from_secs(60));
        // The right key always works: guessing 256 bits is hopeless, and nobody can lock the owner out.
        if w.len() >= WRONG_KEYS_A_MINUTE {
            return Fail(429, "too_many_tries", "Too many tries. Wait a minute.".into()).into_response();
        }
        w.push(Instant::now());
        return Fail(401, "wrong_key", "This is not the access key.".into()).into_response();
    };
    let mut r = if form { (StatusCode::SEE_OTHER, [(header::LOCATION, "/")]).into_response() } else { Json(json!({ "ok": true })).into_response() };
    a.set_cookie(&mut r, &s, SESSION_DAYS * 86400);
    r
}
/// Signs out: every session that was sent ends here, so a copy of the cookie is worth nothing. `everywhere`: and so do those on other devices.
async fn leave(State(a): S, Extension(sees): E, h: HeaderMap, Input(b): Input) -> Res<Response> {
    if b["everywhere"] == true {
        a.access.end_every_session(sees.person.as_ref())?;
    }
    for s in a.cookies(&h) {
        a.access.leave(s)?;
        a.access.end_session(s)?;
    }
    let mut r = StatusCode::NO_CONTENT.into_response();
    a.set_cookie(&mut r, "", 0);
    Ok(r)
}
fn is_form(h: &HeaderMap) -> bool {
    content_type(h) == "application/x-www-form-urlencoded"
}
fn content_type(h: &HeaderMap) -> &str {
    h.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).and_then(|v| v.split(';').next()).unwrap_or("").trim()
}

// ---- page ----
fn asset(name: &str) -> Option<Vec<u8>> {
    // One spelling per file: paths compare equal with extra slashes or dots, addresses here do not.
    if !name.split('/').all(|p| !p.is_empty() && !p.starts_with('.') && !p.contains('\\') && !p.contains(':')) {
        return None;
    }
    // While working on the page, a debug build can read it from a folder.
    #[cfg(debug_assertions)]
    if let Some(d) = std::env::var_os("BOARDLINGS_WEB") {
        return std::fs::read(std::path::Path::new(&d).join(name)).ok();
    }
    WEB.get_file(name).map(|f| f.contents().to_vec())
}
fn kind(name: &str) -> &'static str {
    match name.rsplit('.').next().unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "webp" => "image/webp",
        "woff2" => "font/woff2",
        "json" | "webmanifest" => "application/json",
        _ => "application/octet-stream",
    }
}
async fn page(m: Method, u: Uri, h: HeaderMap) -> Response {
    let name = if u.path() == "/" { "index.html" } else { u.path().trim_start_matches('/') };
    let missing = || Fail(404, "not_found", "There is nothing here.".into()).into_response();
    if (m != Method::GET && m != Method::HEAD) || u.path().starts_with("//") {
        return missing();
    }
    let Some(b) = asset(name) else { return missing() };
    use sha2::Digest;
    let tag = format!("\"{}\"", sha2::Sha256::digest(&b).iter().take(12).map(|x| format!("{x:02x}")).collect::<String>());
    if h.get(header::IF_NONE_MATCH).is_some_and(|v| v.as_bytes() == tag.as_bytes()) {
        return (StatusCode::NOT_MODIFIED, [(header::ETAG, tag)]).into_response();
    }
    ([(header::CONTENT_TYPE, kind(name).to_string()), (header::ETAG, tag), (header::CACHE_CONTROL, "no-cache".into())], b).into_response()
}

// ---- the guard ----
fn head<'a>(h: &'a HeaderMap, k: &str) -> Option<&'a str> {
    h.get(k).map(|v| v.to_str().unwrap_or("?"))
}
/// Refuses what did not come from our own page: a rebound name, another site, or a write without our header.
fn trusted(a: &App, m: &Method, path: &str, h: &HeaderMap) -> Res<()> {
    let no = |code, text: &str| Err(Fail(403, code, text.into()));
    let mut hosts = h.get_all(header::HOST).iter();
    let ours = match (hosts.next().and_then(|v| v.to_str().ok()), hosts.next()) {
        (Some(host), None) => a.hosts.origin(host),
        _ => None,
    };
    let Some(ours) = ours else { return no("bad_host", "This address is not Boardlings.") };
    if head(h, "origin").is_some_and(|o| !o.eq_ignore_ascii_case(&ours)) {
        return no("bad_origin", "Another site cannot use Boardlings.");
    }
    // Ports of one machine count as the same site, so `same-site` is another program: only our own origin passes.
    let own = matches!(head(h, "sec-fetch-site"), None | Some("same-origin" | "none"));
    let arriving = m == Method::GET && ["/", "/enter", "/t3/callback", signin::BACK].contains(&path) && head(h, "sec-fetch-mode") == Some("navigate") && head(h, "sec-fetch-dest") == Some("document");
    if !own && !arriving {
        return no("cross_site", "Another site cannot use Boardlings.");
    }
    let writes = ![Method::GET, Method::HEAD].contains(m);
    if writes && !h.contains_key(header::AUTHORIZATION) {
        // An agent needs a key there, with or without our header.
        if path == "/mcp" {
            return Err(no_key());
        }
        // A door looks for its password by itself.
        if path == door::PATH {
            return Ok(());
        }
        // A form cannot send our header, so the one on the entry page has to prove its origin instead.
        let entry_form = path == "/enter" && is_form(h) && h.contains_key(header::ORIGIN);
        if head(h, "x-boardlings") != Some("1") && !entry_form {
            return no("no_header", "Writes need the header X-Boardlings: 1.");
        }
    }
    Ok(())
}
/// What no agent changes: the rules, the archive, and what others wrote. What a guest may do is in `guest_may`.
fn persons(path: &str) -> bool {
    ["/api/rules", "/api/archive"].contains(&path) || path.starts_with("/api/cards/") && (path.ends_with("/archive") || path.contains("/comments/"))
}
/// What a request gets, once it is known who asks: `None` for the name of the board alone, which has no space.
type Rights = (Actor, Sees, Option<Scope>);
/// Who is asking, and may they? As the list, the keys and the spaces are at this moment.
fn admit(a: &App, m: &Method, uri: &Uri, h: &HeaderMap) -> Res<Rights> {
    let path = uri.path();
    let (mut who, sees) = a.caller(h)?;
    let people = path == "/api/people" || path.starts_with("/api/people/");
    // Without a sign-in there is no such list: whoever got on it now would be an owner the day there is one.
    if people && a.signin.is_none() {
        return Err(signin::no_door());
    }
    // Before anything else a route could say: what a key hears about a space of others is always the same.
    let scope = if path.starts_with("/api/") || path == "/mcp" {
        let asked = Query::<HashMap<String, String>>::try_from_uri(uri).map_err(|_| no_space())?.0.remove("space");
        Some(a.scope(&sees, asked.as_deref())?)
    } else {
        None
    };
    let writes = ![Method::GET, Method::HEAD].contains(m);
    if matches!(who, Actor::Agent(_)) && (people || path.starts_with("/api/t3") || path.starts_with("/api/doors") || ["/api/demo", "/api/leave"].contains(&path) || (writes && persons(path))) {
        return Err(Fail(403, "person_only", "Only the person can do this, on the board.".into()));
    }
    if sees.guest() && (path.starts_with("/api/") && !guest_may(m, path) || path == "/t3/callback") {
        return Err(owner_only());
    }
    let guest = sees.person.as_ref().filter(|p| !p.owner && writes);
    if let (Some(p), Some(Ok(s))) = (guest, scope.as_ref().map(Scope::one)) {
        if a.settles(s, &sees)? {
            who = Actor::You(Some(p.id.clone()));
        }
    }
    Ok((who, sees, scope))
}
/// `None`: the wait was too long.
async fn place(places: &Semaphore) -> Option<SemaphorePermit<'_>> {
    tokio::time::timeout(Duration::from_secs(5), places.acquire()).await.ok()?.ok()
}
async fn guard(State(a): S, req: Request<Body>, next: Next) -> Response {
    let (m, path, h) = (req.method().clone(), req.uri().path().to_string(), req.headers());
    // `http://name/path` on the request line would sidestep the Host check.
    if req.uri().authority().is_some() {
        return Fail(403, "bad_host", "This address is not Boardlings.".into()).into_response();
    }
    if let Err(e) = trusted(&a, &m, &path, h) {
        return e.into_response();
    }
    // A door has its own password, and no other one opens it. Nothing after this line knows what a door is.
    if path == door::PATH {
        return if m == Method::POST { door::knock(&a, req).await } else { no_method().await.into_response() };
    }
    let writes = ![Method::GET, Method::HEAD].contains(&m);
    // The return of a sign-in comes from T3 Code without our cookie. Its one-time state is what lets it in.
    let returning = !writes && path == "/t3/callback" && Query::<HashMap<String, String>>::try_from_uri(req.uri()).is_ok_and(|q| q.get("state").is_some_and(|s| a.t3.expects(s)));
    // The two doors of the sign-in are open too, where there is one.
    let door = a.signin.as_ref().filter(|_| [signin::START, signin::BACK].contains(&path.as_str()));
    let open = OPEN.contains(&path.as_str()) || door.is_some();
    // Nobody writes there, and waiting for what a visitor without the key sends would hold a place of the board.
    if open && writes && !["/enter", signin::START].contains(&path.as_str()) {
        return no_method().await.into_response();
    }
    let refuse = |e: Fail| {
        if a.locked && path == "/" && m == Method::GET {
            return (StatusCode::SEE_OTHER, [(header::LOCATION, "/enter")]).into_response();
        }
        e.into_response()
    };
    let asks = !open && !returning;
    let mut own = None;
    if asks {
        match admit(&a, &m, req.uri(), h) {
            Ok((Actor::Agent(name), ..)) => own = Some(a.places(Caller::Agent(name))),
            Ok((_, sees, _)) => own = Some(a.places(sees.person.map_or(Caller::Nameless, |p| Caller::Person(p.email)))),
            Err(e) => return refuse(e),
        }
    }
    let busy = || Fail(503, "busy", "Too many requests at once. Try again.".into()).into_response();
    let (first, most, patience) = match door {
        Some(s) => (Some(&s.places), ENTRY, ENTRY_WAIT),
        None if writes && path == "/enter" => (Some(&a.entries), ENTRY, ENTRY_WAIT),
        None => (own.as_deref(), BODY, BODY_WAIT),
    };
    let (mut parts, body) = req.into_parts();
    let _first = match first {
        Some(places) => match place(places).await {
            Some(p) => Some(p),
            None => return busy(),
        },
        None => None,
    };
    let body = if writes {
        match tokio::time::timeout(patience, axum::body::to_bytes(body, most)).await {
            Ok(Ok(b)) => {
                if !b.is_empty() && content_type(&parts.headers) != "application/json" && !(path == "/enter" && is_form(&parts.headers)) {
                    return Fail(400, "not_json", "Send JSON, with Content-Type: application/json.".into()).into_response();
                }
                Body::from(b)
            }
            Ok(Err(_)) => return Fail(413, "too_large", format!("The request is larger than {} kB.", most / 1024)).into_response(),
            Err(_) => return busy(),
        }
    } else {
        Body::empty()
    };
    // The doors of whoever is not in yet run in the places they already have.
    let _slot = if open && writes || door.is_some() {
        None
    } else {
        match place(&a.slots).await {
            Some(p) => Some(p),
            None => return busy(),
        }
    };
    if asks {
        // All of that took its time, and the list may be another one by now: what counts is who they are when it happens.
        match admit(&a, &m, &parts.uri, &parts.headers) {
            Ok((who, sees, scope)) => {
                parts.extensions.insert(who);
                parts.extensions.insert(sees);
                if let Some(s) = scope {
                    parts.extensions.insert(s);
                }
            }
            Err(e) => return refuse(e),
        }
    }
    next.run(Request::from_parts(parts, body)).await
}
/// Protective headers, outside everything else so that refusals carry them too.
async fn shield(req: Request<Body>, next: Next) -> Response {
    let private = req.uri().path().starts_with("/api/") || ["/mcp", door::PATH].contains(&req.uri().path());
    let mut r = next.run(req).await;
    let h = r.headers_mut();
    for (k, v) in [
        ("content-security-policy", CSP),
        ("x-content-type-options", "nosniff"),
        ("x-frame-options", "DENY"),
        ("referrer-policy", "no-referrer"),
        ("cross-origin-resource-policy", "same-origin"),
        ("cross-origin-opener-policy", "same-origin"),
    ] {
        h.insert(k, HeaderValue::from_static(v));
    }
    if private {
        h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    r
}
async fn no_method() -> Fail {
    Fail(404, "not_found", "This address does not take this kind of request.".into())
}

pub fn routes(a: Arc<App>) -> Router {
    Router::new()
        .route("/health", get(|| async { Json(json!({ "ok": true, "version": env!("CARGO_PKG_VERSION") })) }))
        .route("/enter", get(enter_page).post(enter))
        .route("/api/board", get(board))
        .route("/api/live", get(live))
        .route("/api/cards", post(create))
        .route("/api/cards/{id}", patch(edit).delete(remove))
        .route("/api/cards/{id}/work", post(work).delete(stop_work))
        .route("/api/cards/{id}/comments", get(comments).post(comment))
        .route("/api/cards/{id}/comments/{n}", delete(delete_comment))
        .route("/api/cards/{id}/history", get(history))
        .route("/api/cards/{id}/archive", post(archive).delete(unarchive))
        .route("/api/archive", get(archived).post(archive_done))
        .route("/api/queue", get(queue))
        .route("/api/queue/take", post(take))
        .route("/api/rules", get(rules).patch(change_rules))
        .route("/api/doors", get(doors).post(new_door))
        .route("/api/doors/{name}", patch(change_door).delete(revoke_door))
        .route("/api/doors/{name}/left-out", delete(saw_left_out))
        .route("/api/demo", post(demo))
        .route("/api/leave", post(leave))
        .route("/api/people", get(signin::people).post(signin::set_person))
        .route("/api/people/{email}", delete(signin::remove_person))
        .route("/api/people/{email}/account", delete(signin::release_person))
        .route(signin::START, post(signin::start))
        .route(signin::BACK, get(signin::back))
        .route("/api/t3/projects", get(t3_projects).post(t3_send_project))
        .route("/api/t3/leave-out", post(t3_leave_out))
        .route("/api/t3/find", post(t3_find))
        .route("/api/t3/connect", post(t3_connect))
        .route("/api/t3/disconnect", post(t3_disconnect))
        .route("/t3/callback", get(t3_callback))
        // An MCP client probes GET and expects exactly 405 when there is no stream to open.
        .route("/mcp", post(mcp_door).fallback(|| async { StatusCode::METHOD_NOT_ALLOWED }))
        .method_not_allowed_fallback(no_method)
        .fallback(page)
        .layer(middleware::from_fn_with_state(a.clone(), guard))
        .layer(middleware::from_fn(shield))
        .with_state(a)
}
/// The work that goes on by itself: the example, T3 Code, the list of spaces, and the sweep of silent agents.
pub fn background(a: &Arc<App>) {
    tokio::spawn(a.t3.clone().run());
    let app = a.clone();
    tokio::spawn(async move {
        let mut steps: HashMap<String, usize> = HashMap::new();
        loop {
            tokio::time::sleep(crate::demo::BEAT).await;
            for s in app.spaces.all().map(|a| a.0).unwrap_or_default() {
                let n = steps.entry(s.id.clone()).or_default();
                if !s.demo.on() {
                    *n = 0;
                    continue;
                }
                if let Err(e) = s.demo.beat(*n) {
                    crate::err!("the example stopped for a moment: {}", e.1);
                }
                *n += 1;
            }
        }
    });
    let app = a.clone();
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            if let Err(e) = app.spaces.sync() {
                crate::err!("could not read the list of spaces: {}", e.1);
            }
            if let Err(e) = app.access.follow_people() {
                crate::err!("could not read the list of people: {}", e.1);
            }
            if let Err(e) = app.t3.follow_rule() {
                crate::err!("could not read what of T3 Code stays off the board: {}", e.1);
            }
        }
    });
    let a = a.clone();
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(30)).await;
            let done = a.access.keys().and_then(|k| {
                let mut done = door::tell_lost(&a);
                // One that does not open is already in the log. One that fails leaves the others to be swept.
                for s in a.spaces.all()?.0 {
                    let here: Vec<String> = k.iter().filter(|k| k.space == s.id).map(|k| k.name.clone()).collect();
                    done = done.and(s.store.sweep(crate::util::now_s(), &here));
                }
                done
            });
            if let Err(e) = done {
                crate::err!("the sweep failed: {}", e.1);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::people::By;
    fn with_accounts() -> App {
        let access = Arc::new(Access::open(None).unwrap());
        let spaces = Arc::new(Spaces::open(None, access.clone(), false, false).unwrap());
        let (rest, public, owner) = (Duration::from_secs(30), "board.example".to_string(), crate::client::owner);
        let config = crate::t3::Config { token: None, candidates: vec![], cli: None, port: 0, every: rest, look_again: rest, machines: rest, slowest: rest, public: Some(public.clone()), owner };
        let t3 = Arc::new(T3::new(config, spaces.clone(), access.clone()).unwrap());
        let signin = signin::Config { issuer: "https://accounts.example".into(), client: "board".into(), secret: "made-up".into(), public: public.clone(), owner };
        App::new(spaces, access, t3, Hosts { port: 0, extra: None, public: Some(public) }, true).with_sign_in(SignIn::new(signin).unwrap(), false).unwrap()
    }
    /// All the answers have only one thread here, so nothing at all would move if the comparing were on it.
    #[tokio::test]
    async fn the_others_go_on_while_the_names_are_compared() {
        let a = Arc::new(with_accounts());
        let [ana, bo] = ["ana@example.com", "bo@example.com"].map(|who| a.access.set_person(who, true, false, &[], By::Terminal).unwrap());
        let card = json!({ "card": { "madeBy": { "kind": "person", "id": ana.id } } });
        let sees = |p: &Person| Sees { t3: true, space: None, person: Some(p.clone()) };
        // Holds up the comparing for a second.
        let (holds, held) = std::sync::mpsc::channel();
        let b = a.clone();
        let slow = std::thread::spawn(move || {
            let _looks = lock(&b.access.looks.0);
            holds.send(()).unwrap();
            std::thread::sleep(Duration::from_secs(1));
        });
        held.recv().unwrap();
        let start = Instant::now();
        let (b, his, asked) = (a.clone(), sees(&bo), card.clone());
        let named = tokio::spawn(async move { b.signed(&his, asked).await });
        let (b, hers) = (a.clone(), sees(&ana));
        let listed = tokio::spawn(async move { b.on_page(&hers).await.unwrap().unwrap().theirs.len() });
        tokio::time::sleep(Duration::from_millis(50)).await;
        // Who made it themselves does not need a name, and does not wait for one either.
        assert_eq!(a.signed(&sees(&ana), card).await["card"]["madeBy"], json!({ "kind": "you" }));
        assert!(!named.is_finished() && !listed.is_finished() && start.elapsed() < Duration::from_millis(700), "{:?}", start.elapsed());
        assert_eq!(named.await.unwrap()["card"]["madeBy"], json!({ "kind": "person", "name": "ana", "role": "owner" }));
        assert_eq!(listed.await.unwrap(), 2);
        slow.join().unwrap();
    }
}
