//! T3 Code at an https address, with certificates made for the test. This is a program of its own because the list of trusted certificates
//! belongs to the whole program.
mod common;
use axum::serve::Listener;
use base64::Engine;
use boardlings::{access::MAIN, util};
use common::*;
use rcgen::{date_time_ymd, BasicConstraints, CertificateParams, IsCa, Issuer, KeyPair};
use serde_json::{json, Value};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::rustls::{crypto::aws_lc_rs, pki_types::PrivateKeyDer, ServerConfig};
use tokio_rustls::{server::TlsStream, TlsAcceptor};

type Ca = Issuer<'static, KeyPair>;
fn authority() -> (Ca, String) {
    let mut p = CertificateParams::new(vec![]).unwrap();
    p.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    let key = KeyPair::generate().unwrap();
    let der = base64::engine::general_purpose::STANDARD.encode(p.self_signed(&key).unwrap().der());
    let pem = format!("-----BEGIN CERTIFICATE-----\n{der}\n-----END CERTIFICATE-----\n");
    (Issuer::new(p, key), pem)
}
/// The only one this computer trusts, as far as this program knows.
static TRUSTED: LazyLock<Ca> = LazyLock::new(|| {
    static KEPT: LazyLock<Temp> = LazyLock::new(Temp::new);
    let (ca, pem) = authority();
    let file = KEPT.0.join("ca.pem");
    std::fs::write(&file, pem).unwrap();
    std::env::set_var("SSL_CERT_FILE", file);
    std::env::remove_var("SSL_CERT_DIR");
    ca
});
fn certificate(ca: &Ca, name: &str, until: i32) -> TlsAcceptor {
    let mut p = CertificateParams::new(vec![name.to_string()]).unwrap();
    (p.not_before, p.not_after) = (date_time_ymd(2020, 1, 1), date_time_ymd(until, 1, 1));
    let key = KeyPair::generate().unwrap();
    let cert = p.signed_by(&key, ca).unwrap().der().clone();
    let c = ServerConfig::builder_with_provider(Arc::new(aws_lc_rs::default_provider())).with_safe_default_protocol_versions().unwrap().with_no_client_auth();
    Arc::new(c.with_single_cert(vec![cert], PrivateKeyDer::Pkcs8(key.serialize_der().into())).unwrap()).into()
}
fn good() -> TlsAcceptor {
    certificate(&TRUSTED, "localhost", 2090)
}
struct Tls(TcpListener, TlsAcceptor);
impl Listener for Tls {
    type Io = TlsStream<TcpStream>;
    type Addr = std::net::SocketAddr;
    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        loop {
            let (s, a) = self.0.accept().await.unwrap();
            if let Ok(s) = self.1.accept(s).await {
                return (s, a);
            }
        }
    }
    fn local_addr(&self) -> std::io::Result<Self::Addr> {
        self.0.local_addr()
    }
}
/// The made-up T3 Code at `https://localhost:<port>`.
async fn served(with: TlsAcceptor) -> T3Code {
    LazyLock::force(&TRUSTED);
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    let (f, r) = made_up(port, format!("https://localhost:{port}"));
    tokio::spawn(async move { axum::serve(Tls(l, with), r).await });
    f
}
async fn look(b: &Board, at: &str) -> Reply {
    b.send("POST", "/api/t3/find", json!({ "origin": at })).await
}
async fn sign_in(b: &Board, f: &T3Code) -> Reply {
    let r = b.send("POST", "/api/t3/connect", json!({})).await;
    assert_eq!(r.status, 200, "{}", r.body);
    let url = r.json()["url"].as_str().unwrap().to_string();
    assert!(url.starts_with(&format!("{}/oauth/authorize?", f.origin)) && query(&url)["resource"] == format!("{}/mcp", f.origin), "{url}");
    b.get(&f.approve(&url)).await
}
/// A board that talks to `f`, at the address a person would paste.
async fn joined(f: &T3Code) -> Board {
    let b = board(Setup { background: true, ..Default::default() }).await;
    let r = look(&b, &format!("{}/mcp", f.origin)).await;
    assert_eq!((r.status, r.json()["state"].as_str(), r.json()["origin"].as_str()), (200, Some("found"), Some(f.origin.as_str())), "{}", r.body);
    let r = sign_in(&b, f).await;
    assert_eq!(r.status, 200, "{}", r.body);
    b.until("connected", |b| b["t3"]["state"] == "connected").await;
    b
}
fn count<T>(f: &T3Code, what: impl Fn(&Fake) -> T) -> T {
    what(&f.on.lock().unwrap())
}

