//! What another site, a rebound name or someone without the key must not get.
mod common;
use common::*;
use serde_json::json;

const JSON: (&str, &str) = ("Content-Type", "application/json");
const OURS: (&str, &str) = ("X-Boardlings", "1");

#[tokio::test(flavor = "multi_thread")]
async fn only_our_own_name_is_served() {
    let b = board(Setup::default()).await;
    let p = b.port;
    for host in [format!("127.0.0.1:{p}"), format!("localhost:{p}"), format!("LOCALHOST:{p}"), format!("[::1]:{p}")] {
        assert_eq!(raw(p, "GET", "/api/board", &[("Host", &host)], None).await.status, 200, "{host}");
    }
    for host in
        ["127.0.0.1".into(), "127.0.0.1:1".into(), format!("evil.example:{p}"), format!("127.0.0.1.evil.example:{p}"), format!("evil.example#127.0.0.1:{p}"), format!("192.168.0.9:{p}"), format!("0.0.0.0:{p}"), format!("localhost.:{p}")]
    {
        for path in ["/api/board", "/", "/health", "/t3/callback", "/api/live"] {
            let r = raw(p, "GET", path, &[("Host", &host)], None).await;
            assert_eq!((r.status, r.json()["error"].as_str()), (403, Some("bad_host")), "{host} {path}");
        }
    }
    let ok = format!("127.0.0.1:{p}");
    assert_eq!(raw(p, "GET", "/api/board", &[("Host", &ok), ("Host", "evil.example")], None).await.status, 403);
    assert_ne!(raw(p, "GET", &format!("http://evil.example:{p}/api/board"), &[], None).await.status, 200);
}

#[tokio::test(flavor = "multi_thread")]
async fn another_site_cannot_read_or_write() {
    let b = board(Setup::default()).await;
    let (p, own) = (b.port, format!("http://127.0.0.1:{}", b.port));
    // Reading: with an origin, or only with what the browser says about the request.
    for origin in ["https://evil.example", "null", "http://127.0.0.1:1", &format!("http://localhost:{p}"), &format!("https://127.0.0.1:{p}")] {
        for path in ["/api/board", "/api/live?since=0", "/"] {
            let r = raw(p, "GET", path, &[("Origin", origin)], None).await;
            assert_eq!(r.status, 403, "{origin} {path}");
            assert!(!r.head.to_lowercase().contains("access-control-"));
        }
    }
    for site in ["cross-site", "same-site", "odd"] {
        for path in ["/api/board", "/api/live?since=0", "/index.html", "/health"] {
            assert_eq!(raw(p, "GET", path, &[("Sec-Fetch-Site", site), ("Sec-Fetch-Mode", "no-cors")], None).await.status, 403, "{site} {path}");
        }
        // Following a link here is fine. Being put in a frame is not, and the API is never a destination.
        let nav = |dest| [("Sec-Fetch-Site", site), ("Sec-Fetch-Mode", "navigate"), ("Sec-Fetch-Dest", dest)];
        assert_eq!(raw(p, "GET", "/", &nav("document"), None).await.status, 200);
        assert_eq!(raw(p, "GET", "/", &nav("iframe"), None).await.status, 403);
        assert_eq!(raw(p, "GET", "/api/board", &nav("document"), None).await.status, 403);
        assert_eq!(raw(p, "POST", "/", &nav("document"), None).await.status, 403);
    }
    // Writing.
    let card = Some("{\"title\":\"planted\"}");
    for headers in [
        vec![JSON],
        vec![("Content-Type", "text/plain")],
        vec![("Content-Type", "application/x-www-form-urlencoded")],
        vec![OURS, JSON, ("Origin", "https://evil.example")],
        vec![OURS, JSON, ("Origin", "null")],
        vec![OURS, JSON, ("Sec-Fetch-Site", "cross-site")],
        vec![("X-Boardlings", "0"), JSON],
    ] {
        for path in ["/api/cards", "/api/t3/connect", "/api/t3/find", "/api/t3/disconnect", "/api/demo", "/enter"] {
            assert_eq!(raw(p, "POST", path, &headers, card).await.status, 403, "{headers:?} {path}");
        }
        // Without a key nothing happens there. Another site is still told that it is another site.
        let elsewhere = headers.iter().any(|h| ["Origin", "Sec-Fetch-Site"].contains(&h.0));
        assert_eq!(raw(p, "POST", "/mcp", &headers, card).await.status, if elsewhere { 403 } else { 401 }, "{headers:?} /mcp");
    }
    let pre = raw(p, "OPTIONS", "/api/cards", &[("Origin", "https://evil.example"), ("Access-Control-Request-Method", "POST")], None).await;
    assert!(pre.status == 403 && !pre.head.to_lowercase().contains("access-control-"));
    assert_eq!(b.state().await["cards"], json!([]));
    assert_eq!(raw(p, "POST", "/api/cards", &[OURS, JSON, ("Origin", &own), ("Sec-Fetch-Site", "same-origin")], card).await.status, 201);
}

