//! The doors: page, API, live events, T3 Code sign-in and MCP. Every request passes `guard` first.
use crate::access::{Access, Row, MAIN, SESSION_DAYS};
use crate::door;
use crate::mcp;
use crate::said::Notice;
use crate::spaces::{no_space, Space, Spaces};
use crate::store::{Actor, Fail, News, Res, Source};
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
use std::collections::HashMap;
use std::convert::Infallible;
use std::net::IpAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::{broadcast::error::RecvError, mpsc, Semaphore};

static WEB: Dir = include_dir!("$CARGO_MANIFEST_DIR/web");
const COOKIE: &str = "boardlings_session";
const LINES: usize = 12;
const REQUESTS: usize = 16;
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
    /// `--host`, `--public-url` or `--require-key` was used: everything but `OPEN` needs the access key.
    pub locked: bool,
    lines: AtomicUsize,
    slots: Semaphore,
    entries: Semaphore,
    pub(crate) doors: Semaphore,
    pub(crate) arriving: door::Arriving,
    wrong: Mutex<Vec<Instant>>,
}
impl App {
    pub fn new(spaces: Arc<Spaces>, access: Arc<Access>, t3: Arc<T3>, hosts: Hosts, locked: bool) -> Self {
        Self { spaces, access, t3, hosts, locked, lines: AtomicUsize::new(0), slots: Semaphore::new(REQUESTS), entries: Semaphore::new(ENTRIES), doors: Semaphore::new(door::PLACES), arriving: Default::default(), wrong: Default::default() }
    }
    pub fn board(&self, s: &Space, sees: &Sees) -> Res<Value> {
        let mut b = s.store.view(sees.t3)?;
        b["demo"] = json!(s.demo.on());
        b["locked"] = json!(self.locked);
        b["t3"] = if sees.t3 { json!(self.t3.status(Some(&s.id))) } else { Value::Null };
        sees.trim(&mut b);
        Ok(b)
    }
    /// Every space in one answer, each card and agent with the space it is in. Only for the person.
    fn boards(&self, scope: &Scope, sees: &Sees) -> Res<Value> {
        let (mut seq, mut rules, mut left, mut cards, mut agents, mut demos, mut bad) = (serde_json::Map::new(), serde_json::Map::new(), serde_json::Map::new(), vec![], vec![], vec![], scope.bad.clone());
        for s in &scope.spaces {
            // One that broke does not hide the others, and the page says which one is missing.
            let Ok(mut b) = s.store.view(sees.t3) else {
                bad.push(s.id.clone());
                continue;
            };
            seq.insert(s.id.clone(), b["seq"].take());
            rules.insert(s.id.clone(), b["rules"].take());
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
        let rows = self.spaces.list()?;
        let mark = mark(&rows);
        let list: Vec<Value> = rows.into_iter().map(|r| json!({ "demo": demos.contains(&r.id), "broken": bad.contains(&r.id), "id": r.id, "name": r.name })).collect();
        Ok(json!({ "seq": seq, "now": crate::util::now(), "locked": self.locked, "spaces": list, "list": mark, "rules": rules, "leftOut": left, "cards": cards, "agents": agents, "t3": self.t3.status(None) }))
    }
    /// Settles, before any route runs, which spaces a request may touch. The word `all` is for the person, to read.
    /// A key learns nothing here: every space but its own gets the answer of one that does not exist.
    fn scope(&self, sees: &Sees, asked: Option<&str>) -> Res<Scope> {
        // Read before the list, so a change in between is noticed.
        let version = *self.spaces.changes.borrow();
        let one = |s| Scope { spaces: vec![s], bad: vec![], all: false, version };
        match (&sees.space, asked.filter(|a| !a.is_empty())) {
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
    /// Behind HTTPS the cookie never travels in the open.
    fn set_cookie(&self, r: &mut Response, value: &str, seconds: i64) {
        let secure = if self.hosts.public.is_some() { "; Secure" } else { "" };
        if let Ok(v) = HeaderValue::from_str(&format!("{COOKIE}={value}; Path=/; HttpOnly; SameSite=Strict; Max-Age={seconds}{secure}")) {
            r.headers_mut().insert(header::SET_COOKIE, v);
        }
    }
    /// Who is calling. A key that is present but wrong never falls back to the session.
    fn caller(&self, h: &HeaderMap) -> Res<(Actor, Sees)> {
        if let Some(a) = h.get(header::AUTHORIZATION) {
            let key = a.to_str().ok().and_then(|a| a.strip_prefix("Bearer "));
            return match key.map(|k| self.access.agent(k.trim())).transpose()?.flatten() {
                Some(k) => Ok((Actor::Agent(k.name), Sees { t3: k.t3, space: Some(k.space) })),
                None => Err(Fail(401, "bad_key", "This key is not valid.".into())),
            };
        }
        if self.locked {
            // Another service at this address can put a cookie of the same name in front of ours, so each one is tried.
            let mut inside = false;
            for s in cookies(h) {
                inside = inside || self.access.session(s)?;
            }
            if !inside {
                return Err(Fail(401, "enter", "Enter with the access key first.".into()));
            }
        }
        Ok((Actor::You, Sees { t3: true, space: None }))
    }
}
/// What the caller may look at. The person sees everything.
#[derive(Clone)]
pub struct Sees {
    pub t3: bool,
    /// The only space of a key. `None`: every one.
    pub space: Option<String>,
}
impl Sees {
    /// The address of T3 Code may carry the name of a machine, or of a person. On this computer it says nothing, so a key still gets that one.
    fn trim(&self, v: &mut Value) {
        if self.space.is_some() && v["t3"]["origin"].as_str().is_some_and(|o| o.starts_with("https:")) {
            v["t3"]["origin"] = Value::Null;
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
struct Line(Arc<App>);
impl Drop for Line {
    fn drop(&mut self) {
        self.0.lines.fetch_sub(1, Ordering::Relaxed);
    }
}
/// Every session the browser sent.
fn cookies(h: &HeaderMap) -> impl Iterator<Item = &str> {
    h.get_all(header::COOKIE).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(';')).filter_map(|p| p.trim().split_once('=').filter(|x| x.0 == COOKIE).map(|x| x.1))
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
struct Input(Value);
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
    if scope.all { a.boards(&scope, &sees) } else { a.board(scope.one()?, &sees) }.map(Json)
}
async fn create(Extension(scope): In, Extension(who): Extension<Actor>, Input(b): Input) -> Res<Response> {
    Ok((StatusCode::CREATED, Json(scope.one()?.store.create(&who, &b)?)).into_response())
}
async fn edit(Extension(scope): In, Extension(who): Extension<Actor>, Extension(sees): E, Path(id): Path<String>, Input(b): Input) -> Res<Response> {
    let s = scope.one()?;
    reach(s, &sees, &id)?;
    Ok(Json(s.store.edit(&who, &id, &b)?).into_response())
}
async fn remove(Extension(scope): In, Extension(who): Extension<Actor>, Extension(sees): E, Path(id): Path<String>) -> Res<Json<Value>> {
    let s = scope.one()?;
    reach(s, &sees, &id)?;
    s.store.delete(&who, &id)?;
    Ok(Json(json!({ "ok": true })))
}
async fn work(Extension(scope): In, Extension(who): Extension<Actor>, Extension(sees): E, Path(id): Path<String>, Input(b): Input) -> Res<Response> {
    let s = scope.one()?;
    reach(s, &sees, &id)?;
    Ok(Json(s.store.work(&who, &id, &b["step"])?).into_response())
}
async fn stop_work(Extension(scope): In, Extension(who): Extension<Actor>, Extension(sees): E, Path(id): Path<String>) -> Res<Response> {
    let s = scope.one()?;
    reach(s, &sees, &id)?;
    Ok(Json(s.store.stop_work(&who, &id)?).into_response())
}
async fn comments(Extension(scope): In, Extension(sees): E, Path(id): Path<String>) -> Res<Json<Value>> {
    let s = scope.one()?;
    reach(s, &sees, &id)?;
    Ok(Json(json!({ "comments": s.store.comments(&id)? })))
}
async fn comment(Extension(scope): In, Extension(who): Extension<Actor>, Extension(sees): E, Path(id): Path<String>, Input(b): Input) -> Res<Response> {
    let s = scope.one()?;
    reach(s, &sees, &id)?;
    Ok((StatusCode::CREATED, Json(s.store.comment(&who, &id, &b)?)).into_response())
}
async fn delete_comment(Extension(scope): In, Path((id, n)): Path<(String, i64)>) -> Res<Json<Value>> {
    scope.one()?.store.delete_comment(&id, n)?;
    Ok(Json(json!({ "ok": true })))
}
async fn history(Extension(scope): In, Extension(sees): E, Path(id): Path<String>) -> Res<Json<Value>> {
    let s = scope.one()?;
    reach(s, &sees, &id)?;
    Ok(Json(json!({ "history": s.store.history(&id)? })))
}
async fn archived(Extension(scope): In, Query(q): Q) -> Res<Json<Value>> {
    let after = q.get("after").map_or(Ok(0), |a| a.parse()).map_err(|_| Fail(422, "bad_field", "after is a number.".into()))?;
    Ok(Json(scope.one()?.store.archived(q.get("search").map_or("", String::as_str), after)?))
}
async fn archive_done(Extension(scope): In, Extension(who): Extension<Actor>) -> Res<Json<Value>> {
    Ok(Json(json!({ "archived": scope.one()?.store.archive_done(&who)? })))
}
async fn archive(Extension(scope): In, Extension(who): Extension<Actor>, Path(id): Path<String>) -> Res<Json<Value>> {
    Ok(Json(json!(scope.one()?.store.archive(&who, &id)?)))
}
async fn unarchive(Extension(scope): In, Extension(who): Extension<Actor>, Path(id): Path<String>) -> Res<Json<Value>> {
    Ok(Json(json!(scope.one()?.store.unarchive(&who, &id)?)))
}
async fn queue(Extension(scope): In) -> Res<Json<Value>> {
    Ok(Json(json!({ "now": crate::util::now(), "cards": scope.one()?.store.queue()? })))
}
async fn take(Extension(scope): In, Extension(who): Extension<Actor>, Extension(sees): E, Input(b): Input) -> Res<Json<Value>> {
    let s = scope.one()?;
    if !b["id"].is_null() && !b["id"].is_string() {
        return Err(Fail(422, "bad_field", "The id has to be text.".into()));
    }
    let id = b["id"].as_str();
    if let Some(id) = id {
        reach(s, &sees, id)?;
    }
    Ok(Json(json!({ "card": s.store.take(&who, id, &b["step"])? })))
}
async fn rules(Extension(scope): In) -> Res<Json<Value>> {
    Ok(Json(scope.one()?.store.rules()?.json()))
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
    let (Some(id), Some(space)) = (b["id"].as_str(), b["space"].as_str()) else { return Err(Fail(422, "bad_field", "Send { \"id\": project, \"space\": space }.".into())) };
    a.t3.send_project(id, space)?;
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
    if who == Actor::You {
        return Err(no_key());
    }
    Ok(match mcp::answer(&a, scope.one()?, &who, &sees, &m) {
        Some(v) => Json(v).into_response(),
        None => StatusCode::ACCEPTED.into_response(),
    })
}

/// Changes with the list of spaces. The page sends back the one it read, so a new name that came while it was not listening is not lost.
fn mark(rows: &[Row]) -> String {
    let all: Vec<_> = rows.iter().map(|r| (&r.id, &r.name)).collect();
    crate::util::sha(&json!(all).to_string())[..12].into()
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
    if a.lines.fetch_add(1, Ordering::Relaxed) >= LINES {
        a.lines.fetch_sub(1, Ordering::Relaxed);
        return Err(Fail(429, "too_many_tabs", "Too many boards are open. Close one of them.".into()));
    }
    let line = Line(a.clone());
    let mut changes = a.spaces.changes.subscribe();
    let mut changed = *changes.borrow_and_update() != scope.version;
    if let Some(read) = q.get("list").filter(|_| scope.all) {
        changed |= *read != mark(&a.spaces.list()?);
    }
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
        for (n, l) in missed.into_iter().enumerate() {
            for m in l {
                at[n] = m.body["seq"].as_i64().unwrap_or(at[n]);
                if sees.t3 || !m.t3 {
                    yield Ok(change(&at, n, m.body));
                }
            }
        }
        let mut check = tokio::time::interval(Duration::from_secs(20));
        loop {
            tokio::select! {
                // Whoever lost access with the board open stops receiving.
                _ = check.tick() => if a.caller(&h).is_err() { return },
                // The page of the person shows the spaces themselves.
                r = changes.changed(), if all => { if r.is_ok() { yield reload() } return },
                m = news.recv() => match m {
                    Some((n, Ok(m))) => {
                        let s = m.body["seq"].as_i64().unwrap_or(0);
                        if s > at[n] {
                            at[n] = s;
                            if sees.t3 || !m.t3 {
                                yield Ok(change(&at, n, m.body));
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
async fn enter_page() -> Response {
    let page = asset("enter.html").unwrap_or_else(|| ENTER.as_bytes().to_vec());
    ([(header::CONTENT_TYPE, "text/html; charset=utf-8"), (header::CACHE_CONTROL, "no-cache")], page).into_response()
}
fn from_form(b: &[u8]) -> Option<String> {
    let v = std::str::from_utf8(b).ok()?.split('&').find_map(|p| p.strip_prefix("key="))?;
    // Our keys only have unreserved characters, so there is nothing to decode.
    Some(v.to_string())
}
async fn enter(State(a): S, h: HeaderMap, body: axum::body::Bytes) -> Response {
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
/// Signs out: every session that was sent ends here, so a copy of the cookie is worth nothing.
async fn leave(State(a): S, h: HeaderMap) -> Res<Response> {
    for s in cookies(&h) {
        a.access.leave(s)?;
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
    let arriving = m == Method::GET && ["/", "/enter", "/t3/callback"].contains(&path) && head(h, "sec-fetch-mode") == Some("navigate") && head(h, "sec-fetch-dest") == Some("document");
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
/// What only the person changes: the rules, the archive, and what others wrote.
fn persons(path: &str) -> bool {
    ["/api/rules", "/api/archive"].contains(&path) || path.starts_with("/api/cards/") && (path.ends_with("/archive") || path.contains("/comments/"))
}
async fn guard(State(a): S, mut req: Request<Body>, next: Next) -> Response {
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
    let open = OPEN.contains(&path.as_str());
    // Nobody writes there, and waiting for what a visitor without the key sends would hold a place of the board.
    if open && writes && path != "/enter" {
        return no_method().await.into_response();
    }
    if !open && !returning {
        let board = path.starts_with("/api/") || path == "/mcp";
        let asked = Query::<HashMap<String, String>>::try_from_uri(req.uri()).map(|q| q.0.get("space").cloned());
        // Before anything else a route could say: what a key hears about a space of others is always the same.
        let scope = |sees: &Sees| if board { a.scope(sees, asked.map_err(|_| no_space())?.as_deref()).map(Some) } else { Ok(None) };
        match a.caller(h).and_then(|(who, sees)| scope(&sees).map(|s| (who, sees, s))) {
            Ok((Actor::Agent(_), ..)) if path.starts_with("/api/t3") || path.starts_with("/api/doors") || ["/api/demo", "/api/leave"].contains(&path.as_str()) || (writes && persons(&path)) => {
                return Fail(403, "person_only", "Only the person can do this, on the board.".into()).into_response()
            }
            Ok((who, sees, scope)) => {
                req.extensions_mut().insert(who);
                req.extensions_mut().insert(sees);
                if let Some(s) = scope {
                    req.extensions_mut().insert(s);
                }
            }
            Err(_) if a.locked && path == "/" && m == Method::GET => return (StatusCode::SEE_OTHER, [(header::LOCATION, "/enter")]).into_response(),
            Err(e) => return e.into_response(),
        }
    }
    let busy = || Fail(503, "busy", "Too many requests at once. Try again.".into()).into_response();
    let (places, most, patience) = if writes && path == "/enter" { (&a.entries, ENTRY, ENTRY_WAIT) } else { (&a.slots, BODY, BODY_WAIT) };
    let Ok(Ok(_slot)) = tokio::time::timeout(Duration::from_secs(5), places.acquire()).await else { return busy() };
    let (parts, body) = req.into_parts();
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
        .route("/api/t3/projects", get(t3_projects).post(t3_send_project))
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