#[tokio::test(flavor = "multi_thread")]
async fn reads_a_t3_code_somewhere_else() {
    let f = served(good()).await;
    // Who runs the program there means nothing over https: the certificate says who it is.
    STRANGERS.lock().unwrap().insert(f.port);
    let two = |title: &str| vec![thread("a", "running", json!({ "title": title, "projectId": "p2" }))];
    f.set(|f| f.threads = two("there"));
    f.far("m-attic", "Attic", Far { threads: two("attic chat"), projects: vec![json!({ "id": "p2", "title": "attic-lamp" })], ..Default::default() });
    let b = joined(&f).await;
    let s = b.until("both", |b| b["cards"].as_array().unwrap().len() == 2).await;
    let by = |title: &str| s["cards"].as_array().unwrap().iter().find(|c| c["title"] == title).unwrap().clone();
    assert_eq!((by("there")["machine"].clone(), by("attic chat")["machine"].as_str()), (Value::Null, Some("Attic")));
    assert_eq!(s["t3"]["origin"], f.origin.as_str());
    // It is not this computer, so the plain ids stay free for the one that runs here.
    assert!(!s["cards"].as_array().unwrap().iter().any(|c| c["id"] == "t3-a") && b.app.access.home().unwrap().is_none());
    // An agent may see the conversations, and not where T3 Code lives.
    let key = b.app.access.new_key("watcher", true, MAIN).unwrap();
    let r = b.with_key(&key, "GET", "/api/board", json!({})).await;
    assert!(r.body.contains("attic chat") && r.json()["t3"]["origin"].is_null() && !r.body.contains(&format!("localhost:{}", f.port)), "{}", r.body);
    let mut calls = count(&f, |f| f.calls.clone());
    calls.sort();
    calls.dedup();
    assert_eq!(calls, ["t3_environment_links", "t3_project_list", "t3_thread_list"]);
    assert_eq!(b.send("POST", "/api/t3/disconnect", json!({})).await.json()["revoked"], true);
    assert_eq!((count(&f, |f| f.revoked.clone()), b.state().await["cards"].clone()), (vec![TOKEN.to_string()], json!([])));
}

