//! A board on a free port, a raw HTTP client that sends exactly what it is told, and a made-up T3 Code.
#![allow(dead_code)]
pub mod provider;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Form, Json, Router};
use boardlings::{
    access::Access,
    client::{Origin, Who},
    http, net, paths,
    people::Opened,
    spaces::Spaces,
    store::Store,
    t3, util,
};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::future::Future;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

pub struct Temp(pub PathBuf);
impl Temp {
    pub fn new() -> Self {
        let d = std::env::temp_dir().join(format!("boardlings-test-{}", util::new_id()));
        std::fs::create_dir_all(&d).unwrap();
        Self(d)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub struct Reply {
    pub status: u16,
    pub head: String,
    pub body: String,
}
impl Reply {
    pub fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or(Value::Null)
    }
    pub fn header(&self, k: &str) -> Option<&str> {
        self.head.lines().filter_map(|l| l.split_once(": ")).find(|x| x.0.eq_ignore_ascii_case(k)).map(|x| x.1)
    }
}
/// Sends the request as written: no header is added but `Host`, `Connection` and the length.
pub async fn raw(port: u16, method: &str, path: &str, headers: &[(&str, &str)], body: Option<&str>) -> Reply {
    let mut s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let mut r = format!("{method} {path} HTTP/1.1\r\nConnection: close\r\n");
    if !headers.iter().any(|h| h.0.eq_ignore_ascii_case("host")) {
        r += &format!("Host: 127.0.0.1:{port}\r\n");
    }
    for (k, v) in headers.iter().filter(|h| !h.1.is_empty()) {
        r += &format!("{k}: {v}\r\n");
    }
    if let Some(b) = body {
        r += &format!("Content-Length: {}\r\n", b.len());
    }
    s.write_all(format!("{r}\r\n{}", body.unwrap_or("")).as_bytes()).await.unwrap();
    let mut out = vec![];
    // The server may answer and hang up before reading a body it refuses.
    let _ = tokio::time::timeout(Duration::from_secs(20), s.read_to_end(&mut out)).await.expect("no answer");
    let t = String::from_utf8_lossy(&out).into_owned();
    let (head, body) = t.split_once("\r\n\r\n").unwrap_or((&t, ""));
    let status = head.split(' ').nth(1).and_then(|s| s.parse().ok()).unwrap_or(0);
    let body = if head.to_lowercase().contains("transfer-encoding: chunked") { unchunk(body) } else { body.to_string() };
    Reply { status, head: head.to_string(), body }
}
fn unchunk(mut b: &str) -> String {
    let mut out = String::new();
    while let Some((n, rest)) = b.split_once("\r\n") {
        let n = usize::from_str_radix(n, 16).unwrap_or(0);
        if n == 0 {
            break;
        }
        out += &rest[..n];
        b = &rest[n + 2..];
    }
    out
}

/// The ports that answer as another user of this computer: a test cannot become one.
pub static STRANGERS: Mutex<BTreeSet<u16>> = Mutex::new(BTreeSet::new());
/// The ports whose owner cannot be told in time, as with a T3 Code that is slow to take the connection.
pub static SLOW: Mutex<BTreeSet<u16>> = Mutex::new(BTreeSet::new());
/// The ports where telling who answers takes this long, as on a busy macOS.
pub static LATE: Mutex<BTreeMap<u16, Duration>> = Mutex::new(BTreeMap::new());
fn owner(_: SocketAddr, theirs: SocketAddr) -> Pin<Box<dyn Future<Output = Who> + Send>> {
    let on = |l: &Mutex<BTreeSet<u16>>| l.lock().unwrap().contains(&theirs.port());
    let who = if on(&STRANGERS) {
        Who::Stranger
    } else if on(&SLOW) {
        Who::Unproven
    } else {
        Who::Ours
    };
    let late = LATE.lock().unwrap().get(&theirs.port()).copied().unwrap_or_default();
    Box::pin(async move {
        tokio::time::sleep(late).await;
        who
    })
}

pub struct Board {
    pub port: u16,
    pub app: Arc<http::App>,
    pub dir: Arc<Temp>,
}
/// Somebody who is in, without the way through a provider.
pub fn open_session(a: &Access, email: &str) -> String {
    match a.open_session(email, "https://made-up.example", email, None).unwrap() {
        Opened::In(s) => s,
        no => panic!("{email}: {no:?}"),
    }
}

#[derive(Default)]
pub struct Setup {
    pub t3: Option<u16>,
    /// Stands in for the `t3` program.
    pub cli: Option<PathBuf>,
    /// Time between two readings of T3 Code, in milliseconds.
    pub every: Option<u64>,
    /// Time between two looks for a T3 Code that is not connected, in milliseconds.
    pub look_again: Option<u64>,
    /// Time between two readings of each linked machine, in milliseconds.
    pub machines: Option<u64>,
    /// The longest rest between two readings, in milliseconds.
    pub slowest: Option<u64>,
    pub demo: bool,
    pub host: Option<&'static str>,
    pub public: Option<&'static str>,
    pub background: bool,
    /// People enter with an account of this made-up provider.
    pub provider: Option<provider::Provider>,
    pub spare_key: bool,
}
pub async fn board(s: Setup) -> Board {
    board_in(Arc::new(Temp::new()), s).await
}
pub async fn board_in(dir: Arc<Temp>, s: Setup) -> Board {
    let l = net::listen("127.0.0.1:0".parse().unwrap()).unwrap();
    let port = l.local_addr().unwrap().port();
    let file = dir.0.join(paths::DATABASE);
    if !s.demo {
        Store::open(Some(&file)).unwrap().set("demo", "off").unwrap();
    }
    let token = dir.0.join(paths::TOKEN);
    let access = Arc::new(Access::open(Some(&file)).unwrap());
    let spaces = Arc::new(Spaces::open(Some(dir.0.clone()), access.clone(), false, t3::stored(&token).is_some()).unwrap());
    let candidates = s.t3.iter().map(|p| Origin::parse(&format!("http://127.0.0.1:{p}")).unwrap()).collect();
    let config = t3::Config {
        token: Some(token),
        candidates,
        cli: s.cli,
        port,
        every: Duration::from_millis(s.every.unwrap_or(40)),
        look_again: Duration::from_millis(s.look_again.unwrap_or(30_000)),
        machines: Duration::from_millis(s.machines.unwrap_or(40)),
        // On a computer in a hurry one reading may take a second, and the rest after it is ten times that.
        slowest: Duration::from_millis(s.slowest.unwrap_or(1000)),
        public: s.public.map(|p| http::public_host(p).unwrap()),
        owner,
    };
    let link = Arc::new(t3::T3::new(config, spaces.clone(), access.clone()).unwrap());
    let hosts = http::Hosts { port, extra: s.host.map(String::from), public: s.public.map(|p| http::public_host(p).unwrap()) };
    let app = http::App::new(spaces, access, link, hosts, s.host.is_some() || s.public.is_some());
    let app = Arc::new(match &s.provider {
        Some(p) => app.with_sign_in(provider::door(p), s.spare_key).unwrap(),
        None => app,
    });
    tokio::spawn(net::serve(l, http::routes(app.clone()), Duration::from_secs(5)));
    if s.background {
        http::background(&app);
    }
    Board { port, app, dir }
}
impl Board {
    pub async fn get(&self, path: &str) -> Reply {
        raw(self.port, "GET", path, &[], None).await
    }
    /// A write the way the page does it.
    pub async fn send(&self, method: &str, path: &str, body: Value) -> Reply {
        let b = body.to_string();
        raw(self.port, method, path, &[("X-Boardlings", "1"), ("Content-Type", "application/json")], Some(&b)).await
    }
    pub async fn with_key(&self, key: &str, method: &str, path: &str, body: Value) -> Reply {
        let (a, b) = (format!("Bearer {key}"), body.to_string());
        raw(self.port, method, path, &[("Authorization", &a), ("Content-Type", "application/json")], Some(&b)).await
    }
    pub async fn state(&self) -> Value {
        self.get("/api/board").await.json()
    }
    /// Waits for the board to look a certain way.
    pub async fn until(&self, what: &str, f: impl Fn(&Value) -> bool) -> Value {
        let t = Instant::now();
        loop {
            let b = self.state().await;
            if f(&b) {
                return b;
            }
            assert!(t.elapsed() < Duration::from_secs(10), "never happened: {what}\n{b:#}");
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
    }
}
pub fn find<'a>(b: &'a Value, id: &str) -> &'a Value {
    b["cards"].as_array().unwrap().iter().find(|c| c["id"] == id).unwrap_or(&Value::Null)
}

