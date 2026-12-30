//! Entering with an account, against a provider that lies in every way that matters.
mod common;
use boardlings::people::By;
use common::provider::*;
use common::*;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

const ANA: &str = "ana@example.com";

/// What the page says, by its code. `None`: they are in.
fn said(r: &Reply) -> String {
    let at = r.body.find("data-t=\"in_").expect("no sentence") + 11;
    r.body[at..].split('"').next().unwrap().into()
}
/// Nobody was let in, and the reason is this one.
fn refused(r: &Reply, status: u16, code: &str, what: &str) {
    assert_eq!((r.status, said(r).as_str()), (status, code), "{what}\n{}", r.body);
    assert!(!cookies(r).contains_key(SESSION), "{what}");
    assert!(r.body.contains("href=\"/enter#other\"") && r.header("refresh").is_none(), "{what}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_whole_sign_in() {
    let p = provider().await;
    let b = signed(&p, Setup::default()).await;
    let r = b.at("", "POST", "/signin", Some(json!({}))).await;
    let url = r.json()["url"].as_str().unwrap().to_string();
    let q = query(&url);
    for (k, v) in [("flow", "web"), ("response_type", "code"), ("client_id", CLIENT), ("redirect_uri", "https://board.example/signin/back"), ("scope", "openid email profile"), ("code_challenge_method", "S256")] {
        assert_eq!(q[k], v, "{k}");
    }
    assert!(!q.contains_key("prompt") && q["state"].len() >= 32 && q["nonce"].len() >= 32 && q["state"] != q["nonce"]);
    assert_eq!(query(b.at("", "POST", "/signin", Some(json!({ "choose": true }))).await.json()["url"].as_str().unwrap())["prompt"], "select_account");
    let set = r.header("set-cookie").unwrap();
    for part in ["__Host-boardlings_signin=", "; Path=/", "; HttpOnly", "; Secure", "; SameSite=Lax", "; Max-Age=600"] {
        assert!(set.contains(part), "{set}");
    }
    assert!(!url.contains("secret") && !r.body.contains(SECRET) && !set.contains(SECRET));

    let r = b.at(set.split(';').next().unwrap(), "GET", &p.approve(&url, "Ana@Example.com"), None).await;
    assert_eq!((r.status, said(&r).as_str(), r.header("refresh"), r.header("cache-control")), (200, "welcome", Some("0;url=/"), Some("no-store")));
    let kept: Vec<&str> = r.head.lines().filter(|l| l.to_lowercase().starts_with("set-cookie: __host-boardlings_session=")).collect();
    assert!(kept.len() == 1 && !kept[0].contains("Domain") && ["; Path=/", "; HttpOnly", "; Secure", "; SameSite=Strict", "; Max-Age=604800"].iter().all(|w| kept[0].contains(w)), "{kept:?}");
    assert_eq!(cookies(&r)["__Host-boardlings_signin"], "", "good for one try");
    let me = b.at(&session(&r), "GET", "/api/board?space=all", None).await.json();
    assert_eq!((me["me"].clone(), me["signIn"].as_bool(), me["spaces"].as_array().unwrap().len()), (json!({ "email": ANA, "role": "owner", "t3": true }), Some(true), 2));

    let (auth, form) = p.on.lock().unwrap().came[0].clone();
    assert!(auth.starts_with("Basic ") && !form.contains_key("client_secret") && util_b64(&form["code_verifier"]) == q["code_challenge"]);
    // The database has neither the session nor anything of the provider.
    let file = std::fs::read(b.dir.0.join("board.db")).unwrap();
    for secret in [SECRET, "not-for-the-board", session(&r).split_once('=').unwrap().1] {
        assert!(!file.windows(secret.len()).any(|w| w == secret.as_bytes()));
    }
}
fn util_b64(s: &str) -> String {
    boardlings::util::sha_b64(s)
}

type Lie = Box<dyn FnOnce(&mut Odd)>;
#[tokio::test(flavor = "multi_thread")]
async fn a_token_that_is_not_good_lets_nobody_in() {
    let p = provider().await;
    let b = signed(&p, Setup::default()).await;
    let claim = |k: &'static str, v: Value| -> Lie { Box::new(move |o| o.claims = Box::new(move |c| c[k] = v.clone())) };
    let without = |k: &'static str| -> Lie { Box::new(move |o| o.claims = Box::new(move |c| drop(c.as_object_mut().unwrap().remove(k)))) };
    let head = |k: &'static str, v: Value| -> Lie { Box::new(move |o| o.head = Box::new(move |h| h[k] = v.clone())) };
    let now = boardlings::util::now_s();
    let all: Vec<(&str, Lie, &str)> = vec![
        (
            "signed by somebody else, under the name of the key",
            Box::new(|o| {
                o.signs = ("RS256", 1);
                o.head = Box::new(|h| h["kid"] = json!("key-0"));
            }),
            "refused",
        ),
        (
            "signed by somebody else, under no name",
            Box::new(|o| {
                o.signs = ("RS256", 1);
                o.head = Box::new(|h| drop(h.as_object_mut().unwrap().remove("kid")));
            }),
            "refused",
        ),
        ("signed by a key that is not published", Box::new(|o| o.signs = ("RS256", 1)), "refused"),
        (
            "changed after it was signed",
            Box::new(|o| {
                o.token = Box::new(|t| {
                    let parts: Vec<&str> = t.split('.').collect();
                    let mut c: Value = serde_json::from_slice(&base64::Engine::decode(&base64::engine::general_purpose::URL_SAFE_NO_PAD, parts[1]).unwrap()).unwrap();
                    c["email"] = json!(ANA);
                    c["more"] = json!(1);
                    format!("{}.{}.{}", parts[0], b64(c.to_string()), parts[2])
                })
            }),
            "refused",
        ),
        ("not signed", Box::new(|o| o.signs = ("none", 0)), "refused"),
        ("not signed, and says that it is", Box::new(|o| o.token = Box::new(|t| format!("{}.", t.rsplit_once('.').unwrap().0))), "refused"),
        ("signed with the public key as a password", Box::new(|o| o.signs = ("HS256", 0)), "refused"),
        ("signed with a key for something else", Box::new(|o| o.keys[0]["use"] = json!("enc")), "refused"),
        ("signed with a key for another algorithm", Box::new(|o| o.keys[0]["alg"] = json!("RS512")), "refused"),
        ("asks for a rule nobody knows", head("crit", json!(["b64"])), "refused"),
        ("for another program", claim("aud", json!("another-client")), "refused"),
        ("for us and for another program", claim("aud", json!([CLIENT, "another-client"])), "refused"),
        ("for nobody", claim("aud", json!([])), "refused"),
        ("without who it is for", without("aud"), "refused"),
        ("asked by another program", claim("azp", json!("another-client")), "refused"),
        ("expired", claim("exp", json!(now - 1)), "refused"),
        ("without an end", without("exp"), "refused"),
        ("from the future", claim("iat", json!(now + 3600)), "refused"),
        ("of another sign-in", claim("nonce", json!("swapped")), "refused"),
        ("without the nonce", without("nonce"), "refused"),
        ("of another provider", claim("iss", json!("https://accounts.example.com")), "refused"),
        ("with an address nobody verified", claim("email_verified", json!(false)), "unverified"),
        ("with a verified that is only a word", claim("email_verified", json!("true")), "unverified"),
        ("that does not say if the address is verified", without("email_verified"), "unverified"),
        ("without an address", without("email"), "refused"),
        ("that is not a token", Box::new(|o| o.token = Box::new(|_| "a.b".into())), "refused"),
        ("that is empty", Box::new(|o| o.token = Box::new(|_| String::new())), "refused"),
    ];
    for (what, lie, code) in all {
        p.set(|o| {
            (o.keys, o.signs) = (vec![rsa_key(0)], ("RS256", 0));
            o.head = Box::new(|_| {});
            o.claims = Box::new(|_| {});
            o.token = Box::new(|t| t);
            lie(o);
        });
        // A new board has not read the keys yet. It is the same list of people.
        let b = board_in(b.dir.clone(), Setup { public: Some("https://board.example"), provider: Some(p.clone()), ..Default::default() }).await;
        refused(&b.come_in(&p, ANA).await, 403, code, what);
    }
    // The same way, without a lie.
    p.set(|o| {
        o.keys = vec![rsa_key(0)];
        o.token = Box::new(|t| t);
    });
    assert_eq!(b.come_in(&p, ANA).await.status, 200);
}

#[tokio::test(flavor = "multi_thread")]
async fn only_whoever_is_on_the_list_enters() {
    let p = provider().await;
    let b = signed(&p, Setup::default()).await;
    for email in ["bo@example.com", "ana@example.com.example.org", "ana@example.org", "ana+1@example.com", "\u{430}na@example.com"] {
        refused(&b.come_in(&p, email).await, 403, "not_listed", email);
    }
    // `İ` and `K` have small letters that are plain ones, for whoever is not careful.
    b.app.access.set_person("kim@example.com", false, false, &["main".into()], By::Terminal).unwrap();
    refused(&b.come_in(&p, "\u{212a}im@example.com").await, 403, "not_listed", "the Kelvin sign");
    assert_eq!(b.come_in(&p, "KIM@example.com").await.status, 200);
    assert_eq!(b.app.access.people().unwrap().len(), 2, "trying does not put anybody on the list");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sign_in_belongs_to_the_browser_that_started_it() {
    let p = provider().await;
    let b = signed(&p, Setup::default()).await;
    let (url, cookie) = b.begin().await;
    let back = p.approve(&url, ANA);
    let before = p.on.lock().unwrap().asked.len();
    // The link somebody else started, sent to a person: it would leave them in the account of the other one.
    let (other_url, other) = b.begin().await;
    let q = query(&url);
    let value = cookie.split_once('=').unwrap().1;
    let until = value.split_once('.').unwrap().0;
    let made_up = format!("__Host-boardlings_signin={until}.{}.{}.verifier.{}", q["state"], q["nonce"], b64([0; 32]));
    let longer = cookie.replacen(until, "99999999999", 1);
    let state = |s: &str| back.replace(&boardlings::util::encode(&q["state"]), s);
    for (what, cookie, path) in [
        ("no cookie", String::new(), back.clone()),
        ("the cookie of another sign-in", other.clone(), back.clone()),
        ("a cookie made up", made_up, back.clone()),
        ("a cookie that lasts longer", longer, back.clone()),
        ("half a cookie", cookie[..cookie.len() - 1].into(), back.clone()),
        ("another state", cookie.clone(), state("made-up")),
        ("no state", cookie.clone(), back.split('&').next().unwrap().into()),
        ("no code", cookie.clone(), format!("/signin/back?state={}", q["state"])),
        ("nothing at all", cookie.clone(), "/signin/back".into()),
    ] {
        refused(&b.at(&cookie, "GET", &path, None).await, 400, "old_link", what);
    }
    refused(&b.at(&cookie, "GET", &format!("/signin/back?error=access_denied&state={}", q["state"]), None).await, 400, "denied", "refused there");
    assert_eq!(p.on.lock().unwrap().asked.len(), before, "nothing was asked of the provider for any of these");
    refused(&b.at(&cookie, "GET", &format!("{back}&iss=https%3A%2F%2Faccounts.example.com"), None).await, 403, "refused", "back from another provider");
    assert_eq!(b.at(&cookie, "GET", &back, None).await.status, 200);
    refused(&b.at(&cookie, "GET", &back, None).await, 403, "refused", "the same answer again");
    // Its own nonce is what ties the token to it: the code of one does not work in the other.
    let code = p.approve(&url, ANA);
    let swapped = code.replace(&boardlings::util::encode(&q["state"]), &query(&other_url)["state"]);
    refused(&b.at(&other, "GET", &swapped, None).await, 403, "refused", "the code of another sign-in");
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_in_a_request_says_where_to_go() {
    let p = provider().await;
    let b = signed(&p, Setup::default()).await;
    let own = format!("127.0.0.1:{}", b.port);
    // At the local address it only points to the public one, and starts nothing.
    let r = raw(b.port, "POST", "/signin", &[("Host", &own), OURS, JSON], Some("{}")).await;
    assert_eq!((r.status, r.json(), r.header("set-cookie")), (200, json!({ "url": "https://board.example/enter" }), None));
    for host in ["evil.example", "board.example.evil.example", "board.example:81"] {
        assert_eq!(raw(b.port, "POST", "/signin", &[("Host", host), OURS, JSON], Some("{}")).await.status, 403, "{host}");
    }
    let lies = [("Host", NAME), OURS, JSON, ("X-Forwarded-Host", "evil.example"), ("Forwarded", "host=evil.example"), ("X-Forwarded-Proto", "http")];
    let r = raw(b.port, "POST", "/signin", &lies, Some("{\"next\":\"https://evil.example\",\"redirect_uri\":\"https://evil.example\"}")).await;
    assert_eq!(query(r.json()["url"].as_str().unwrap())["redirect_uri"], "https://board.example/signin/back");
    let (url, cookie) = b.begin().await;
    let r = b.at(&cookie, "GET", &format!("{}&next=https%3A%2F%2Fevil.example&redirect=%2F%2Fevil.example&url=https://evil.example", p.approve(&url, ANA)), None).await;
    assert_eq!((r.status, r.header("refresh"), r.header("location")), (200, Some("0;url=/"), None));
    assert!(!r.body.contains("evil") && r.body.contains("<a class=\"button strong\" href=\"/\""));
    let (url, cookie) = b.begin().await;
    assert_eq!(raw(b.port, "GET", &p.approve(&url, ANA), &[("Host", &own), ("Cookie", &cookie)], None).await.status, 404, "the way back is only at the public name");
}

#[tokio::test(flavor = "multi_thread")]
async fn another_site_cannot_start_or_finish_a_sign_in() {
    let p = provider().await;
    let b = signed(&p, Setup::default()).await;
    let host = ("Host", NAME);
    for headers in [vec![host, JSON], vec![host, ("Content-Type", "application/x-www-form-urlencoded")], vec![host, OURS, JSON, ("Origin", "https://evil.example")], vec![host, OURS, JSON, ("Sec-Fetch-Site", "cross-site")]] {
        assert_eq!(raw(b.port, "POST", "/signin", &headers, Some("{}")).await.status, 403, "{headers:?}");
    }
    let (url, cookie) = b.begin().await;
    let back = p.approve(&url, ANA);
    let nav = |mode, dest| [host, ("Cookie", cookie.as_str()), ("Sec-Fetch-Site", "cross-site"), ("Sec-Fetch-Mode", mode), ("Sec-Fetch-Dest", dest)];
    assert_eq!(raw(b.port, "GET", &back, &nav("navigate", "iframe"), None).await.status, 403);
    assert_eq!(raw(b.port, "GET", &back, &nav("no-cors", "image"), None).await.status, 403);
    let r = raw(b.port, "GET", &back, &nav("navigate", "document"), None).await;
    assert_eq!(r.status, 200, "how the browser arrives from the provider");
    // Inside, a write still has to come from our own page.
    let cookie = session(&r);
    for path in ["/api/people", "/api/leave", "/api/cards"] {
        assert_eq!(raw(b.port, "POST", path, &[host, ("Cookie", &cookie), JSON], Some("{}")).await.status, 403, "{path}");
        assert_eq!(raw(b.port, "POST", path, &[host, ("Cookie", &cookie), OURS, JSON, ("Origin", "https://evil.example")], Some("{}")).await.status, 403, "{path}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_that_was_there_before_is_not_the_one_after() {
    let p = provider().await;
    let b = signed(&p, Setup::default()).await;
    let planted = "__Host-boardlings_session=planted-by-a-neighbor";
    let (url, cookie) = b.begin().await;
    let r = b.at(&format!("{cookie}; {planted}"), "GET", &p.approve(&url, ANA), None).await;
    assert_eq!(r.status, 200);
    assert_ne!(session(&r), planted);
    assert_eq!(b.at(planted, "GET", "/api/board", None).await.status, 401);
    assert_eq!(b.at(&format!("{planted}; {}", session(&r)), "GET", "/api/board", None).await.status, 200, "a neighbor cannot lock anybody out either");
    assert_ne!(b.inside(&p, ANA).await, b.inside(&p, ANA).await);
    // The name without `__Host-` is one that a neighbor under the same domain can set. With a real session in it, nobody is in either:
    // otherwise somebody would work on the board as another person without noticing.
    let real = session(&r).replace("__Host-", "");
    for path in ["/api/board", "/"] {
        assert_eq!(b.at(&real, "GET", path, None).await.status, if path == "/" { 303 } else { 401 });
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_provider_that_is_down_only_stops_new_sign_ins() {
    let p = provider().await;
    p.set(|o| o.down = true);
    let b = signed(&p, Setup::default()).await;
    let start = |b: &Board| {
        let port = b.port;
        async move { raw(port, "POST", "/signin", &[("Host", NAME), OURS, JSON], Some("{}")).await }
    };
    let r = start(&b).await;
    assert_eq!((r.status, r.json()["error"].as_str()), (503, Some("silent")), "the board starts without it");
    p.set(|o| o.down = false);
    let t = Instant::now();
    while start(&b).await.status != 200 {
        assert!(t.elapsed() < Duration::from_secs(10), "it never noticed that the provider is back");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let ana = b.inside(&p, ANA).await;
    let (url, cookie) = b.begin().await;
    let back = p.approve(&url, ANA);
    p.set(|o| o.down = true);
    refused(&b.at(&cookie, "GET", &back, None).await, 503, "silent", "gone in the middle");
    assert_eq!(b.at(&ana, "GET", "/api/board", None).await.status, 200);
    // Not even a new start of the board needs it for whoever is in.
    let again = board_in(b.dir.clone(), Setup { public: Some("https://board.example"), provider: Some(p.clone()), ..Default::default() }).await;
    assert_eq!(again.at(&ana, "GET", "/api/board", None).await.status, 200);
    assert_eq!(again.at(&ana, "POST", "/api/cards", Some(json!({ "title": "Water the plants" }))).await.status, 201);
}

#[tokio::test(flavor = "multi_thread")]
async fn follows_the_provider_when_it_changes() {
    let p = provider().await;
    let b = signed(&p, Setup::default()).await;
    assert_eq!(b.come_in(&p, ANA).await.status, 200);
    p.set(|o| (o.keys, o.signs) = (vec![rsa_key(1)], ("RS256", 1)));
    assert_eq!(b.come_in(&p, ANA).await.status, 200, "a new key, before the hour is over");
    p.set(|o| (o.keys, o.signs) = (vec![rsa_key(1), json!({ "kty": "OKP", "kid": "odd" }), ec_key()], ("ES256", 0)));
    assert_eq!(b.come_in(&p, ANA).await.status, 200, "another kind of key");
    // One that wants the secret in the form.
    let p = provider().await;
    p.set(|o| o.ways = json!(["client_secret_post"]));
    let b = signed(&p, Setup::default()).await;
    assert_eq!(b.come_in(&p, ANA).await.status, 200);
    // One that is not who it was said to be.
    let p = provider().await;
    p.set(|o| o.issuer = Some("https://accounts.example.com".into()));
    let b = signed(&p, Setup::default()).await;
    assert_eq!(b.at("", "POST", "/signin", Some(json!({}))).await.status, 503);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_crowd_at_the_door_does_not_reach_the_board() {
    let p = provider().await;
    let b = signed(&p, Setup { spare_key: true, ..Default::default() }).await;
    let key = b.app.access.new_access_key().unwrap();
    let ana = b.inside(&p, ANA).await;
    let mut all = vec![];
    for _ in 0..6 {
        let (url, cookie) = b.begin().await;
        all.push((p.approve(&url, ANA), cookie));
    }
    p.set(|o| o.slow = Duration::from_secs(9));
    let port = b.port;
    let waiting: Vec<_> = all.into_iter().map(|(back, cookie)| tokio::spawn(async move { raw(port, "GET", &back, &[("Host", NAME), ("Cookie", &cookie)], None).await })).collect();
    tokio::time::sleep(Duration::from_millis(500)).await;
    let t = Instant::now();
    assert_eq!(b.at(&ana, "GET", "/api/board", None).await.status, 200);
    assert_eq!(b.at("", "POST", "/enter", Some(json!({ "key": key }))).await.status, 200, "the spare key has places of its own");
    assert!(t.elapsed() < Duration::from_secs(3));
    let mut codes = vec![];
    for w in waiting {
        let r = w.await.unwrap();
        codes.push((r.status, said(&r)));
    }
    codes.sort();
    let (inside, crowd) = codes.split_at(4);
    assert!(inside.iter().all(|c| *c == (200, "welcome".into())) && crowd.iter().all(|c| *c == (429, "crowded".into())), "{codes:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_access_key_stays_only_as_a_spare() {
    let p = provider().await;
    for spare_key in [false, true] {
        let b = signed(&p, Setup { spare_key, ..Default::default() }).await;
        let page = b.at("", "GET", "/enter", None).await.body;
        assert!(page.contains(if spare_key { "<body data-doors=\"account key\">" } else { "<body data-doors=\"account\">" }));
        let key = b.app.access.new_access_key().unwrap();
        let old = format!("{SESSION}={}", b.app.access.enter(&key).unwrap().unwrap());
        assert_eq!(b.at(&old, "GET", "/api/board", None).await.status, if spare_key { 200 } else { 401 }, "a session of the key");
        let r = b.at("", "POST", "/enter", Some(json!({ "key": key }))).await;
        if spare_key {
            let all = b.at(&session(&r), "GET", "/api/board?space=all", None).await.json();
            assert_eq!((all["me"].clone(), all["signIn"].as_bool(), all["spaces"].as_array().unwrap().len()), (Value::Null, Some(true), 2), "whoever has it is as good as an owner");
            assert_eq!(b.at(&session(&r), "GET", "/api/people", None).await.status, 200);
        } else {
            assert_eq!((r.status, r.json()["error"].as_str(), r.header("set-cookie")), (403, Some("no_access_key"), None));
            let form = raw(b.port, "POST", "/enter", &[("Host", NAME), ("Origin", "https://board.example"), ("Content-Type", "application/x-www-form-urlencoded")], Some(&format!("key={key}"))).await;
            assert_eq!(form.status, 403);
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn without_a_provider_everything_is_as_before() {
    let open = board(Setup::default()).await;
    let b = open.state().await;
    assert!(b.get("me").is_none() && b.get("signIn").is_none());
    let all = open.get("/api/board?space=all").await.json();
    assert!(all.get("me").is_none() && all.get("signIn").is_none());
    let locked = board(Setup { public: Some("https://board.example"), ..Default::default() }).await;
    let key = locked.app.access.new_access_key().unwrap();
    assert!(locked.at("", "GET", "/enter", None).await.body.contains("<body>"));
    // The doors are not there, and a visitor does not even learn that.
    assert_eq!((locked.at("", "GET", "/signin/back?state=x", None).await.status, locked.at("", "POST", "/signin", Some(json!({}))).await.status), (401, 401));
    assert_eq!((open.get("/signin/back?state=x").await.status, open.send("POST", "/signin", json!({})).await.status), (404, 404));
    let mine = session(&locked.at("", "POST", "/enter", Some(json!({ "key": key }))).await);
    assert_eq!(locked.at(&mine, "GET", "/api/board", None).await.status, 200);
    // People who are on the list from another day have no door, and their sessions do not work.
    locked.app.access.set_person(ANA, true, false, &[], By::Terminal).unwrap();
    let old = open_session(&locked.app.access, ANA);
    assert_eq!(locked.at(&format!("{SESSION}={old}"), "GET", "/api/board", None).await.status, 401);
    // Nobody gets on the list before there is a sign-in either, not even whoever has the key: they would be an owner on that day.
    let agent = locked.app.access.new_key("builder", false, "main").unwrap();
    let me = json!({ "email": "cy@example.com", "role": "owner" });
    for (method, path) in [("GET", "/api/people"), ("POST", "/api/people"), ("DELETE", "/api/people/ana@example.com"), ("DELETE", "/api/people/ana@example.com/account")] {
        let r = locked.at(&mine, method, path, (method != "GET").then(|| me.clone())).await;
        assert_eq!((r.status, r.json()["error"].as_str()), (404, Some("not_found")), "{method} {path}");
        assert_eq!((locked.at("", method, path, (method != "GET").then(|| me.clone())).await.status, locked.with_key(&agent, method, path, me.clone()).await.status), (401, 404));
    }
    assert_eq!(open.send("POST", "/api/people", me).await.status, 404);
    assert_eq!(locked.app.access.people().unwrap().iter().map(|p| p.email.as_str()).collect::<Vec<_>>(), [ANA]);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_address_that_was_given_to_somebody_else_does_not_open_the_board() {
    let p = provider().await;
    let b = signed(&p, Setup::default()).await;
    b.app.access.set_person("bo@example.com", false, false, &["studio".into()], By::Terminal).unwrap();
    let account = |sub: &str| {
        let sub = json!(sub);
        p.set(|o| o.claims = Box::new(move |c| c["sub"] = sub.clone()));
    };
    let release = async |cookie: &str, email: &str| raw(b.port, "DELETE", &format!("/api/people/{email}/account"), &[("Host", NAME), ("Cookie", cookie), OURS], None).await;
    account("first");
    let (one, ana) = (b.inside(&p, "bo@example.com").await, b.inside(&p, ANA).await);
    // The same account, as often as they want.
    b.inside(&p, "Bo@Example.com").await;
    // The names of accounts are compared to the letter.
    for other in ["second", "First", "first "] {
        account(other);
        refused(&b.come_in(&p, "bo@example.com").await, 403, "other_account", other);
    }
    assert_eq!(b.at(&one, "GET", "/api/board", None).await.status, 200, "whoever was in stays in");
    // Without a name there is nothing to keep.
    for none in [json!(null), json!(""), json!(7), json!("x".repeat(256))] {
        let what = none.to_string();
        p.set(|o| o.claims = Box::new(move |c| c["sub"] = none.clone()));
        refused(&b.come_in(&p, "bo@example.com").await, 403, "refused", &what);
    }
    // An owner lets go of it, and the sessions of the one before end there.
    let r = release(&ana, "bo@example.com").await;
    assert_eq!((r.status, r.json()["people"][1]["linked"].as_bool(), b.at(&one, "GET", "/api/board", None).await.status), (200, Some(false), 401));
    assert_eq!(release(&ana, "nobody@example.com").await.status, 404);
    account("second");
    let two = b.inside(&p, "bo@example.com").await;
    assert_eq!(release(&two, ANA).await.status, 403);
    account("first");
    refused(&b.come_in(&p, "bo@example.com").await, 403, "other_account", "the one before");
    // Off the list and on it again is a new person.
    b.app.access.remove_person("bo@example.com", By::Terminal).unwrap();
    b.app.access.set_person("bo@example.com", false, false, &["studio".into()], By::Terminal).unwrap();
    b.inside(&p, "bo@example.com").await;
}
