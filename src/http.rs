//! The doors: page, API, live events, T3 Code sign-in and MCP. Every request passes `guard` first.
use crate::access::{Access, SESSION_DAYS};
use crate::demo::Demo;
use crate::mcp;
use crate::said;
use crate::store::{Actor, Fail, Res, Source, Store};
use crate::t3::T3;
use crate::util::lock;
use axum::body::Body;
use axum::extract::{Extension, Path, Query, State};
use axum::http::{header, HeaderMap, HeaderValue, Method, Request, StatusCode, Uri};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use include_dir::{include_dir, Dir};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::convert::Infallible;
use std::net::IpAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::{broadcast::error::RecvError, Semaphore};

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
    pub store: Arc<Store>,
    pub access: Access,
    pub t3: Arc<T3>,
    pub demo: Arc<Demo>,
    pub hosts: Hosts,
    /// `--host`, `--public-url` or `--require-key` was used: everything but `OPEN` needs the access key.
    pub locked: bool,
    lines: AtomicUsize,
    slots: Semaphore,
    entries: Semaphore,
    wrong: Mutex<Vec<Instant>>,
}
impl App {
    pub fn new(store: Arc<Store>, access: Access, t3: Arc<T3>, demo: Arc<Demo>, hosts: Hosts, locked: bool) -> Self {
        Self { store, access, t3, demo, hosts, locked, lines: AtomicUsize::new(0), slots: Semaphore::new(REQUESTS), entries: Semaphore::new(ENTRIES), wrong: Default::default() }
    }
    pub fn board(&self, sees: Sees) -> Res<Value> {
        let mut b = self.store.view(sees.t3)?;
        b["demo"] = json!(self.demo.on());
        b["locked"] = json!(self.locked);
        b["t3"] = if sees.t3 { json!(self.t3.status()) } else { Value::Null };
        Ok(b)
    }
    /// To a key that does not see T3 Code, its cards are as good as missing.
    pub fn reach(&self, sees: Sees, id: &str) -> Res<()> {
        if !sees.t3 && self.store.card(id)?.source == Source::T3 {
            return Err(Fail(404, "not_found", "This card does not exist.".into()));
        }
        Ok(())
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
                Some((name, t3)) => Ok((Actor::Agent(name), Sees { t3 })),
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
        Ok((Actor::You, Sees { t3: true }))
    }
}
/// What the caller may look at. The person sees everything.
#[derive(Clone, Copy)]
pub struct Sees {
    pub t3: bool,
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
async fn board(State(a): S, Extension(sees): E) -> Res<Json<Value>> {
    a.board(sees).map(Json)
}
async fn create(State(a): S, Extension(who): Extension<Actor>, Input(b): Input) -> Res<Response> {
    Ok((StatusCode::CREATED, Json(a.store.create(&who, &b)?)).into_response())
}
async fn edit(State(a): S, Extension(sees): E, Path(id): Path<String>, Input(b): Input) -> Res<Response> {
    a.reach(sees, &id)?;
    Ok(Json(a.store.edit(&id, &b)?).into_response())
}
async fn remove(State(a): S, Extension(who): Extension<Actor>, Extension(sees): E, Path(id): Path<String>) -> Res<Json<Value>> {
    a.reach(sees, &id)?;
    a.store.delete(&who, &id)?;
    Ok(Json(json!({ "ok": true })))
}
async fn work(State(a): S, Extension(who): Extension<Actor>, Extension(sees): E, Path(id): Path<String>, Input(b): Input) -> Res<Response> {
    a.reach(sees, &id)?;
    Ok(Json(a.store.work(&who, &id, &b["step"])?).into_response())
}
async fn stop_work(State(a): S, Extension(who): Extension<Actor>, Extension(sees): E, Path(id): Path<String>) -> Res<Response> {
    a.reach(sees, &id)?;
    Ok(Json(a.store.stop_work(&who, &id)?).into_response())
}
async fn demo(State(a): S, Input(b): Input) -> Res<Json<Value>> {
    let Some(on) = b["on"].as_bool() else { return Err(Fail(422, "bad_field", "Send { \"on\": true } or { \"on\": false }.".into())) };
    a.demo.set(on)?;
    Ok(Json(json!({ "demo": on })))
}
async fn t3_find(State(a): S, Input(b): Input) -> Res<Response> {
    if !b["origin"].is_null() && !b["origin"].is_string() {
        return Err(Fail(422, "bad_origin", "The origin has to be text.".into()));
    }
    Ok(Json(a.t3.find(b["origin"].as_str()).await?).into_response())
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
    let (status, title, key, text) = match done {
        Ok(Ok(())) => (StatusCode::OK, "Connected", "t3On", said::DONE.to_string()),
        Ok(Err(m)) => (StatusCode::BAD_REQUEST, "Not connected", "t3Off", m),
        Err(_) => (StatusCode::SERVICE_UNAVAILABLE, "Not connected", "t3Off", said::FAILED.into()),
    };
    // `back.js` puts it in the language of the browser.
    let code = said::code(&text).unwrap_or("failed");
    let text = text.replace('&', "&amp;").replace('<', "&lt;");
    let page = format!("<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><title>{title} · Boardlings</title><link rel=\"stylesheet\" href=\"/base.css\"><link rel=\"stylesheet\" href=\"/enter.css\"><script type=\"module\" src=\"/back.js\" blocking=\"render\"></script><main><h1 data-t=\"{key}\">{title}</h1><p data-t=\"t3_{code}\">{text}</p></main></html>");
    (status, [(header::CONTENT_TYPE, "text/html; charset=utf-8"), (header::CACHE_CONTROL, "no-store")], page).into_response()
}
fn no_key() -> Fail {
    Fail(401, "no_key", "MCP needs a key, in the header Authorization: Bearer <key>. Create one with: boardlings key new <name>".into())
}
async fn mcp_door(State(a): S, Extension(who): Extension<Actor>, Extension(sees): E, Input(m): Input) -> Res<Response> {
    if who == Actor::You {
        return Err(no_key());
    }
    Ok(match mcp::answer(&a, &who, sees, &m) {
        Some(v) => Json(v).into_response(),
        None => StatusCode::ACCEPTED.into_response(),
    })
}

async fn live(State(a): S, Extension(sees): E, h: HeaderMap, Query(q): Q) -> Res<Response> {
    if a.lines.fetch_add(1, Ordering::Relaxed) >= LINES {
        a.lines.fetch_sub(1, Ordering::Relaxed);
        return Err(Fail(429, "too_many_tabs", "Too many boards are open. Close one of them.".into()));
    }
    let line = Line(a.clone());
    // Listens before reading what was missed, so nothing falls in between.
    let mut channel = a.store.live.subscribe();
    let from = h.get("last-event-id").and_then(|v| v.to_str().ok()).or(q.get("since").map(String::as_str)).and_then(|s| s.parse::<i64>().ok()).unwrap_or(-1);
    let missed = a.store.since(from)?;
    let change = |v: &Value| Event::default().event("change").id(v["seq"].to_string()).data(v.to_string());
    let stream = async_stream::stream! {
        let _line = line;
        let reload = || Ok::<_, Infallible>(Event::default().event("reload").data("{}"));
        yield Ok(Event::default().retry(Duration::from_secs(1)).comment("hello"));
        let Some(missed) = missed else { yield reload(); return };
        let mut at = from;
        for n in missed {
            at = n.body["seq"].as_i64().unwrap_or(at);
            if sees.t3 || !n.t3 {
                yield Ok(change(&n.body));
            }
        }
        let mut check = tokio::time::interval(Duration::from_secs(20));
        loop {
            tokio::select! {
                // Whoever lost access with the board open stops receiving.
                _ = check.tick() => if a.caller(&h).is_err() { return },
                m = channel.recv() => match m {
                    Ok(n) => {
                        let s = n.body["seq"].as_i64().unwrap_or(0);
                        if s > at {
                            at = s;
                            if sees.t3 || !n.t3 {
                                yield Ok(change(&n.body));
                            }
                        }
                    }
                    Err(RecvError::Lagged(_)) => { yield reload(); return }
                    Err(RecvError::Closed) => return,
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
        // A form cannot send our header, so the one on the entry page has to prove its origin instead.
        let entry_form = path == "/enter" && is_form(h) && h.contains_key(header::ORIGIN);
        if head(h, "x-boardlings") != Some("1") && !entry_form {
            return no("no_header", "Writes need the header X-Boardlings: 1.");
        }
    }
    Ok(())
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
    let writes = ![Method::GET, Method::HEAD].contains(&m);
    // The return of a sign-in comes from T3 Code without our cookie. Its one-time state is what lets it in.
    let returning = !writes && path == "/t3/callback" && Query::<HashMap<String, String>>::try_from_uri(req.uri()).is_ok_and(|q| q.get("state").is_some_and(|s| a.t3.expects(s)));
    let open = OPEN.contains(&path.as_str());
    // Nobody writes there, and waiting for what a visitor without the key sends would hold a place of the board.
    if open && writes && path != "/enter" {
        return no_method().await.into_response();
    }
    if !open && !returning {
        match a.caller(h) {
            Ok((Actor::Agent(_), _)) if path.starts_with("/api/t3") || ["/api/demo", "/api/leave"].contains(&path.as_str()) => return Fail(403, "person_only", "Only the person can do this, on the board.".into()).into_response(),
            Ok((who, sees)) => {
                req.extensions_mut().insert(who);
                req.extensions_mut().insert(sees);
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
    let private = req.uri().path().starts_with("/api/") || req.uri().path() == "/mcp";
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
        .route("/api/demo", post(demo))
        .route("/api/leave", post(leave))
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
/// The work that goes on by itself: the example, T3 Code, and the sweep of silent agents.
pub fn background(a: &Arc<App>) {
    tokio::spawn(a.t3.clone().run());
    let demo = a.demo.clone();
    tokio::spawn(async move {
        let mut n = 0;
        loop {
            tokio::time::sleep(crate::demo::BEAT).await;
            n = if demo.on() { n + 1 } else { 0 };
            if n > 0 {
                if let Err(e) = demo.beat(n - 1) {
                    eprintln!("the example stopped for a moment: {}", e.1);
                }
            }
        }
    });
    let a = a.clone();
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(30)).await;
            let done = a.access.keys().and_then(|k| a.store.sweep(crate::util::now_s(), &k.into_iter().map(|k| k.name).collect::<Vec<_>>()));
            if let Err(e) = done {
                eprintln!("the sweep failed: {}", e.1);
            }
        }
    });
}
/// Counted for `boardlings status`.
pub fn t3_cards(s: &Store) -> i64 {
    s.count(Some(Source::T3)).unwrap_or(0)
}