/// An open `/api/live`.
pub struct Live(TcpStream, String);
impl Live {
    pub async fn open(port: u16, path: &str, headers: &str) -> Self {
        Self::open_as(port, path, &format!("Host: 127.0.0.1:{port}\r\n{headers}")).await
    }
    /// With the `Host` among the headers.
    pub async fn open_as(port: u16, path: &str, headers: &str) -> Self {
        let mut s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        s.write_all(format!("GET {path} HTTP/1.1\r\n{headers}\r\n").as_bytes()).await.unwrap();
        let mut l = Self(s, String::new());
        l.until("hello").await;
        l
    }
    /// Panics if the server ends the line right away.
    pub async fn stays(&mut self) {
        let mut b = [0; 4096];
        if let Ok(n) = tokio::time::timeout(Duration::from_millis(50), self.0.read(&mut b)).await {
            self.1 += &String::from_utf8_lossy(&b[..n.unwrap()]);
        }
        assert!(!self.1.contains("event: reload") && !self.1.ends_with("0\r\n\r\n"), "the line did not stay open\n{}", self.1);
    }
    /// Reads until the server ends the line, with an empty chunk, and returns all of it.
    pub async fn rest(mut self) -> String {
        let t = Instant::now();
        while !self.1.ends_with("\r\n0\r\n\r\n") {
            let mut b = [0; 4096];
            let n = tokio::time::timeout(Duration::from_secs(10).saturating_sub(t.elapsed()), self.0.read(&mut b)).await.unwrap_or_else(|_| panic!("the line stayed open\n{}", self.1)).unwrap();
            assert!(n > 0, "cut without an end\n{}", self.1);
            self.1 += &String::from_utf8_lossy(&b[..n]);
        }
        self.1
    }
    /// Reads until the event with `mark` is complete, and returns everything up to its end.
    pub async fn until(&mut self, mark: &str) -> String {
        let t = Instant::now();
        loop {
            if let Some(end) = self.1.find(mark).and_then(|at| self.1[at..].find("\n\n").map(|n| at + n + 2)) {
                let rest = self.1.split_off(end);
                return std::mem::replace(&mut self.1, rest);
            }
            let mut b = [0; 4096];
            let n = tokio::time::timeout(Duration::from_secs(10).saturating_sub(t.elapsed()), self.0.read(&mut b)).await.unwrap_or_else(|_| panic!("never came: {mark}\n{}", self.1)).unwrap();
            assert!(n > 0, "the line closed before {mark}\n{}", self.1);
            self.1 += &String::from_utf8_lossy(&b[..n]);
        }
    }
}