#[tokio::test(flavor = "multi_thread")]
async fn every_answer_carries_the_protective_headers() {
    let b = board(Setup::default()).await;
    for (path, headers) in [("/", vec![]), ("/api/board", vec![]), ("/nothing", vec![]), ("/api/board", vec![("Origin", "https://evil.example")]), ("/t3/callback?state=x", vec![]), ("/enter", vec![])] {
        let r = raw(b.port, "GET", path, &headers, None).await;
        let csp = r.header("content-security-policy").unwrap();
        assert!(csp.starts_with("default-src 'none'") && csp.contains("frame-ancestors 'none'") && csp.contains("script-src 'self'"), "{path}");
        assert!(!csp.contains("unsafe") && !csp.contains("http") && !csp.contains('*'));
        assert_eq!((r.header("x-content-type-options"), r.header("x-frame-options"), r.header("referrer-policy")), (Some("nosniff"), Some("DENY"), Some("no-referrer")), "{path}");
        assert!(r.header("access-control-allow-origin").is_none() && r.header("server").is_none());
        if path.starts_with("/api/") {
            assert_eq!(r.header("cache-control"), Some("no-store"));
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_page_does_not_reach_outside_its_folder() {
    let b = board(Setup::default()).await;
    let r = b.get("/").await;
    assert_eq!((r.status, r.header("content-type")), (200, Some("text/html; charset=utf-8")));
    let tag = r.header("etag").unwrap().to_string();
    assert_eq!(raw(b.port, "GET", "/", &[("If-None-Match", &tag)], None).await.status, 304);
    for p in ["/../Cargo.toml", "/..%2fCargo.toml", "/%2e%2e/Cargo.toml", "//index.html", "/./index.html", "/index.html/", "/board.db", "/t3-token.json"] {
        assert_ne!(b.get(p).await.status, 200, "{p}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn off_loopback_everything_needs_the_key() {
    let b = board(Setup { host: Some("board.example"), ..Default::default() }).await;
    let p = b.port;
    let key = b.app.access.new_access_key().unwrap();
    let host = format!("board.example:{p}");
    let at = |path: &'static str| {
        let host = host.clone();
        async move { raw(p, "GET", path, &[("Host", &host)], None).await }
    };
    // Open, and exactly these. A file that does not exist yet answers 404, never 401.
    for path in ["/enter", "/enter.js", "/enter.css", "/back.js", "/base.css", "/strings.js", "/theme.js", "/favicon.svg", "/health"] {
        assert!([200, 404].contains(&at(path).await.status), "{path}");
    }
    assert_eq!((at("/enter").await.status, at("/health").await.status), (200, 200));
    for path in [
        "/api/board",
        "/api/live?since=0",
        "/index.html",
        "/app.js",
        "/Enter",
        "/ENTER",
        "/enter/",
        "//enter",
        "/enter//",
        "/%65nter",
        "/enter%2f",
        "/enter%00",
        "/enter/../api/board",
        "/enter.JS",
        "/enter.js/",
        "//enter.js",
        "/enter.js%20",
        "/Health",
        "/health/",
        "/enter;x",
        "/t3/callback",
        "/t3/callback?state=made-up&code=x",
    ] {
        assert_eq!(at(path).await.status, 401, "{path}");
    }
    let r = at("/").await;
    assert_eq!((r.status, r.header("location")), (303, Some("/enter")));
    // From this computer too: the rule is about the board, not about who asks.
    assert_eq!(b.get("/api/board").await.status, 401);
    assert_eq!(b.send("POST", "/api/cards", json!({ "title": "a" })).await.status, 401);
    assert_eq!(b.send("POST", "/mcp", json!({ "id": 1, "method": "ping" })).await.status, 401);

    let enter = |k: String, extra: Vec<(&'static str, String)>| {
        let host = host.clone();
        async move {
            let mut h = vec![("Host", host.as_str())];
            h.extend(extra.iter().map(|x| (x.0, x.1.as_str())));
            raw(p, "POST", "/enter", &h, Some(&k)).await
        }
    };
    let good = json!({ "key": key }).to_string();
    let page = || vec![("X-Boardlings", "1".to_string()), ("Content-Type", "application/json".to_string())];
    // The write header and the origin count here as well.
    assert_eq!(enter(good.clone(), vec![("Content-Type", "application/json".into())]).await.status, 403);
    for origin in ["https://evil.example", "null"] {
        let mut h = page();
        h.push(("Origin", origin.into()));
        assert_eq!(enter(good.clone(), h).await.status, 403);
    }
    let form = || ("Content-Type", "application/x-www-form-urlencoded".to_string());
    assert_eq!(enter(format!("key={key}"), vec![form()]).await.status, 403);
    assert_eq!(enter(format!("key={key}"), vec![form(), ("Origin", "https://evil.example".into())]).await.status, 403);
    assert_eq!(enter(format!("key={key}"), vec![form(), ("Origin", format!("http://{host}"))]).await.status, 303);

    let r = enter(good.clone(), page()).await;
    assert_eq!(r.status, 200);
    let cookie = r.header("set-cookie").unwrap();
    assert!(cookie.contains("HttpOnly") && cookie.contains("SameSite=Strict") && cookie.contains("Path=/"));
    let session = cookie.split(';').next().unwrap().to_string();
    assert!(!session.contains(&key));
    assert_eq!(raw(p, "GET", "/api/board", &[("Host", &host), ("Cookie", &session)], None).await.status, 200);
    assert_eq!(raw(p, "GET", "/", &[("Host", &host), ("Cookie", &session)], None).await.status, 200);
    assert_eq!(raw(p, "GET", "/api/board", &[("Host", &host), ("Cookie", &session)], None).await.json()["locked"], true);
    assert_eq!(board(Setup::default()).await.state().await["locked"], false);
    assert_eq!(raw(p, "GET", "/api/board", &[("Host", &host), ("Cookie", "boardlings_session=made-up")], None).await.status, 401);
    // A wrong key is not saved by a good cookie, and an agent's key does not open the entry.
    assert_eq!(raw(p, "GET", "/api/board", &[("Host", &host), ("Cookie", &session), ("Authorization", "Bearer nope")], None).await.status, 401);
    let agent = b.app.access.new_key("builder", false, "main").unwrap();
    assert_eq!(b.with_key(&agent, "GET", "/api/board", json!({})).await.status, 200);

    assert_eq!(enter(json!({ "key": agent }).to_string(), page()).await.status, 401);
    let mut codes = vec![];
    for body in ["{}", "", "[]", "{\"key\":7}", "{\"key\":\"\"}", "{oops"].into_iter().cycle().take(12) {
        codes.push(enter(body.into(), page()).await.status);
    }
    assert_eq!((codes[0], codes[11]), (401, 429), "{codes:?}");
    // Nobody can lock the owner out.
    assert_eq!(enter(good, page()).await.status, 200);
    // A new access key ends the old sessions.
    b.app.access.new_access_key().unwrap();
    assert_eq!(raw(p, "GET", "/api/board", &[("Host", &host), ("Cookie", &session)], None).await.status, 401);
}

#[test]
fn listening_everywhere_accepts_addresses_and_never_names() {
    let h = |extra: &str| boardlings::http::Hosts { port: 4747, extra: Some(extra.into()), public: None };
    assert!(h("0.0.0.0").ours("192.168.0.9:4747") && h("::").ours("[fe80::1]:4747"));
    assert!(!h("0.0.0.0").ours("evil.example:4747") && !h("0.0.0.0").ours("192.168.0.9:80"));
    assert!(h("192.168.0.9").ours("192.168.0.9:4747") && !h("192.168.0.9").ours("192.168.0.10:4747"));
    assert!(h("board.example").ours("Board.Example:4747") && !h("board.example").ours("192.168.0.9:4747"));
}

#[test]
fn keys_are_stored_as_digests() {
    let d = Temp::new();
    let f = d.0.join("board.db");
    let a = boardlings::access::Access::open(Some(&f)).unwrap();
    let (agent, access) = (a.new_key("builder", false, "main").unwrap(), a.new_access_key().unwrap());
    let session = a.enter(&access).unwrap().unwrap();
    let mut raw = String::new();
    for f in ["board.db", "board.db-wal"] {
        raw += &String::from_utf8_lossy(&std::fs::read(d.0.join(f)).unwrap_or_default());
    }
    assert!(raw.contains("builder"));
    for secret in [agent, access, session] {
        assert!(secret.len() >= 43 && !raw.contains(&secret));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn behind_a_proxy_only_its_own_address_counts() {
    let b = board(Setup { public: Some("https://board.example"), ..Default::default() }).await;
    let p = b.port;
    let key = json!({ "key": b.app.access.new_access_key().unwrap() }).to_string();
    let enter = async |host: &str, origin: &str| raw(p, "POST", "/enter", &[("Host", host), ("Origin", origin), OURS, JSON], Some(&key)).await;
    let r = enter("board.example", "https://board.example").await;
    assert_eq!(r.status, 200, "{}", r.body);
    let cookie = r.header("set-cookie").unwrap();
    assert!(cookie.contains("; Secure") && cookie.contains("HttpOnly") && cookie.contains("SameSite=Strict"), "{cookie}");
    let session = cookie.split(';').next().unwrap().to_string();
    let write = async |host: &str, origin: &str, session: &str| raw(p, "POST", "/api/cards", &[("Host", host), ("Origin", origin), ("Cookie", session), OURS, JSON], Some("{\"title\":\"a\"}")).await.status;
    assert_eq!(write("board.example", "https://board.example", &session).await, 201);
    assert_eq!(write("board.example", "https://board.example", "").await, 401, "the key is needed, on loopback too");
    assert_eq!(b.get("/api/board").await.status, 401);
    // Not plain http, not another port, not a neighbor, and never a Host that hides where the request came from.
    let (here, own) = (format!("127.0.0.1:{p}"), format!("http://127.0.0.1:{p}"));
    for (host, origin) in [
        ("board.example", "http://board.example"),
        ("board.example", "https://board.example:8443"),
        ("board.example", "https://evil.example"),
        ("board.example", "null"),
        ("board.example", own.as_str()),
        ("board.example:443", "https://board.example"),
        ("evil.example", "https://evil.example"),
        ("a.board.example", "https://a.board.example"),
        (&format!("board.example:{p}"), &format!("http://board.example:{p}")),
        (&here, "https://board.example"),
    ] {
        assert_eq!(write(host, origin, &session).await, 403, "{host} {origin}");
        assert_eq!(enter(host, origin).await.status, 403, "{host} {origin}");
    }
    // The return of a T3 Code sign-in and the agents of this computer still come straight here.
    assert_eq!(write(&here, &own, &session).await, 201);
}

#[test]
fn a_public_address_is_https_and_nothing_more() {
    use boardlings::http::public_host;
    for (url, host) in
        [("https://board.example", "board.example"), (" HTTPS://Board.Example/ ", "board.example"), ("https://board.example:443", "board.example"), ("https://board.example:8443", "board.example:8443"), ("https://[::1]:8443", "[::1]:8443")]
    {
        assert_eq!(public_host(url).as_deref(), Some(host), "{url}");
    }
    for url in [
        "http://board.example",
        "board.example",
        "https://",
        "https:///",
        "https://board.example/x",
        "https://a@board.example",
        "https://board.example:",
        "https://board.example:0",
        "https://board.example:x",
        "https://board.example:+1",
        "https://board.example?x",
        "https://*.example",
        "https://a b.example",
        "https://.example",
        "https://[::1",
        "é",
        "",
    ] {
        assert_eq!(public_host(url), None, "{url}");
    }
    let h = boardlings::http::Hosts { port: 4747, extra: Some("192.168.0.9".into()), public: Some("board.example".into()) };
    assert_eq!((h.origin("Board.Example").as_deref(), h.origin("192.168.0.9:4747")), (Some("https://Board.Example"), None));
}

#[tokio::test(flavor = "multi_thread")]
async fn leaving_ends_the_session_on_the_server() {
    for public in [None, Some("https://board.example")] {
        let b = board(Setup { host: Some("192.168.0.9"), public, ..Default::default() }).await;
        let p = b.port;
        let name = if public.is_some() { "__Host-boardlings_session" } else { "boardlings_session" };
        let key = b.app.access.new_access_key().unwrap();
        let enter = async || {
            let r = b.send("POST", "/enter", json!({ "key": key })).await;
            let cookie = r.header("set-cookie").unwrap().to_string();
            assert!(cookie.contains(&format!("Max-Age={}", 7 * 86400)), "a week: {cookie}");
            cookie.split(';').next().unwrap().to_string()
        };
        let (one, other) = (enter().await, enter().await);
        let see = async |session: &str| raw(p, "GET", "/api/board", &[("Cookie", session)], None).await.status;
        assert_eq!((see(&one).await, see(&other).await), (200, 200));
        // Another site, or a form, cannot sign the person out.
        assert_eq!(raw(p, "POST", "/api/leave", &[("Cookie", &one), JSON], Some("{}")).await.status, 403);
        assert_eq!(raw(p, "GET", "/api/leave", &[("Cookie", &one)], None).await.status, 404);
        assert_eq!(see(&one).await, 200);
        let r = raw(p, "POST", "/api/leave", &[("Cookie", &one), OURS, JSON], Some("{}")).await;
        assert_eq!((r.status, r.body.as_str()), (204, ""));
        let gone = r.header("set-cookie").unwrap();
        assert!(gone.starts_with(&format!("{name}=;")) && gone.contains("Max-Age=0") && gone.contains("Path=/"), "{gone}");
        assert_eq!(gone.contains("; Secure"), public.is_some());
        // A copy of the cookie is worth nothing now, and the other device stays in.
        assert_eq!((see(&one).await, see(&other).await), (401, 200));
        assert_eq!(raw(p, "POST", "/api/leave", &[("Cookie", &one), OURS, JSON], Some("{}")).await.status, 401);
        let agent = b.app.access.new_key("builder", false, "main").unwrap();
        assert_eq!(b.with_key(&agent, "POST", "/api/leave", json!({})).await.status, 403);
        // Another service at this address planted a cookie of the same name in front of the real ones.
        let third = enter().await;
        let sent = format!("{name}=planted; {other}; x=y; {third}");
        assert_eq!(see(&sent).await, 200, "it does not lock the person out");
        assert_eq!(raw(p, "POST", "/api/leave", &[("Cookie", &sent), OURS, JSON], Some("{}")).await.status, 204);
        assert_eq!((see(&other).await, see(&third).await), (401, 401), "every session that was sent has ended");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn slow_visitors_do_not_stop_the_board() {
    use tokio::io::AsyncWriteExt;
    let b = board(Setup { host: Some("board.example"), ..Default::default() }).await;
    let key = b.app.access.new_access_key().unwrap();
    let agent = b.app.access.new_key("builder", false, "main").unwrap();
    // The entry, and what is open without the key: nobody writes there, so nobody waits for what they send.
    for path in ["/enter", "/health", "/base.css"] {
        let mut slow = vec![];
        for _ in 0..40 {
            let mut s = tokio::net::TcpStream::connect(("127.0.0.1", b.port)).await.unwrap();
            s.write_all(format!("POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nX-Boardlings: 1\r\nContent-Type: application/json\r\nContent-Length: 60\r\n\r\n{{", b.port).as_bytes()).await.unwrap();
            slow.push(s);
        }
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        let t = std::time::Instant::now();
        assert_eq!(b.with_key(&agent, "GET", "/api/board", json!({})).await.status, 200, "{path}");
        assert!(t.elapsed() < std::time::Duration::from_secs(2), "{path} {:?}", t.elapsed());
    }
    assert_eq!(b.send("POST", "/enter", json!({ "key": key })).await.status, 200);
    assert_eq!(b.send("POST", "/enter", json!({ "key": "x".repeat(2000) })).await.status, 413);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_silent_connection_gives_its_place_back() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let b = board(Setup::default()).await;
    let open = async |text: &str| {
        let mut s = tokio::net::TcpStream::connect(("127.0.0.1", b.port)).await.unwrap();
        s.write_all(text.as_bytes()).await.unwrap();
        s
    };
    let whole = format!("GET /health HTTP/1.1\r\nHost: 127.0.0.1:{}\r\n\r\n", b.port);
    let mut live = Live::open(b.port, "/api/live?since=0", "").await;
    let (mut silent, mut half, mut asked) = (open("").await, open("GET /health HTTP/1.1\r\nHost:").await, open(&whole).await);
    let mut buf = [0; 4096];
    // Whoever has asked something keeps the connection for the next question, for as long as anybody else.
    assert!(asked.read(&mut buf).await.unwrap() > 0);
    tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    asked.write_all(whole.as_bytes()).await.unwrap();
    assert!(asked.read(&mut buf).await.unwrap() > 0);
    tokio::time::sleep(std::time::Duration::from_secs(6)).await;
    for s in [&mut silent, &mut half, &mut asked] {
        let end = tokio::time::timeout(std::time::Duration::from_secs(1), s.read(&mut buf)).await.expect("still open");
        assert!(matches!(end, Ok(0) | Err(_)), "{end:?}");
    }
    // A live line says nothing for longer than that, and stays.
    b.send("POST", "/api/cards", json!({ "title": "Still here" })).await;
    live.until("Still here").await;
}