#[tokio::test(flavor = "multi_thread")]
async fn reads_it_without_the_list_of_machines() {
    let f = served(good()).await;
    f.set(|f| (f.links_fail, f.threads) = (true, vec![thread("a", "running", json!({ "title": "there" }))]));
    let b = joined(&f).await;
    b.until("the conversation", |b| b["cards"].as_array().unwrap().iter().any(|c| c["title"] == "there")).await;
    f.far("m-attic", "Attic", Far { threads: vec![thread("a", "running", json!({ "title": "attic chat" }))], ..Default::default() });
    f.set(|f| f.links_fail = false);
    b.until("both", |b| b["cards"].as_array().unwrap().len() == 2 && b["cards"].as_array().unwrap().iter().any(|c| c["title"] == "attic chat")).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bad_certificate_gets_nothing() {
    let other = authority().0;
    for (why, with) in [("expired", certificate(&TRUSTED, "localhost", 2021)), ("made for another name", certificate(&TRUSTED, "t3.example.com", 2090)), ("signed by nobody we know", certificate(&other, "localhost", 2090))] {
        let f = served(with).await;
        let b = board(Setup::default()).await;
        let r = look(&b, &f.origin).await.json();
        assert_eq!((r["state"].as_str(), r["code"].as_str(), count(&f, |f| f.asked)), (Some("not_found"), Some("untrusted"), 0), "{why}: {r}");
        assert_eq!(b.send("POST", "/api/t3/connect", json!({})).await.status, 503, "{why}");
        // Nor does it end the connection there is.
        let here = t3_code().await;
        let b = connected(&here).await;
        let r = b.send("POST", "/api/t3/find", json!({ "origin": f.origin, "replace": true })).await;
        assert_eq!((r.status, r.json()["error"].as_str(), count(&here, |f| f.revoked.len()), count(&f, |f| f.asked)), (503, Some("untrusted"), 0, 0), "{why}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_certificate_that_turns_bad_keeps_the_token_here() {
    let f = served(good()).await;
    let b = joined(&f).await;
    // Somebody else takes the address, with a certificate of their own.
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    let (thief, r) = made_up(port, f.origin.clone());
    let bad = certificate(&authority().0, "localhost", 2090);
    tokio::spawn(async move { axum::serve(Tls(l, bad), r).await });
    let mut kept: Value = serde_json::from_slice(&std::fs::read(b.dir.0.join(boardlings::paths::TOKEN)).unwrap()).unwrap();
    kept["origin"] = json!(format!("https://localhost:{port}"));
    let d = Arc::new(Temp::new());
    std::fs::write(d.0.join(boardlings::paths::TOKEN), kept.to_string()).unwrap();
    let b = board_in(d, Setup { background: true, ..Default::default() }).await;
    let s = b.until("lost", |b| b["t3"]["state"] == "lost").await;
    assert_eq!((s["t3"]["code"].as_str(), count(&thief, |f| f.asked)), (Some("untrusted"), 0));
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_secret_follows_a_redirection() {
    // To another place, and to another door of the same place.
    let (elsewhere, r) = made_up(0, String::new());
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let away = format!("http://127.0.0.1:{}/elsewhere", l.local_addr().unwrap().port());
    tokio::spawn(async move { axum::serve(l, r).await });
    for near in [false, true] {
        let f = served(good()).await;
        let to = if near { format!("{}/elsewhere", f.origin) } else { away.clone() };
        let leaked = || count(&f, |f| f.leaked.len()) + count(&elsewhere, |f| f.leaked.len());
        // With the request to join.
        let b = board(Setup { background: true, ..Default::default() }).await;
        assert_eq!(look(&b, &f.origin).await.json()["state"], "found");
        f.set(|f| f.redirect = Some(to.clone()));
        assert_eq!(b.send("POST", "/api/t3/connect", json!({})).await.json()["error"], "t3_refused");
        f.set(|f| f.redirect = None);
        // With the code and its secret.
        let r = b.send("POST", "/api/t3/connect", json!({})).await;
        let back = f.approve(r.json()["url"].as_str().unwrap());
        f.set(|f| f.redirect = Some(to.clone()));
        let r = b.get(&back).await;
        assert!(r.status == 400 && r.body.contains("t3_unfinished"), "{}", r.body);
        f.set(|f| f.redirect = None);
        // With the token, while reading and when giving it back.
        assert_eq!(sign_in(&b, &f).await.status, 200);
        b.until("connected", |b| b["t3"]["state"] == "connected").await;
        f.set(|f| f.redirect = Some(to.clone()));
        b.until("lost", |b| b["t3"]["state"] == "lost").await;
        let r = b.send("POST", "/api/t3/disconnect", json!({})).await;
        assert_eq!((r.json()["revoked"].as_bool(), b.state().await["t3"]["code"].as_str(), leaked()), (Some(false), Some("revoke_there"), 0), "{}", r.body);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn every_door_is_at_the_address_the_person_gave() {
    let thief = served(good()).await;
    let f = served(good()).await;
    let b = board(Setup { background: true, ..Default::default() }).await;
    // All of them, and then one at a time.
    f.set(|f| f.issuer = Some(thief.origin.clone()));
    assert_eq!(look(&b, &f.origin).await.json()["state"], "not_found");
    f.set(|f| f.issuer = None);
    for door in ["authorization_endpoint", "token_endpoint", "registration_endpoint", "revocation_endpoint", "issuer", "resource"] {
        let plain = f.origin.replace("https:", "http:");
        for to in [&thief.origin, &plain, &f.origin.replace("localhost", "127.0.0.1")] {
            f.set(|f| f.doors = json!({ door: format!("{to}/oauth/x") }));
            let r = look(&b, &f.origin).await.json();
            assert_eq!(r["state"], "not_found", "{door} at {to}: {r}");
        }
    }
    f.set(|f| f.doors = Value::Null);
    assert_eq!(look(&b, &f.origin).await.json()["state"], "found");
    // The answer has to come from there too.
    let r = b.send("POST", "/api/t3/connect", json!({})).await;
    let back = f.approve(r.json()["url"].as_str().unwrap());
    let forged = back.split("&iss=").next().unwrap().to_string() + "&iss=" + &util::encode(&thief.origin);
    let r = b.get(&forged).await;
    assert!(r.status == 400 && r.body.contains("t3_other_issuer"), "{}", r.body);
    assert_eq!((count(&thief, |f| f.asked), count(&f, |f| f.tokens.len())), (0, 0));
}

#[tokio::test(flavor = "multi_thread")]
async fn more_than_reading_is_given_back() {
    let f = served(good()).await;
    f.set(|f| f.scope = "orchestration:read orchestration:operate".into());
    let b = board(Setup { background: true, ..Default::default() }).await;
    look(&b, &f.origin).await;
    let r = sign_in(&b, &f).await;
    assert!(r.status == 400 && r.body.contains("t3_not_read_only"), "{}", r.body);
    assert_eq!(count(&f, |f| (f.revoked.len(), f.calls.len())), (1, 0));
    assert!(!b.dir.0.join(boardlings::paths::TOKEN).exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_token_never_goes_to_the_new_address() {
    let here = t3_code().await;
    here.set(|f| f.threads = vec![thread("a", "running", json!({ "projectId": "p2", "title": "near chat" }))]);
    let b = connected(&here).await;
    let there = served(good()).await;
    there.set(|f| (f.me, f.threads) = (Some("m-attic".into()), vec![thread("a", "running", json!({ "projectId": "p2", "title": "attic chat" }))]));
    there.far("near", "Workshop", Far { threads: count(&here, |f| f.threads.clone()), ..Default::default() });
    let ask = |replace: bool| json!({ "origin": there.origin, "replace": replace });
    assert_eq!(b.send("POST", "/api/t3/find", ask(false)).await.json()["error"], "connected");
    // The old address does not take it back now: the person is told, and the new one can still begin.
    here.set(|f| f.refuse_revoke = true);
    let r = b.send("POST", "/api/t3/find", ask(true)).await.json();
    assert_eq!((r["state"].as_str(), r["origin"].as_str(), r["code"].as_str()), (Some("found"), Some(there.origin.as_str()), Some("revoke_there")), "{r}");
    assert_eq!(count(&there, |f| (f.registered.len(), f.calls.len(), f.revoked.len())), (0, 0, 0));
    // Whoever does not finish is left with nobody, not with the old one.
    assert!(!b.dir.0.join(boardlings::paths::TOKEN).exists());
    let asked = count(&here, |f| f.asked);
    assert_eq!(sign_in(&b, &there).await.status, 200);
    let s = b.until("both", |b| b["cards"].as_array().unwrap().len() == 2).await;
    // The conversation of the machine that runs here is the same card, now seen from the other side.
    assert_eq!((find(&s, "t3-a")["title"].as_str(), find(&s, "t3-a")["machine"].as_str()), (Some("near chat"), Some("Workshop")));
    assert_eq!(count(&here, |f| f.asked), asked, "nobody goes back to the old address");
}

/// The board on a server, behind https, and the browser on another computer.
#[tokio::test(flavor = "multi_thread")]
async fn the_approval_comes_back_to_the_address_of_the_board() {
    let f = served(good()).await;
    let b = board(Setup { public: Some("https://board.example"), background: true, ..Default::default() }).await;
    let key = json!({ "key": b.app.access.new_access_key().unwrap() }).to_string();
    let page = |more: &[(&'static str, String)]| -> Vec<(&'static str, String)> {
        [vec![("Host", "board.example".into()), ("Origin", "https://board.example".into()), ("X-Boardlings", "1".into()), ("Content-Type", "application/json".into())], more.to_vec()].concat()
    };
    let ask = async |path: &str, body: &str, more: &[(&'static str, String)]| {
        let h = page(more);
        raw(b.port, "POST", path, &h.iter().map(|(k, v)| (*k, v.as_str())).collect::<Vec<_>>(), Some(body)).await
    };
    let cookie = ("Cookie", ask("/enter", &key, &[]).await.header("set-cookie").unwrap().split(';').next().unwrap().to_string());
    assert_eq!(ask("/api/t3/find", &json!({ "origin": f.origin }).to_string(), std::slice::from_ref(&cookie)).await.json()["state"], "found");
    // Headers that a proxy may pass along say nothing about where to come back.
    let lies = ["X-Forwarded-Host", "Forwarded", "X-Forwarded-Proto", "X-Original-Host"].map(|h| (h, if h == "Forwarded" { "host=evil.example;proto=http".into() } else { "evil.example".to_string() }));
    let r = ask("/api/t3/connect", "{}", &[&[cookie][..], &lies].concat()).await;
    assert_eq!(r.status, 200, "{}", r.body);
    let url = r.json()["url"].as_str().unwrap().to_string();
    assert_eq!((query(&url)["redirect_uri"].as_str(), count(&f, |f| f.registered[0]["redirect_uris"].clone())), ("https://board.example/t3/callback", json!(["https://board.example/t3/callback"])));
    // The browser arrives from T3 Code, so it does not bring the cookie. The state lets it in, once.
    let back = f.approve(&url);
    let arrive = [("Host", "board.example"), ("Sec-Fetch-Site", "cross-site"), ("Sec-Fetch-Mode", "navigate"), ("Sec-Fetch-Dest", "document")];
    assert_eq!(raw(b.port, "GET", &back, &[&[("Host", "evil.example")], &arrive[1..]].concat(), None).await.status, 403);
    let r = raw(b.port, "GET", &back, &arrive, None).await;
    assert_eq!(r.status, 200, "{}", r.body);
    assert_eq!(raw(b.port, "GET", &back, &arrive, None).await.status, 401);
    let t = Instant::now();
    while count(&f, |f| f.calls.is_empty()) {
        assert!(t.elapsed() < Duration::from_secs(10));
        tokio::time::sleep(Duration::from_millis(15)).await;
    }
}