// ---- the made-up T3 Code ----
pub const TOKEN: &str = "made-up.token-only-for-tests";
/// What T3 Code always says next to the linked machines, whatever they are.
const NOT_LISTED: &str = "This machine, \"Workshop\", is left out: you are already running on it. Any other machine not listed is not linked yet: call t3_environment_link with a hint from the user's words.";
/// Another machine, linked to the made-up T3 Code.
#[derive(Default, Clone)]
pub struct Far {
    pub threads: Vec<Value>,
    pub projects: Vec<Value>,
    pub down: bool,
    /// How long it takes to answer.
    pub slow: Duration,
    /// Answers with this instead.
    pub odd: Option<Value>,
}
#[derive(Default)]
pub struct Fake {
    /// The machine it runs at. `None`: a version that does not know other machines.
    pub me: Option<String>,
    /// What it says about the linked machines. Not every one of them has to answer.
    pub links: Vec<Value>,
    pub links_fail: bool,
    /// How long it takes to say which machines are linked.
    pub links_slow: Duration,
    pub far: HashMap<String, Far>,
    /// Sends whoever brings a token, a code or a secret to this place.
    pub redirect: Option<String>,
    /// The authorization headers and the bodies that came to doors nobody should have used.
    pub leaked: Vec<String>,
    pub threads: Vec<Value>,
    /// How long it takes to answer about its own machine.
    pub slow: Duration,
    /// How long it takes to say where its doors are.
    pub slow_doors: Duration,
    /// The questions that found it slow.
    pub waiting: usize,
    pub scope: String,
    pub down: bool,
    /// Requests that arrived, whatever the answer.
    pub asked: usize,
    /// Closes the connection after each answer.
    pub hang_up: bool,
    /// Says 401 to a token that is still good, as a program that took the port would.
    pub deny: bool,
    pub garbage: bool,
    /// Refuses `includeSubagents` and `limit`, as an older version would.
    pub old: bool,
    pub event_stream: bool,
    pub page: usize,
    pub tokens: Vec<String>,
    pub revoked: Vec<String>,
    pub codes: HashMap<String, (String, String)>,
    pub sessions: usize,
    open: HashSet<String>,
    pub forget_session: bool,
    pub calls: Vec<String>,
    pub registered: Vec<Value>,
    pub refuse_revoke: bool,
    pub issuer: Option<String>,
    /// What it says about some of its doors, instead of the truth.
    pub doors: Value,
}
#[derive(Clone)]
pub struct T3Code {
    pub port: u16,
    /// The address the person would paste.
    pub origin: String,
    pub on: Arc<Mutex<Fake>>,
}
type F = State<T3Code>;
pub async fn t3_code() -> T3Code {
    let l = net::listen("127.0.0.1:0".parse().unwrap()).unwrap();
    let port = l.local_addr().unwrap().port();
    let (f, r) = made_up(port, format!("http://127.0.0.1:{port}"));
    tokio::spawn(net::serve(l, r, Duration::from_secs(5)));
    f
}
/// The made-up T3 Code and its doors, for whoever serves it at `origin`.
pub fn made_up(port: u16, origin: String) -> (T3Code, Router) {
    let on = Fake { me: Some("near".into()), scope: t3::SCOPE.into(), page: 100, ..Default::default() };
    let f = T3Code { port, origin, on: Arc::new(Mutex::new(on)) };
    let r = Router::new()
        .route("/.well-known/oauth-protected-resource", get(|State(f): F| async move { Json(f.lie(json!({ "resource": format!("{}/mcp", f.origin), "resource_name": "T3 Code", "extra": 1 }))) }))
        .route(
            "/.well-known/oauth-authorization-server",
            get(|State(f): F| async move {
                let o = f.on.lock().unwrap().issuer.clone().unwrap_or(f.origin.clone());
                Json(f.lie(json!({ "issuer": f.origin, "authorization_endpoint": format!("{o}/oauth/authorize"), "token_endpoint": format!("{o}/oauth/token"), "registration_endpoint": format!("{o}/oauth/register"),
                    "revocation_endpoint": format!("{o}/oauth/revoke"), "code_challenge_methods_supported": ["S256"] })))
            }),
        )
        .route(
            "/oauth/register",
            post(|State(f): F, Json(b): Json<Value>| async move {
                f.on.lock().unwrap().registered.push(b);
                (StatusCode::CREATED, Json(json!({ "client_id": "client-1" })))
            }),
        )
        .route("/oauth/token", post(token))
        .route(
            "/oauth/revoke",
            post(|State(f): F, Form(b): Form<HashMap<String, String>>| async move {
                let mut f = f.on.lock().unwrap();
                if f.refuse_revoke {
                    return StatusCode::INTERNAL_SERVER_ERROR;
                }
                f.tokens.retain(|t| *t != b["token"]);
                f.revoked.push(b["token"].clone());
                StatusCode::OK
            }),
        )
        .route("/mcp", post(tools))
        // Where a redirection leads. Nobody follows it.
        .route(
            "/elsewhere",
            axum::routing::any(|State(f): F, h: HeaderMap, body: String| async move {
                f.set(|f| f.leaked.push(format!("{h:?} {body}")));
                StatusCode::OK
            }),
        )
        .layer(axum::middleware::from_fn_with_state(f.clone(), |State(f): F, r: axum::extract::Request, next: axum::middleware::Next| async move {
            let wait = f.on.lock().unwrap().slow_doors;
            if r.uri().path().starts_with("/.well-known/") {
                tokio::time::sleep(wait).await;
            }
            let (down, hang_up, to) = {
                let mut f = f.on.lock().unwrap();
                f.asked += 1;
                let doors = ["/mcp", "/oauth/token", "/oauth/revoke", "/oauth/register"];
                (f.down, f.hang_up, f.redirect.clone().filter(|_| doors.contains(&r.uri().path())))
            };
            let mut r = if let Some(to) = to {
                (StatusCode::TEMPORARY_REDIRECT, [("location", to)]).into_response()
            } else if down {
                StatusCode::BAD_GATEWAY.into_response()
            } else {
                next.run(r).await
            };
            if hang_up {
                r.headers_mut().insert("connection", "close".parse().unwrap());
            }
            r
        }))
        .with_state(f.clone());
    (f, r)
}
async fn token(State(f): F, Form(b): Form<HashMap<String, String>>) -> Response {
    let mut f = f.on.lock().unwrap();
    let Some((challenge, redirect)) = f.codes.remove(&b["code"]) else { return (StatusCode::BAD_REQUEST, "no code").into_response() };
    if util::sha_b64(&b["code_verifier"]) != challenge || redirect != b["redirect_uri"] || b["grant_type"] != "authorization_code" || b["client_id"] != "client-1" {
        return (StatusCode::BAD_REQUEST, "no match").into_response();
    }
    f.tokens.push(TOKEN.into());
    Json(json!({ "access_token": TOKEN, "token_type": "Bearer", "expires_in": 2592000, "scope": f.scope })).into_response()
}
async fn tools(State(f): F, h: HeaderMap, Json(m): Json<Value>) -> Response {
    let args = m["params"]["arguments"].clone();
    let machine = args["environmentId"].as_str().map(String::from);
    let slow = {
        let mut f = f.on.lock().unwrap();
        let slow = machine.as_ref().map_or(f.slow, |m| f.far.get(m).map_or(Duration::ZERO, |m| m.slow));
        f.waiting += usize::from(slow > Duration::ZERO);
        if m["params"]["name"] == "t3_environment_links" {
            slow + f.links_slow
        } else {
            slow
        }
    };
    tokio::time::sleep(slow).await;
    let mut f = f.on.lock().unwrap();
    let bearer = h.get("authorization").and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer ")).unwrap_or("").to_string();
    if f.deny || !f.tokens.contains(&bearer) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if f.garbage {
        return "<html>not what you expected</html>".into_response();
    }
    let session = h.get("mcp-session-id").and_then(|v| v.to_str().ok()).map(String::from);
    if m["method"] == "initialize" {
        f.sessions += 1;
        f.forget_session = false;
        let id = format!("session-{}", f.sessions);
        f.open.insert(id.clone());
        return ([("mcp-session-id", id)], Json(json!({ "jsonrpc": "2.0", "id": m["id"], "result": { "protocolVersion": "2025-06-18", "capabilities": {} } }))).into_response();
    }
    if f.forget_session {
        f.open.clear();
    }
    if !session.is_some_and(|s| f.open.contains(&s)) {
        return (StatusCode::BAD_REQUEST, Json(json!({ "jsonrpc": "2.0", "id": m["id"], "error": { "code": -32600, "message": "no session" } }))).into_response();
    }
    if m.get("id").is_none() {
        return StatusCode::ACCEPTED.into_response();
    }
    if m["method"] == "tools/list" {
        // In two pages, as the protocol allows.
        let more = m["params"]["cursor"].is_null();
        let tool = if more {
            "t3_thread_list"
        } else if f.me.is_some() {
            "t3_environment_links"
        } else {
            "t3_project_list"
        };
        return Json(json!({ "jsonrpc": "2.0", "id": m["id"], "result": { "tools": [{ "name": tool }], "nextCursor": more.then_some("2") } })).into_response();
    }
    let name = m["params"]["name"].as_str().unwrap_or("").to_string();
    let bad = |text: &str| Json(json!({ "jsonrpc": "2.0", "id": m["id"], "result": { "content": [{ "type": "text", "text": text }], "isError": true } })).into_response();
    f.calls.push(name.clone());
    if f.old && (args.get("includeSubagents").is_some() || args.get("limit").is_some()) {
        return Json(json!({ "jsonrpc": "2.0", "id": m["id"], "error": { "code": -32602, "message": "Unknown argument" } })).into_response();
    }
    let far = match &machine {
        None => None,
        Some(id) => match f.far.get(id) {
            Some(m) if !m.down => Some(m.clone()),
            _ => return bad("This machine does not answer."),
        },
    };
    if let Some(odd) = far.as_ref().and_then(|m| m.odd.clone()) {
        return Json(json!({ "jsonrpc": "2.0", "id": m["id"], "result": { "content": [], "structuredContent": odd, "isError": false } })).into_response();
    }
    let data = match name.as_str() {
        "t3_thread_list" => {
            assert_eq!(args["allProjects"], true);
            let threads = far.map_or_else(|| f.threads.clone(), |m| m.threads);
            let at = args["cursor"].as_u64().unwrap_or(0) as usize;
            let rows: Vec<Value> = threads.iter().skip(at).take(f.page).cloned().collect();
            let next = (at + rows.len() < threads.len()).then_some(at + rows.len());
            json!({ "projectId": null, "currentThreadId": null, "threads": rows, "nextCursor": next, "total": threads.len() })
        }
        "t3_project_list" => {
            let here = || vec![json!({ "id": "p1", "title": "corner-shop", "workspaceRoot": "/made/up/path" }), json!({ "id": "p2", "title": "side-garden" })];
            json!({ "projects": far.map_or_else(here, |m| m.projects), "nextCursor": null })
        }
        "t3_environment_links" if f.links_fail => return bad("Try again later."),
        "t3_environment_links" if f.me.is_some() => {
            assert_eq!(args, json!({}));
            let mut links = f.links.clone();
            for l in links.iter_mut().filter(|l| l["environmentId"].as_str().and_then(|id| f.far.get(id)).is_some_and(|m| m.down)) {
                (l["status"], l["lastError"]) = (json!("unreachable"), json!("It did not answer."));
            }
            json!({ "environmentId": f.me, "links": links, "notListed": NOT_LISTED })
        }
        "t3_environment_links" => return bad("There is no such tool."),
        _ => panic!("Boardlings called {name}"),
    };
    let r = json!({ "jsonrpc": "2.0", "id": m["id"], "result": { "content": [{ "type": "text", "text": data.to_string() }], "structuredContent": data, "isError": false } });
    if f.event_stream {
        return ([("content-type", "text/event-stream")], format!("event: message\ndata: {r}\n\n")).into_response();
    }
    Json(r).into_response()
}
impl T3Code {
    fn lie(&self, mut v: Value) -> Value {
        let doors = self.on.lock().unwrap().doors.as_object().cloned().unwrap_or_default();
        for (k, d) in doors {
            if v.get(&k).is_some() {
                v[k] = d;
            }
        }
        v
    }
    pub fn set(&self, f: impl FnOnce(&mut Fake)) {
        f(&mut self.on.lock().unwrap())
    }
    /// Links a machine, or changes it.
    pub fn far(&self, id: &str, label: &str, m: Far) {
        self.set(|f| {
            f.links.retain(|l| l["environmentId"] != id);
            f.links.push(link(id, label));
            f.far.insert(id.into(), m);
        });
    }
    pub fn at(&self, id: &str, change: impl FnOnce(&mut Far)) {
        self.set(|f| change(f.far.get_mut(id).unwrap()));
    }
    /// The person approves: the address T3 Code would send the browser to.
    pub fn approve(&self, url: &str) -> String {
        let q = query(url);
        assert_eq!(q["code_challenge_method"], "S256");
        assert_eq!(q["response_type"], "code");
        assert_eq!(q["scope"], t3::SCOPE);
        let code = util::random(12);
        self.on.lock().unwrap().codes.insert(code.clone(), (q["code_challenge"].clone(), q["redirect_uri"].clone()));
        let path = q["redirect_uri"].split_once("/t3/").unwrap().1;
        format!("/t3/{path}?code={code}&state={}&iss={}", q["state"], util::encode(&self.origin))
    }
}
/// A linked machine as T3 Code lists it.
pub fn link(id: &str, label: &str) -> Value {
    json!({ "environmentId": id, "label": label, "status": "reachable", "access": "read-only", "expiresAt": util::iso(util::now_s() + 30 * 86400), "lastError": null, "somethingNew": 1 })
}
pub fn query(url: &str) -> HashMap<String, String> {
    let u: axum::http::Uri = url.parse().unwrap();
    Query::<HashMap<String, String>>::try_from_uri(&u).unwrap().0
}
/// A conversation as T3 Code lists it, with fields Boardlings does not know.
pub fn thread(id: &str, status: &str, more: Value) -> Value {
    let mut t = json!({ "threadId": id, "projectId": "p1", "title": format!("Thread {id}"), "link": format!("http://127.0.0.1:3773/t/{id}"), "status": status, "providerInstanceId": "codex", "model": "model-x",
        "createdBy": "user", "creationSource": "web", "latestRunId": null, "runtimeMode": "full-access", "interactionMode": "default", "snoozed": false, "snoozedUntil": null, "itemCount": 1, "settled": false, "settledAt": null, "pendingBackgroundTasks": [], "waitingForInput": false, "parentThreadId": null, "relationshipToParent": null, "linkedPullRequest": null, "pullRequests": [],
        "createdAt": util::iso(util::now_s() - 60), "updatedAt": util::iso(util::now_s()), "somethingNew": { "deep": [1] } });
    t.as_object_mut().unwrap().extend(more.as_object().cloned().unwrap_or_default());
    t
}
/// A board connected to a made-up T3 Code, through the whole sign-in.
pub async fn connected(f: &T3Code) -> Board {
    connected_with(f, Setup::default()).await
}
pub async fn connected_with(f: &T3Code, s: Setup) -> Board {
    let b = board(Setup { t3: Some(f.port), background: true, ..s }).await;
    connect(&b, f).await;
    b
}
pub async fn connect(b: &Board, f: &T3Code) {
    let r = b.send("POST", "/api/t3/connect", json!({})).await;
    assert_eq!(r.status, 200, "{}", r.body);
    let back = f.approve(r.json()["url"].as_str().unwrap());
    let r = b.get(&back).await;
    assert_eq!(r.status, 200, "{}", r.body);
    b.until("connected", |b| b["t3"]["state"] == "connected").await;
}
