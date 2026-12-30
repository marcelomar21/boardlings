//! What each role gets from each door, and that a guest learns nothing about what is not theirs.
mod common;
use boardlings::people::By;
use boardlings::store::Actor;
use common::provider::*;
use common::*;
use serde_json::{json, Value};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const ANA: &str = "ana@example.com";
const BO: &str = "bo@example.com";
const CY: &str = "cy@example.com";

/// The board of `signed`, with a guest who opens only the studio.
async fn with_guest(s: Setup) -> (Board, Provider) {
    let p = provider().await;
    let b = signed(&p, s).await;
    b.app.access.set_person(BO, false, false, &["studio".into()], By::Board(None)).unwrap();
    (b, p)
}
/// Somebody who is in, without the way through the provider.
fn cookie(b: &Board, email: &str) -> String {
    format!("{SESSION}={}", open_session(&b.app.access, email))
}
/// Only the status: some answers never end.
async fn status(port: u16, method: &str, path: &str, who: &(&str, String), body: &str) -> u16 {
    let mut s = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let write = if method == "GET" { "" } else { "X-Boardlings: 1\r\nContent-Type: application/json\r\n" };
    let who = if who.1.is_empty() { String::new() } else { format!("{}: {}\r\n", who.0, who.1) };
    s.write_all(format!("{method} {path} HTTP/1.1\r\nHost: {NAME}\r\nConnection: close\r\n{who}{write}Content-Length: {}\r\n\r\n{body}", body.len()).as_bytes()).await.unwrap();
    let mut head = [0; 12];
    tokio::time::timeout(Duration::from_secs(20), s.read_exact(&mut head)).await.expect("no answer").unwrap();
    std::str::from_utf8(&head[9..]).unwrap().parse().unwrap()
}

/// Any answer but a refusal: the route itself has tests of its own.
const DOES: u16 = 0;
/// Method, path, body, and what comes of it for: nobody, an agent of the studio, a guest of the studio, an owner.
/// `{here}` is a new card of the studio, with the comment `{said}`, `{done}` one that is done, and `{there}` one of the main space.
/// `{door}` is a door of the studio, and `press` one of the main space.
const TABLE: &[(&str, &str, &str, [u16; 4])] = &[
    // Open to anyone.
    ("GET", "/health", "", [200, 200, 200, 200]),
    ("GET", "/enter", "", [200, 200, 200, 200]),
    ("GET", "/enter.js", "", [200, 200, 200, 200]),
    ("POST", "/enter", "{\"key\":\"x\"}", [403, 403, 403, 403]),
    ("POST", "/signin", "{}", [200, 200, 200, 200]),
    ("GET", "/signin/back?state=x&code=y", "", [400, 400, 400, 400]),
    // The page has no data. The same one goes to every person.
    ("GET", "/", "", [303, 200, 200, 200]),
    ("GET", "/app.js", "", [401, 200, 200, 200]),
    ("GET", "/people.js", "", [401, 200, 200, 200]),
    ("GET", "/board.db", "", [401, 404, 404, 404]),
    // Reading.
    ("GET", "/api/board", "", [401, 200, 200, 200]),
    ("GET", "/api/board?space=studio", "", [401, 200, 200, 200]),
    ("GET", "/api/board?space=main", "", [401, 404, 404, 200]),
    ("GET", "/api/board?space=nowhere", "", [401, 404, 404, 404]),
    ("GET", "/api/board?space=all", "", [401, 404, 200, 200]),
    ("GET", "/api/live", "", [401, 200, 200, 200]),
    ("GET", "/api/live?space=studio", "", [401, 200, 200, 200]),
    ("GET", "/api/live?space=main", "", [401, 404, 404, 200]),
    ("GET", "/api/live?space=all", "", [401, 404, 200, 200]),
    ("GET", "/api/archive?space=studio", "", [401, 200, 200, 200]),
    ("GET", "/api/archive?space=main", "", [401, 404, 404, 200]),
    ("GET", "/api/archive?space=all", "", [401, 404, 404, 404]),
    ("GET", "/api/queue?space=studio", "", [401, 200, 200, 200]),
    ("GET", "/api/queue?space=main", "", [401, 404, 404, 200]),
    ("GET", "/api/queue?space=all", "", [401, 404, 404, 404]),
    ("GET", "/api/rules?space=studio", "", [401, 200, 200, 200]),
    ("GET", "/api/rules?space=main", "", [401, 404, 404, 200]),
    ("GET", "/api/rules?space=all", "", [401, 404, 404, 404]),
    ("GET", "/api/cards/{here}/comments?space=studio", "", [401, 200, 200, 200]),
    ("GET", "/api/cards/{there}/comments?space=main", "", [401, 404, 404, 200]),
    ("GET", "/api/cards/{there}/comments?space=studio", "", [401, 404, 404, 404]),
    ("GET", "/api/cards/{here}/history?space=studio", "", [401, 200, 200, 200]),
    ("GET", "/api/cards/{there}/history?space=main", "", [401, 404, 404, 200]),
    ("GET", "/api/cards/{there}/history?space=studio", "", [401, 404, 404, 404]),
    // The queue is for whoever works from it. Before the cards below, so that this agent is not on one yet.
    ("POST", "/api/queue/take?space=studio", "{\"step\":\"x\"}", [401, 200, 403, 403]),
    ("POST", "/api/queue/take?space=main", "{\"step\":\"x\"}", [401, 404, 404, 403]),
    // Cards.
    ("POST", "/api/cards?space=studio", "{\"title\":\"x\"}", [401, 201, 201, 201]),
    ("POST", "/api/cards", "{\"title\":\"x\"}", [401, 201, 201, 201]),
    ("POST", "/api/cards?space=main", "{\"title\":\"x\"}", [401, 404, 404, 201]),
    ("POST", "/api/cards?space=all", "{\"title\":\"x\"}", [401, 404, 404, 404]),
    ("PATCH", "/api/cards/{here}?space=studio", "{\"title\":\"x\"}", [401, 200, 200, 200]),
    ("PATCH", "/api/cards/{there}?space=main", "{\"title\":\"x\"}", [401, 404, 404, 200]),
    ("PATCH", "/api/cards/{there}?space=studio", "{\"title\":\"x\"}", [401, 404, 404, 404]),
    ("DELETE", "/api/cards/{here}?space=studio", "", [401, 403, 200, 200]),
    ("DELETE", "/api/cards/{there}?space=main", "", [401, 404, 404, 200]),
    ("DELETE", "/api/cards/{there}?space=studio", "", [401, 404, 404, 404]),
    ("POST", "/api/cards/{here}/work?space=studio", "{\"step\":\"x\"}", [401, 200, 403, 403]),
    ("POST", "/api/cards/{there}/work?space=main", "{\"step\":\"x\"}", [401, 404, 404, 403]),
    ("DELETE", "/api/cards/{here}/work?space=studio", "", [401, 200, 200, 200]),
    ("DELETE", "/api/cards/{there}/work?space=main", "", [401, 404, 404, 200]),
    ("POST", "/api/cards/{here}/comments?space=studio", "{\"text\":\"x\"}", [401, 201, 201, 201]),
    ("POST", "/api/cards/{there}/comments?space=main", "{\"text\":\"x\"}", [401, 404, 404, 201]),
    ("POST", "/api/cards/{there}/comments?space=studio", "{\"text\":\"x\"}", [401, 404, 404, 404]),
    ("POST", "/api/cards/{done}/archive?space=studio", "", [401, 403, 200, 200]),
    ("POST", "/api/cards/{there}/archive?space=main", "", [401, 404, 404, 409]),
    ("POST", "/api/cards/{there}/archive?space=studio", "", [401, 403, 404, 404]),
    ("DELETE", "/api/cards/{done}/archive?space=studio", "", [401, 403, 200, 200]),
    ("DELETE", "/api/cards/{there}/archive?space=main", "", [401, 404, 404, 200]),
    ("DELETE", "/api/cards/{there}/archive?space=studio", "", [401, 403, 404, 404]),
    // Only for the owners.
    ("DELETE", "/api/cards/{here}/comments/{said}?space=studio", "", [401, 403, 403, 200]),
    ("DELETE", "/api/cards/{there}/comments/{said}?space=main", "", [401, 404, 404, 404]),
    ("POST", "/api/archive?space=studio", "", [401, 403, 403, 200]),
    ("POST", "/api/archive?space=main", "", [401, 404, 404, 200]),
    ("PATCH", "/api/rules?space=studio", "{\"proof\":false}", [401, 403, 403, 200]),
    ("PATCH", "/api/rules?space=main", "{\"proof\":false}", [401, 404, 404, 200]),
    ("PATCH", "/api/rules?space=studio", "{\"hiddenTags\":[\"x\"]}", [401, 403, 403, 200]),
    ("PATCH", "/api/rules?space=main", "{\"hiddenTags\":[\"x\"]}", [401, 404, 404, 200]),
    ("GET", "/api/doors?space=studio", "", [401, 403, 403, 200]),
    ("GET", "/api/doors?space=main", "", [401, 404, 404, 200]),
    ("POST", "/api/doors?space=studio", "{\"name\":\"new-here\"}", [401, 403, 403, 201]),
    ("POST", "/api/doors?space=main", "{\"name\":\"new-there\"}", [401, 404, 404, 201]),
    ("PATCH", "/api/doors/{door}?space=studio", "{\"perHour\":3}", [401, 403, 403, 200]),
    ("PATCH", "/api/doors/press?space=main", "{\"perHour\":3}", [401, 404, 404, 200]),
    ("DELETE", "/api/doors/{door}/left-out?space=studio", "", [401, 403, 403, 200]),
    ("DELETE", "/api/doors/press/left-out?space=main", "", [401, 404, 404, 200]),
    ("DELETE", "/api/doors/{door}?space=studio", "", [401, 403, 403, 200]),
    ("DELETE", "/api/doors/press?space=main", "", [401, 404, 404, 200]),
    // A door looks at its own password, whoever is there.
    ("POST", "/door/errors", "{\"fingerprint\":\"x\",\"title\":\"x\"}", [401, 401, 401, 401]),
    ("GET", "/door/errors", "", [404, 404, 404, 404]),
    ("POST", "/api/demo?space=studio", "{\"on\":false}", [401, 403, 403, 200]),
    ("GET", "/api/people", "", [401, 403, 403, 200]),
    ("POST", "/api/people", "{\"email\":\"dee@example.com\",\"role\":\"owner\"}", [401, 403, 403, 200]),
    ("DELETE", "/api/people/cy@example.com/account", "", [401, 403, 403, 200]),
    ("DELETE", "/api/people/cy@example.com", "", [401, 403, 403, 200]),
    ("GET", "/api/t3/projects", "", [401, 403, 403, 200]),
    ("POST", "/api/t3/projects", "{\"id\":\"x\",\"space\":\"studio\"}", [401, 403, 403, DOES]),
    ("POST", "/api/t3/find", "{\"origin\":1}", [401, 403, 403, 422]),
    ("POST", "/api/t3/connect", "{}", [401, 403, 403, DOES]),
    ("POST", "/api/t3/disconnect", "{}", [401, 403, 403, 200]),
    ("GET", "/t3/callback?state=x", "", [401, 400, 403, 400]),
    // Only for an agent.
    ("POST", "/mcp", "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}", [401, 200, 401, 401]),
    ("GET", "/mcp", "", [401, 405, 405, 405]),
    // A person signs out. An agent has nothing to sign out of.
    ("POST", "/api/leave", "{}", [401, 403, 204, 204]),
    ("POST", "/api/leave", "{\"everywhere\":true}", [401, 403, 204, 204]),
    // What does not exist looks closed to whoever may not look.
    ("GET", "/api/nothing", "", [401, 404, 403, 404]),
    ("POST", "/api/board", "{}", [401, 404, 403, 404]),
];

#[tokio::test(flavor = "multi_thread")]
async fn every_route_for_every_role() {
    let (b, _) = with_guest(Setup::default()).await;
    let key = b.app.access.new_key("printer", false, "studio").unwrap();
    // Every route the server has is in the table, with every method, so a new one cannot be forgotten here.
    let (source, terms) = (include_str!("../src/http.rs"), boardlings::door::Terms::default());
    b.app.access.new_door("press", "main", terms).unwrap();
    let mut found = 0;
    for r in source[source.find("pub fn routes").unwrap()..].split(".route(").skip(1) {
        let (route, does) = r.split_once(',').unwrap();
        let route = match route.trim().trim_matches('"') {
            "signin::START" => boardlings::signin::START,
            "signin::BACK" => boardlings::signin::BACK,
            r => r,
        };
        let fits = |path: &str| {
            let (a, b): (Vec<_>, Vec<_>) = (route.split('/').collect(), path.split('?').next().unwrap().split('/').collect());
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| *a == b || a.starts_with('{'))
        };
        for (word, method) in [("get(", "GET"), ("post(", "POST"), ("patch(", "PATCH"), ("delete(", "DELETE")] {
            if does.contains(word) {
                found += 1;
                assert!(TABLE.iter().any(|t| t.0 == method && fits(t.1)), "{method} {route} is not in the table");
            }
        }
    }
    assert!(found > 30, "{found}");

    let mut wrong = vec![];
    for (method, path, body, want) in TABLE {
        for (n, role) in ["nobody", "agent", "guest", "owner"].iter().enumerate() {
            let card = |space: &str, column: &str| b.app.spaces.get(space).unwrap().store.create(&Actor::You, &json!({ "title": "A card", "column": column })).unwrap().id;
            let here = card("studio", "next");
            let said = b.app.spaces.get("studio").unwrap().store.comment(&Actor::You, &here, &json!({ "text": "A comment" })).unwrap()["id"].to_string();
            let path = path.replace("{here}", &here).replace("{said}", &said).replace("{done}", &card("studio", "done")).replace("{there}", &card("main", "next")).replace("{door}", "shop");
            if b.app.access.door("shop", None).is_err() {
                b.app.access.new_door("shop", "studio", terms).unwrap();
            }
            b.app.access.set_person(CY, false, false, &["main".into()], By::Terminal).unwrap();
            let who = match *role {
                "nobody" => ("Cookie", String::new()),
                "agent" => ("Authorization", format!("Bearer {key}")),
                "guest" => ("Cookie", cookie(&b, BO)),
                _ => ("Cookie", cookie(&b, ANA)),
            };
            let got = status(b.port, method, &path, &who, body).await;
            if if want[n] == DOES { [401, 403].contains(&got) } else { got != want[n] } {
                wrong.push(format!("{method} {path} for {role}: {got}, not {}", want[n]));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A program that reports errors has no account. Its password goes on being enough for that, and for nothing else.
#[tokio::test(flavor = "multi_thread")]
async fn a_door_takes_errors_without_a_session_and_opens_nothing_else() {
    let (b, _) = with_guest(Setup::default()).await;
    let (ana, bo) = (cookie(&b, ANA), cookie(&b, BO));
    let made = b.at(&ana, "POST", "/api/doors?space=studio", Some(json!({ "name": "shop" }))).await;
    let bearer = format!("Bearer {}", made.json()["password"].as_str().unwrap());
    let report = json!({ "fingerprint": "pay", "title": "The payment took too long" }).to_string();
    let knock = async |more: &[(&str, &str)]| {
        let head = [&[("Host", NAME), ("Content-Type", "application/json")][..], more].concat();
        raw(b.port, "POST", "/door/errors", &head, Some(&report)).await
    };
    for more in [&[("Authorization", bearer.as_str())][..], &[("Authorization", bearer.as_str()), ("Cookie", bo.as_str())]] {
        let r = knock(more).await;
        assert_eq!((r.status, r.body.as_str()), (202, "{\"ok\":true}"));
        assert!(!r.head.to_lowercase().contains("set-cookie"), "{}", r.head);
    }
    // No session opens it, not even the one of an owner.
    for more in [&[][..], &[("Cookie", ana.as_str())], &[("Cookie", ana.as_str()), ("Authorization", "Bearer bd_made-up")]] {
        assert_eq!(knock(more).await.json()["error"], "bad_password", "{more:?}");
    }
    // And its password is good for no other address, alone or next to a session.
    let here = b.at(&ana, "GET", "/api/board?space=studio", None).await.json()["cards"][0].clone();
    assert_eq!((&here["door"]["name"], &here["door"]["times"]), (&json!("shop"), &json!(2)));
    let id = here["id"].as_str().unwrap();
    let mut tried = 0;
    for (method, path, body, want) in TABLE.iter().filter(|t| t.3[0] == 401 && !t.1.starts_with("/door/")) {
        let path = path.replace("{here}", id).replace("{there}", id).replace("{done}", id).replace("{said}", "1").replace("{door}", "shop");
        assert_eq!(status(b.port, method, &path, &("Authorization", bearer.clone()), body).await, want[0], "{method} {path}");
        tried += 1;
    }
    assert!(tried > 60, "{tried}");
    let both = raw(b.port, "GET", "/api/board", &[("Host", NAME), ("Cookie", &ana), ("Authorization", &bearer)], None).await;
    assert_eq!((both.status, both.json()["error"].as_str()), (401, Some("bad_key")), "a wrong key never falls back to the session");
    assert_eq!(b.at(&ana, "GET", "/api/board?space=studio", None).await.json()["cards"], json!([here]), "nothing of that did anything");
}

/// Past the name on a card, a guest does not hear that there are doors: not by a refusal, a notice or an event.
#[tokio::test(flavor = "multi_thread")]
async fn a_guest_learns_nothing_about_the_doors() {
    let (b, _) = with_guest(Setup { background: true, ..Default::default() }).await;
    let (ana, bo) = (cookie(&b, ANA), cookie(&b, BO));
    let mut passwords = vec![];
    for (name, space) in [("shop", "studio"), ("press", "main")] {
        let r = b.at(&ana, "POST", &format!("/api/doors?space={space}"), Some(json!({ "name": name, "perHour": 1 }))).await;
        assert_eq!((r.status, &r.json()["door"]["perHour"]), (201, &json!(1)), "{}", r.body);
        passwords.push(r.json()["password"].as_str().unwrap().to_string());
    }
    // Every way to them is the same answer as an address that does not exist.
    for (method, path, body) in [
        ("GET", "/api/doors", None),
        ("GET", "/api/doors?space=studio", None),
        ("POST", "/api/doors", Some(json!({ "name": "mine" }))),
        ("POST", "/api/doors", Some(json!({ "name": "shop" }))),
        ("PATCH", "/api/doors/shop", Some(json!({ "perHour": 1000 }))),
        ("PATCH", "/api/doors/nobody", Some(json!({ "perHour": 1000 }))),
        ("DELETE", "/api/doors/shop", Some(json!({}))),
        ("DELETE", "/api/doors/shop/left-out", Some(json!({}))),
        ("GET", "/api/doors?space=main", None),
        ("GET", "/api/doors?space=nowhere", None),
    ] {
        let nothing = path.replace("/doors", "/made-up");
        let (one, other) = (b.at(&bo, method, path, body.clone()).await, b.at(&bo, method, &nothing, body).await);
        assert_eq!((one.status, &one.body), (other.status, &other.body), "{method} {path}");
        let want = if path.contains("space=main") || path.contains("nowhere") { "no_space" } else { "owner_only" };
        assert_eq!(one.json()["error"], want, "{method} {path}");
    }
    let mut doors: Vec<_> = b.app.access.doors().unwrap().into_iter().map(|d| (d.name, d.per_hour)).collect();
    doors.sort();
    assert_eq!(doors, [("press".to_string(), 1), ("shop".to_string(), 1)], "and it did nothing");

    let start = b.at(&bo, "GET", "/api/board?space=studio", None).await.json()["seq"].clone();
    let (mut his, mut every, mut hers) = (line(&b, &bo, "studio").await, line(&b, &bo, "all").await, line(&b, &ana, "studio").await);
    for password in &passwords {
        for want in [202, 429, 429] {
            assert_eq!(b.with_key(password, "POST", "/door/errors", json!({ "fingerprint": "pay", "title": "The payment took too long" })).await.status, want);
        }
    }
    assert!(hers.until("\"left_out\"").await.contains("\"shop\""));
    b.at(&ana, "POST", "/api/cards?space=studio", Some(json!({ "title": "Water the plants" }))).await;
    // The card came, and said which door. That something was left out did not.
    let silent = |text: &str| assert!(!text.contains("left_out") && !text.contains("leftOut") && !text.contains("perHour") && !text.contains("press"), "{text}");
    for l in [&mut his, &mut every] {
        let heard = l.until("Water the plants").await;
        assert!(heard.contains("\"door\":{") && heard.contains("The payment took too long"), "{heard}");
        silent(&heard);
    }
    // Also to a page that was away.
    let mut late = Live::open_as(b.port, &format!("/api/live?space=studio&since={start}"), &head(&bo)).await;
    let heard = late.until("Water the plants").await;
    assert!(heard.contains("The payment took too long"));
    silent(&heard);
    for path in ["/api/board", "/api/board?space=studio", "/api/board?space=all"] {
        let r = b.at(&bo, "GET", path, None).await;
        assert_eq!(r.json()["cards"].as_array().unwrap().iter().filter(|c| c["door"]["name"] == "shop").count(), 1);
        silent(&r.body);
    }
    let left = b.at(&ana, "GET", "/api/board?space=all", None).await.json()["leftOut"].clone();
    assert_eq!((&left["studio"][0]["door"], &left["studio"][0]["count"], &left["main"][0]["door"]), (&json!("shop"), &json!(2), &json!("press")));

    // The card is as any other of the space, and says that nobody here wrote it.
    let id = b.at(&bo, "GET", "/api/board", None).await.json()["cards"].as_array().unwrap().iter().find(|c| c["door"].is_object()).unwrap()["id"].as_str().unwrap().to_string();
    assert_eq!(b.at(&bo, "POST", &format!("/api/cards/{id}/comments"), Some(json!({ "text": "Again?" }))).await.status, 201);
    assert_eq!(b.at(&bo, "GET", &format!("/api/cards/{id}/history"), None).await.json()["history"][0]["who"], json!({ "kind": "door", "name": "shop" }));
    // An owner ends it, and it stops at once.
    assert_eq!(b.at(&ana, "DELETE", "/api/doors/shop?space=studio", Some(json!({}))).await.status, 200);
    assert_eq!(b.with_key(&passwords[0], "POST", "/door/errors", json!({ "fingerprint": "pay", "title": "x" })).await.status, 401);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_guest_does_not_know_that_there_are_other_spaces() {
    let (b, _) = with_guest(Setup { background: true, ..Default::default() }).await;
    let (ana, bo) = (cookie(&b, ANA), cookie(&b, BO));
    for (space, title) in [("main", "Pick the paper"), ("studio", "Water the plants")] {
        assert_eq!(b.at(&ana, "POST", &format!("/api/cards?space={space}"), Some(json!({ "title": title }))).await.status, 201);
    }
    let key = b.app.access.new_key("faraway-agent", false, "main").unwrap();
    let there = b.at(&ana, "GET", "/api/board?space=main", None).await.json()["cards"][0]["id"].as_str().unwrap().to_string();
    assert_eq!(b.with_key(&key, "POST", &format!("/api/cards/{there}/work"), json!({ "step": "faraway step" })).await.status, 200);
    let secrets = ["Pick the paper", "main", "Main", "faraway", there.as_str(), ANA, "https://"];
    let mut before = vec![];
    for path in ["/api/board", "/api/board?space=studio", "/api/board?space=all"] {
        let r = b.at(&bo, "GET", path, None).await;
        assert!(r.body.contains("Water the plants") && !secrets.iter().any(|s| r.body.contains(s)), "{path} {}", r.body);
        let v = r.json();
        assert_eq!((v["me"].clone(), v["t3"].clone()), (json!({ "email": BO, "role": "guest", "t3": false }), Value::Null));
        before.push(v);
    }
    assert_eq!(before[2]["spaces"], json!([{ "id": "studio", "name": "Studio", "demo": false, "broken": false }]));
    // One that exists and one that does not are the same answer, to the letter.
    for (method, path, body) in [("GET", "/api/board?space=", None), ("GET", "/api/live?space=", None), ("POST", "/api/cards?space=", Some(json!({ "title": "x" })))] {
        let (one, other) = (b.at(&bo, method, &format!("{path}main"), body.clone()).await, b.at(&bo, method, &format!("{path}made-up"), body).await);
        assert_eq!((one.status, &one.body), (404, &other.body), "{path}");
        assert_eq!(one.head.replace(|c: char| c.is_ascii_digit(), ""), other.head.replace(|c: char| c.is_ascii_digit(), ""));
    }
    let (one, other) = (b.at(&bo, "PATCH", &format!("/api/cards/{there}"), Some(json!({ "title": "x" }))).await, b.at(&bo, "PATCH", "/api/cards/made-up", Some(json!({ "title": "x" }))).await);
    assert_eq!((one.status, one.body), (404, other.body));

    // The open line, while everything happens in the space of the others and to the list of spaces.
    let (seq, list) = (&before[2]["seq"], before[2]["list"].as_str().unwrap());
    let mut live = Live::open_as(b.port, &format!("/api/live?space=all&since=studio:{}&list={list}", seq["studio"]), &head(&bo)).await;
    b.at(&ana, "POST", "/api/cards?space=main", Some(json!({ "title": "Another faraway one" }))).await;
    boardlings::spaces::create(&b.dir.0, &b.app.access, "Hidden garden").unwrap();
    tokio::time::sleep(Duration::from_millis(1300)).await;
    b.app.access.rename_space("main", "Hidden name").unwrap();
    tokio::time::sleep(Duration::from_millis(1300)).await;
    let after = b.at(&bo, "GET", "/api/board?space=all", None).await.json();
    assert_eq!((&after["list"], &after["spaces"], &after["seq"]), (&before[2]["list"], &before[2]["spaces"], &before[2]["seq"]), "not even a mark that changes");
    b.at(&ana, "POST", "/api/cards?space=studio", Some(json!({ "title": "The visible one" }))).await;
    let heard = live.until("The visible one").await;
    assert!(!heard.contains("reload") && !heard.contains("idden") && !heard.contains("main"), "{heard}");
    // The name of their own space is news.
    b.app.access.rename_space("studio", "Atelier").unwrap();
    live.until("reload").await;
}
fn head(cookie: &str) -> String {
    format!("Host: {NAME}\r\nCookie: {cookie}\r\n")
}
/// An open line, as the page asks for it: from what it just read. Without that the server would end it at once, and a test that waits for the
/// end would see nothing. `space`: `all`, or one of them.
async fn line(b: &Board, cookie: &str, space: &str) -> Live {
    let read = b.at(cookie, "GET", &format!("/api/board?space={space}"), None).await.json();
    let since = match &read["seq"] {
        Value::Object(all) => all.iter().map(|(id, n)| format!("{id}:{n}")).collect::<Vec<_>>().join(","),
        n => n.to_string(),
    };
    let list = read["list"].as_str().map(|l| format!("&list={l}")).unwrap_or_default();
    let mut l = Live::open_as(b.port, &format!("/api/live?space={space}&since={since}{list}"), &head(cookie)).await;
    l.stays().await;
    l
}

#[tokio::test(flavor = "multi_thread")]
async fn conversations_only_reach_a_guest_who_may_see_them() {
    let f = t3_code().await;
    f.set(|f| f.threads = vec![thread("plants", "running", json!({})), thread("poster", "running", json!({ "projectId": "p2", "title": "Autumn poster" }))]);
    let p = provider().await;
    let b = signed(&p, Setup { t3: Some(f.port), background: true, ..Default::default() }).await;
    let ana = cookie(&b, ANA);
    b.app.access.send_project("p2", "studio").unwrap();
    b.app.access.set_person(BO, false, false, &["studio".into()], By::Board(None)).unwrap();
    b.app.access.set_person(CY, false, true, &["studio".into()], By::Board(None)).unwrap();
    let r = b.at(&ana, "POST", "/api/t3/connect", Some(json!({}))).await;
    assert_eq!(r.status, 200, "{}", r.body);
    assert_eq!(b.at(&ana, "GET", &f.approve(r.json()["url"].as_str().unwrap()), None).await.status, 200);
    let mut all = json!({});
    for _ in 0..300 {
        all = b.at(&ana, "GET", "/api/board?space=all", None).await.json();
        if all["cards"].as_array().unwrap().len() == 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!((all["cards"].as_array().unwrap().len(), all["t3"]["threads"].as_i64()), (2, Some(2)));
    let (bo, cy) = (cookie(&b, BO), cookie(&b, CY));
    for path in ["/api/board", "/api/board?space=all"] {
        let r = b.at(&bo, "GET", path, None).await;
        assert!(r.json()["cards"] == json!([]) && r.json()["t3"].is_null() && !r.body.contains("t3-") && !r.body.contains("poster"), "{}", r.body);
        let r = b.at(&cy, "GET", path, None).await.json();
        assert_eq!((r["cards"].as_array().unwrap().len(), r["t3"]["threads"].as_i64(), r["cards"][0]["title"].as_str()), (1, Some(1), Some("Autumn poster")), "{r:#}");
    }
    for (who, want) in [(&bo, 404), (&cy, 409)] {
        assert_eq!(b.at(who, "PATCH", "/api/cards/t3-poster?space=studio", Some(json!({ "title": "x" }))).await.status, want);
    }
    // One that came to rest, in the drawer of the stopped ones. Not even how many there are reaches who may not see them.
    f.set(|f| f.threads.push(thread("old", "completed", json!({ "projectId": "p2", "title": "Old poster" }))));
    let rests = async |who: &str| b.at(who, "GET", "/api/board?space=studio", None).await.json()["cards"].as_array().unwrap().iter().filter(|c| c["resting"] == true).count();
    for _ in 0..300 {
        if rests(&ana).await == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!((rests(&ana).await, rests(&cy).await, rests(&bo).await), (1, 1, 0));
    for path in ["/api/board", "/api/board?space=all", "/api/archive", "/api/archive?search=poster", "/api/queue"] {
        let r = b.at(&bo, "GET", path, None).await;
        assert!(r.status == 200 && r.json()["cards"] == json!([]) && r.json().get("total").is_none_or(|n| n == 0) && !r.body.contains("t3-") && !r.body.contains("oster"), "{path}: {}", r.body);
    }
    // By its id, each way answers as for a card that never was.
    for id in ["t3-poster", "t3-old"] {
        for (method, more, body) in [
            ("PATCH", "", Some(json!({ "note": "x" }))),
            ("DELETE", "", Some(json!({}))),
            ("GET", "/comments", None),
            ("POST", "/comments", Some(json!({ "text": "x" }))),
            ("GET", "/history", None),
            ("POST", "/archive", Some(json!({}))),
            ("DELETE", "/archive", Some(json!({}))),
            ("DELETE", "/work", Some(json!({}))),
        ] {
            let (one, never) = (b.at(&bo, method, &format!("/api/cards/{id}{more}"), body.clone()).await, b.at(&bo, method, &format!("/api/cards/nobody{more}"), body.clone()).await);
            assert_eq!((one.status, one.body), (404, never.body), "{method} {id}{more}");
        }
    }
    for path in ["comments", "history"] {
        assert_eq!(b.at(&cy, "GET", &format!("/api/cards/t3-poster/{path}"), None).await.status, 200, "{path}");
    }
    let seq = b.at(&bo, "GET", "/api/board", None).await.json()["seq"].clone();
    let (mut sees, mut does_not) = (Live::open_as(b.port, &format!("/api/live?since={seq}"), &head(&cy)).await, Live::open_as(b.port, &format!("/api/live?since={seq}"), &head(&bo)).await);
    f.set(|f| f.threads[1]["title"] = json!("Winter poster"));
    sees.until("Winter poster").await;
    b.at(&ana, "POST", "/api/cards?space=studio", Some(json!({ "title": "By hand" }))).await;
    let heard = does_not.until("By hand").await;
    assert!(!heard.contains("poster"), "{heard}");
    // The owner changes their mind, and the open board reads everything again.
    b.at(&ana, "POST", "/api/people", Some(json!({ "email": CY, "role": "guest", "spaces": ["studio"], "t3": false }))).await;
    assert!(sees.rest().await.contains("event: reload"));
    assert!(!b.at(&cy, "GET", "/api/board", None).await.body.contains("poster"));
}

/// The owners always settle it, and so does the guest that the space names. Another guest does not, by any way, and nobody but an owner
/// says whose it is.
#[tokio::test(flavor = "multi_thread")]
async fn what_only_the_person_settles_is_for_the_owners_and_for_who_the_space_names() {
    let (b, _) = with_guest(Setup::default()).await;
    let guest = |email: &str| b.app.access.set_person(email, false, false, &["studio".into()], By::Board(None)).unwrap();
    guest(CY);
    let (ana, bo, cy) = (cookie(&b, ANA), cookie(&b, BO), cookie(&b, CY));
    let ask = async |who: &str, method: &str, path: &str, body: Value| {
        let r = b.at(who, method, &format!("{path}?space=studio"), Some(body)).await;
        (r.status, r.json())
    };
    let theirs = json!({ "title": "Sign the lease", "assignee": "Cy", "tags": ["needs-cy"] });
    let new = async || format!("/api/cards/{}", ask(&ana, "POST", "/api/cards", theirs.clone()).await.1["id"].as_str().unwrap());
    let yours = async |who: &str| {
        let r = b.at(who, "GET", "/api/rules?space=studio", None).await.json();
        assert_eq!(b.at(who, "GET", "/api/board?space=studio", None).await.json()["rules"], r);
        assert_eq!(b.at(who, "GET", "/api/board?space=all", None).await.json()["rules"]["studio"], r);
        r["yours"].clone()
    };
    for (who, status) in [(&bo, 403), (&cy, 403), (&ana, 200)] {
        assert_eq!(ask(who, "PATCH", "/api/rules", json!({ "owner": "Cy", "personTag": "needs-cy" })).await.0, status);
    }
    assert_eq!((yours(&ana).await, yours(&bo).await, yours(&cy).await), (Value::Null, json!(false), json!(true)));

    let card = new().await;
    let before = ask(&ana, "PATCH", &card, json!({ "note": "Read it first" })).await.1;
    assert_eq!((before["column"].as_str(), before["why"].as_str()), (Some("you"), Some("only_you")));
    for body in [
        json!({ "column": "done" }),
        json!({ "column": "done", "proof": "Signed" }),
        json!({ "column": "next" }),
        json!({ "column": "working" }),
        json!({ "column": "waiting" }),
        json!({ "waitingFor": "Bia" }),
        json!({ "tags": [] }),
        json!({ "tags": ["other"], "column": "you" }),
        json!({ "assignee": "Bo" }),
        json!({ "assignee": null }),
        json!({ "proof": "Signed" }),
    ] {
        let (status, r) = ask(&bo, "PATCH", &card, body.clone()).await;
        assert_eq!((status, r["error"].as_str()), (409, Some("only_you")), "{body}");
    }
    assert_eq!(ask(&bo, "DELETE", &card, json!({})).await.1["error"], "only_you");
    let now = b.at(&ana, "GET", "/api/board?space=studio", None).await.json();
    assert_eq!(find(&now, before["id"].as_str().unwrap()), &before, "nothing of it changed");
    // What helps the person is welcome, and leaves it theirs.
    assert_eq!(ask(&bo, "POST", &format!("{card}/comments"), json!({ "text": "Page 3 is missing" })).await.0, 201);
    let (status, c) = ask(&bo, "PATCH", &card, json!({ "note": "Page 3 came", "column": "you" })).await;
    assert_eq!((status, c["why"].as_str(), c["note"].as_str()), (200, Some("only_you"), Some("Page 3 came")));
    // A new one is not a way around it.
    let mut done = theirs.clone();
    done["column"] = json!("done");
    let c = ask(&bo, "POST", "/api/cards", done.clone()).await.1;
    assert_eq!((c["column"].as_str(), c["why"].as_str()), (Some("you"), Some("only_you")));
    assert_eq!(ask(&cy, "POST", "/api/cards", done).await.1["column"], "done");

    // The one it names, and an owner.
    for who in [&cy, &ana] {
        assert_eq!(ask(who, "PATCH", &card, json!({ "column": "done" })).await.1["column"], "done");
        assert_eq!(ask(who, "PATCH", &card, json!({ "column": "you" })).await.1["why"], "only_you");
        assert_eq!(ask(who, "DELETE", &new().await, json!({})).await.0, 200);
    }
    // Passed on by them, it is like any other.
    assert_eq!(ask(&cy, "PATCH", &card, json!({ "column": "next" })).await.1["column"], "next");
    assert_eq!(ask(&bo, "PATCH", &card, json!({ "column": "done" })).await.1["column"], "done");

    // With two people of that name, nobody knows who is meant. The whole address does.
    guest("cy@example.org");
    let card = new().await;
    assert_eq!((yours(&cy).await, ask(&cy, "PATCH", &card, json!({ "column": "done" })).await.1["error"].as_str()), (json!(false), Some("only_you")));
    assert_eq!(ask(&ana, "PATCH", "/api/rules", json!({ "owner": CY })).await.0, 200);
    assert_eq!(ask(&ana, "PATCH", &card, json!({ "assignee": CY })).await.1["why"], "only_you");
    assert_eq!((yours(&cy).await, ask(&bo, "PATCH", &card, json!({ "column": "done" })).await.0), (json!(true), 409));
    assert_eq!(ask(&cy, "PATCH", &card, json!({ "column": "done" })).await.0, 200);
}

/// Which tags stay off the closed cards is one more rule of the space: an owner writes it, also where a guest is the person of the space,
/// and a guest reads the ones of their spaces.
#[tokio::test(flavor = "multi_thread")]
async fn the_tags_left_out_are_for_an_owner_to_change_and_reach_whoever_opens_the_space() {
    let (b, _) = with_guest(Setup { background: true, ..Default::default() }).await;
    b.app.access.set_person(CY, false, false, &["studio".into()], By::Board(None)).unwrap();
    let (ana, bo, cy) = (cookie(&b, ANA), cookie(&b, BO), cookie(&b, CY));
    let set = async |who: &str, space: &str, body: Value| {
        let r = b.at(who, "PATCH", &format!("/api/rules?space={space}"), Some(body)).await;
        (r.status, r.json())
    };
    for (space, body) in [("studio", json!({ "hiddenTags": ["size-*"], "owner": "Cy", "personTag": "needs-cy" })), ("main", json!({ "hiddenTags": ["secret-*"] }))] {
        assert_eq!(set(&ana, space, body).await.0, 200);
    }
    let tags = json!(["size-a4", "paper"]);
    assert_eq!(b.at(&ana, "POST", "/api/cards?space=studio", Some(json!({ "title": "Sign", "tags": tags }))).await.status, 201);

    for (who, yours) in [(&bo, false), (&cy, true)] {
        for body in [json!({ "hiddenTags": ["paper"] }), json!({ "hiddenTags": [] }), json!({ "hiddenTags": null }), json!({ "hiddenTags": "x" })] {
            let (status, r) = set(who, "studio", body.clone()).await;
            assert_eq!((status, r["error"].as_str()), (403, Some("owner_only")), "{body}");
        }
        // One of a space of others is the answer of a space that is not there.
        assert_eq!(set(who, "main", json!({ "hiddenTags": [] })).await, set(who, "nowhere", json!({ "hiddenTags": [] })).await);
        for path in ["/api/rules", "/api/rules?space=studio", "/api/board", "/api/board?space=studio", "/api/board?space=all"] {
            let r = b.at(who, "GET", path, None).await;
            let (v, alone) = (r.json(), path.starts_with("/api/rules"));
            let rules = match path {
                _ if alone => &v,
                "/api/board?space=all" => &v["rules"]["studio"],
                _ => &v["rules"],
            };
            assert_eq!((&rules["hiddenTags"], &rules["yours"]), (&json!(["size-*"]), &json!(yours)), "{path}");
            assert!(!r.body.contains("secret-"), "{path} {}", r.body);
            assert!(alone || v["cards"][0]["tags"] == tags, "the card has them all, for whoever opens it: {path}");
        }
    }
    let read = b.at(&ana, "GET", "/api/board?space=all", None).await.json()["rules"].clone();
    assert_eq!((&read["studio"]["hiddenTags"], &read["main"]["hiddenTags"]), (&json!(["size-*"]), &json!(["secret-*"])), "no refusal changed anything");

    // An open page hears of a change in its space, and of none in the others.
    let mut l = line(&b, &bo, "all").await;
    assert_eq!(set(&ana, "main", json!({ "hiddenTags": ["secret-too"] })).await.0, 200);
    b.at(&ana, "POST", "/api/cards?space=studio", Some(json!({ "title": "Water the plants" }))).await;
    let heard = l.until("Water the plants").await;
    assert!(!heard.contains("reset") && !heard.contains("reload") && !heard.contains("secret"), "{heard}");
    assert_eq!(set(&ana, "studio", json!({ "hiddenTags": ["paper"] })).await.1["hiddenTags"], json!(["paper"]));
    l.until("\"reset\"").await;
    assert_eq!(b.at(&bo, "GET", "/api/rules", None).await.json()["hiddenTags"], json!(["paper"]));
}

#[tokio::test(flavor = "multi_thread")]
async fn whoever_is_removed_stops_receiving_at_once() {
    let (b, p) = with_guest(Setup { background: true, ..Default::default() }).await;
    let ana = cookie(&b, ANA);
    // On the board, with two devices open.
    let (one, two) = (b.inside(&p, BO).await, b.inside(&p, BO).await);
    let lines = (line(&b, &one, "all").await, line(&b, &two, "studio").await);
    let r = b.at(&ana, "DELETE", "/api/people/bo%40example.com", None).await;
    assert_eq!(r.status, 403, "without our header");
    let r = raw(b.port, "DELETE", "/api/people/bo%40example.com", &[("Host", NAME), ("Cookie", &ana), OURS], None).await;
    assert_eq!((r.status, r.json()["people"].as_array().unwrap().len()), (200, 1));
    // Both close by themselves: nothing has happened on the board since.
    let t = std::time::Instant::now();
    lines.0.rest().await;
    lines.1.rest().await;
    assert!(t.elapsed() < Duration::from_secs(3));
    for c in [&one, &two] {
        assert_eq!(b.at(c, "GET", "/api/board", None).await.status, 401);
    }
    assert_eq!(b.come_in(&p, BO).await.status, 403);
    // Back on the list, the old sessions stay closed.
    b.app.access.set_person(BO, false, false, &["studio".into()], By::Board(None)).unwrap();
    assert_eq!(b.at(&one, "GET", "/api/board", None).await.status, 401);

    // From the terminal: another program, with its own connection to the same file.
    let terminal = boardlings::access::Access::open(Some(&b.dir.0.join("board.db"))).unwrap();
    let bo = cookie(&b, BO);
    let l = line(&b, &bo, "studio").await;
    terminal.remove_person(BO, By::Terminal).unwrap();
    // The very next event, without waiting for the board to look at the list.
    b.at(&ana, "POST", "/api/cards?space=studio", Some(json!({ "title": "After the command" }))).await;
    assert!(!l.rest().await.contains("After the command"));
    // And with no event at all.
    b.app.access.set_person(BO, false, false, &["studio".into()], By::Board(None)).unwrap();
    tokio::time::sleep(Duration::from_millis(1100)).await;
    let l = line(&b, &cookie(&b, BO), "studio").await;
    let t = std::time::Instant::now();
    terminal.remove_person(BO, By::Terminal).unwrap();
    l.rest().await;
    assert!(t.elapsed() < Duration::from_secs(3));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_guest_loses_only_the_space_that_closed() {
    let (b, _) = with_guest(Setup { background: true, ..Default::default() }).await;
    let (ana, bo) = (cookie(&b, ANA), cookie(&b, BO));
    let set = async |spaces: Value| b.at(&ana, "POST", "/api/people", Some(json!({ "email": BO, "role": "guest", "spaces": spaces }))).await.status;
    let sees = async || b.at(&bo, "GET", "/api/board?space=all", None).await.json()["spaces"].as_array().unwrap().iter().map(|s| s["id"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(set(json!(["studio", "main"])).await, 200);
    assert_eq!(sees().await, ["main", "studio"]);
    let l = line(&b, &bo, "all").await;
    assert_eq!(set(json!(["main"])).await, 200);
    assert!(l.rest().await.contains("reload"));
    assert_eq!((sees().await, b.at(&bo, "GET", "/api/board?space=studio", None).await.status), (vec!["main".to_string()], 404));
    // Their only space is deleted: they stay in, and see an empty board.
    assert_eq!(set(json!(["studio"])).await, 200);
    b.app.access.delete_space("studio").unwrap();
    assert!(sees().await.is_empty());
    assert_eq!((b.at(&bo, "GET", "/api/board", None).await.status, b.at(&bo, "POST", "/api/cards", Some(json!({ "title": "x" }))).await.status), (404, 404));
    // Becoming an owner needs no new sign-in.
    assert_eq!(b.at(&ana, "POST", "/api/people", Some(json!({ "email": BO, "role": "owner" }))).await.status, 200);
    assert_eq!(sees().await, ["main"]);
    assert_eq!(b.at(&bo, "GET", "/api/people", None).await.status, 200);
}

#[tokio::test(flavor = "multi_thread")]
async fn signs_out_of_one_device_or_of_all() {
    let (b, p) = with_guest(Setup { spare_key: true, ..Default::default() }).await;
    let key = b.app.access.new_access_key().unwrap();
    let spare = async || session(&b.at("", "POST", "/enter", Some(json!({ "key": key }))).await);
    let (one, two, three) = (b.inside(&p, ANA).await, b.inside(&p, ANA).await, b.inside(&p, ANA).await);
    let (bo, with_key, with_key_too) = (b.inside(&p, BO).await, spare().await, spare().await);
    let is_in = async |c: &str| b.at(c, "GET", "/api/board", None).await.status == 200;
    let l = line(&b, &one, "main").await;
    let r = b.at(&one, "POST", "/api/leave", Some(json!({}))).await;
    assert!(r.status == 204 && r.header("set-cookie").unwrap().contains("Max-Age=0"));
    l.rest().await;
    assert!(!is_in(&one).await && is_in(&two).await && is_in(&three).await);
    let l = line(&b, &three, "main").await;
    assert_eq!(b.at(&two, "POST", "/api/leave", Some(json!({ "everywhere": true }))).await.status, 204);
    l.rest().await;
    assert!(!is_in(&two).await && !is_in(&three).await);
    assert!(is_in(&bo).await && is_in(&with_key).await, "nobody else was signed out");
    assert_eq!(b.at(&with_key, "POST", "/api/leave", Some(json!({ "everywhere": true }))).await.status, 204);
    assert!(!is_in(&with_key).await && !is_in(&with_key_too).await && is_in(&bo).await);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_open_lines_of_a_guest_do_not_use_up_those_of_the_owner() {
    let (b, _) = with_guest(Setup::default()).await;
    let (ana, bo) = (cookie(&b, ANA), cookie(&b, BO));
    let mut open = vec![];
    for _ in 0..12 {
        open.push(line(&b, &bo, "studio").await);
    }
    let r = b.at(&bo, "GET", "/api/live", None).await;
    assert_eq!((r.status, r.json()["error"].as_str()), (429, Some("too_many_tabs")));
    line(&b, &ana, "main").await;
    drop(open);
}

/// Who invites somebody hears that they settle the cards of a space, whichever of the two names came first.
#[tokio::test(flavor = "multi_thread")]
async fn the_list_of_people_says_who_has_the_name_of_a_space() {
    let (b, _) = with_guest(Setup::default()).await;
    let ana = cookie(&b, ANA);
    let invite = async |body: Value| {
        let r = b.at(&ana, "POST", "/api/people", Some(body)).await.json();
        r["people"].as_array().unwrap().iter().map(|p| (p["email"].as_str().unwrap().to_string(), p["settles"].clone())).collect::<std::collections::HashMap<_, _>>()
    };
    let rules = async |space: &str, owner: &str| assert_eq!(b.at(&ana, "PATCH", &format!("/api/rules?space={space}"), Some(json!({ "owner": owner }))).await.status, 200);
    rules("studio", "Cy Reis").await;
    rules("main", "Bo").await;
    let all = invite(json!({ "email": "Cy.Reis@example.com", "role": "guest", "spaces": ["studio", "main"] })).await;
    assert_eq!((&all[ANA], &all[BO], &all["cy.reis@example.com"]), (&Value::Null, &json!([]), &json!(["studio"])), "Bo has the name of a space that Bo does not open");
    let all = invite(json!({ "email": BO, "role": "guest", "spaces": ["studio", "main"] })).await;
    assert_eq!(all[BO], json!(["main"]));
    // The name is written later, and the list says it too.
    rules("studio", "bo@example.com").await;
    let all = invite(json!({ "email": "cy.reis@example.com", "role": "guest", "spaces": ["studio"] })).await;
    assert_eq!((&all[BO], &all["cy.reis@example.com"]), (&json!(["main", "studio"]), &json!([])));
    // An owner settles everything anyway, and there is nothing to say.
    assert_eq!(invite(json!({ "email": BO, "role": "owner" })).await[BO], Value::Null);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_list_of_people_says_no_in_words() {
    let (b, _) = with_guest(Setup::default()).await;
    let ana = cookie(&b, ANA);
    let r = b.at(&ana, "GET", "/api/people", None).await.json();
    assert_eq!(r["me"], ANA);
    assert_eq!(r["people"].as_array().unwrap().iter().map(|p| json!([p["email"], p["role"], p["spaces"], p["t3"], p["linked"]])).collect::<Vec<_>>(), [json!([ANA, "owner", [], true, true]), json!([BO, "guest", ["studio"], false, false])]);
    for (body, status, code) in [
        (json!({ "email": "bo", "role": "guest", "spaces": ["main"] }), 422, "bad_email"),
        (json!({ "email": "bo@example.com\u{200b}", "role": "owner" }), 422, "bad_email"),
        (json!({ "email": BO, "role": "guest", "spaces": [] }), 422, "no_spaces"),
        (json!({ "email": BO, "role": "guest", "spaces": ["nowhere"] }), 404, "no_space"),
        (json!({ "email": BO, "role": "admin" }), 422, "bad_field"),
        (json!({ "email": BO }), 422, "bad_field"),
        (json!({ "email": BO, "role": "guest", "spaces": "main" }), 422, "bad_field"),
        (json!({ "email": BO, "role": "guest", "spaces": ["main"], "t3": "yes" }), 422, "bad_field"),
        (json!({ "email": ANA, "role": "guest", "spaces": ["main"] }), 409, "last_owner"),
    ] {
        let r = b.at(&ana, "POST", "/api/people", Some(body.clone())).await;
        assert_eq!((r.status, r.json()["error"].as_str()), (status, Some(code)), "{body}");
    }
    let gone = async |email: &str| raw(b.port, "DELETE", &format!("/api/people/{email}"), &[("Host", NAME), ("Cookie", &ana), OURS], None).await;
    let (r, last) = (gone("nobody@example.com").await, gone(ANA).await);
    assert_eq!((r.status, last.status, last.json()["error"].as_str()), (404, 409, Some("last_owner")));
    assert_eq!(b.app.access.people().unwrap().len(), 2);
}

/// Everything but the body, which the board waits for. It has already looked at who is asking when this comes back.
async fn begins(port: u16, method: &str, path: &str, who: (&str, &str), body: &str) -> tokio::net::TcpStream {
    let mut s = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    s.write_all(format!("{method} {path} HTTP/1.1\r\nHost: {NAME}\r\nConnection: close\r\n{}: {}\r\nX-Boardlings: 1\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n", who.0, who.1, body.len()).as_bytes()).await.unwrap();
    tokio::time::sleep(Duration::from_millis(400)).await;
    s
}
/// And now the body. The status, and the code of the refusal.
async fn ends(mut s: tokio::net::TcpStream, body: &str) -> (u16, String) {
    s.write_all(body.as_bytes()).await.unwrap();
    let mut all = String::new();
    tokio::time::timeout(Duration::from_secs(20), s.read_to_string(&mut all)).await.expect("no answer").unwrap();
    let code = all.split("\"error\":\"").nth(1).and_then(|c| c.split('"').next()).unwrap_or_default();
    (all[9..12].parse().unwrap(), code.into())
}
#[tokio::test(flavor = "multi_thread")]
async fn a_late_body_finds_the_rights_of_now() {
    let (b, _) = with_guest(Setup::default()).await;
    let ana = cookie(&b, ANA);
    let terminal = boardlings::access::Access::open(Some(&b.dir.0.join("board.db"))).unwrap();
    let cards = || b.app.spaces.get("studio").unwrap().store.count(None).unwrap();
    let again = json!({ "email": CY, "role": "owner" }).to_string();
    let owner = || b.app.access.set_person(CY, true, false, &[], By::Terminal).unwrap();
    let is_owner = || b.app.access.person(CY).unwrap().map(|p| p.owner);

    // With nothing in between, it goes through: the refusals below are not of the delay.
    owner();
    let cy = cookie(&b, CY);
    assert_eq!(ends(begins(b.port, "POST", "/api/people", ("Cookie", &cy), &again).await, &again).await, (200, String::new()));
    // An owner who is removed on the board puts themselves back.
    let late = begins(b.port, "POST", "/api/people", ("Cookie", &cy), &again).await;
    assert_eq!(raw(b.port, "DELETE", "/api/people/cy@example.com", &[("Host", NAME), ("Cookie", &ana), OURS], None).await.status, 200);
    assert_eq!((ends(late, &again).await, is_owner()), ((401, "enter".into()), None));
    // One who became a guest makes themselves an owner.
    owner();
    let cy = cookie(&b, CY);
    let late = begins(b.port, "POST", "/api/people", ("Cookie", &cy), &again).await;
    assert_eq!(b.at(&ana, "POST", "/api/people", Some(json!({ "email": CY, "role": "guest", "spaces": ["studio"] }))).await.status, 200);
    assert_eq!((ends(late, &again).await, is_owner()), ((403, "owner_only".into()), Some(false)));
    // One who is removed by another program, in the terminal.
    owner();
    let late = begins(b.port, "POST", "/api/people", ("Cookie", &cy), &again).await;
    terminal.remove_person(CY, By::Terminal).unwrap();
    assert_eq!((ends(late, &again).await, is_owner()), ((401, "enter".into()), None));

    // A guest who is removed creates a card, and deletes one.
    let made = b.at(&ana, "POST", "/api/cards?space=studio", Some(json!({ "title": "Stays" }))).await.json()["id"].as_str().unwrap().to_string();
    let card = format!("/api/cards/{made}?space=studio");
    let (bo, new) = (cookie(&b, BO), "{\"title\":\"Too late\"}");
    let (one, two) = (begins(b.port, "POST", "/api/cards?space=studio", ("Cookie", &bo), new).await, begins(b.port, "DELETE", &card, ("Cookie", &bo), "{}").await);
    terminal.remove_person(BO, By::Terminal).unwrap();
    assert_eq!((ends(one, new).await, ends(two, "{}").await, cards()), ((401, "enter".into()), (401, "enter".into()), 1));
    // One who is in another space by now gets the answer of a space that does not exist.
    b.app.access.set_person(BO, false, false, &["studio".into()], By::Terminal).unwrap();
    let bo = cookie(&b, BO);
    let (one, two) = (begins(b.port, "POST", "/api/cards?space=studio", ("Cookie", &bo), new).await, begins(b.port, "DELETE", &card, ("Cookie", &bo), "{}").await);
    b.app.access.set_person(BO, false, false, &["main".into()], By::Terminal).unwrap();
    assert_eq!((ends(one, new).await, ends(two, "{}").await, cards()), ((404, "no_space".into()), (404, "no_space".into()), 1));
    // And the key of an agent that is revoked.
    let key = format!("Bearer {}", b.app.access.new_key("printer", false, "studio").unwrap());
    let late = begins(b.port, "POST", "/api/cards", ("Authorization", &key), new).await;
    b.app.access.revoke("printer").unwrap();
    assert_eq!((ends(late, new).await, cards()), ((401, "bad_key".into()), 1));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_slow_guest_only_holds_up_themselves() {
    let (b, _) = with_guest(Setup::default()).await;
    let (ana, bo) = (cookie(&b, ANA), cookie(&b, BO));
    let key = b.app.access.new_key("printer", false, "studio").unwrap();
    let started: Vec<_> = (0..40).map(|_| tokio::spawn(begins_owned(b.port, bo.clone()))).collect();
    // Open until the end of the test.
    let mut slow = vec![];
    for s in started {
        slow.push(s.await.unwrap());
    }
    let t = std::time::Instant::now();
    for path in ["/api/board", "/api/people", "/"] {
        assert_eq!(b.at(&ana, "GET", path, None).await.status, 200, "{path}");
    }
    assert_eq!(b.at(&ana, "POST", "/api/cards", Some(json!({ "title": "x" }))).await.status, 201);
    assert_eq!(b.with_key(&key, "GET", "/api/board", json!({})).await.status, 200);
    assert!(t.elapsed() < Duration::from_secs(2), "{:?}", t.elapsed());
    let r = b.at(&bo, "GET", "/api/board", None).await;
    assert_eq!((r.status, r.json()["error"].as_str()), (503, Some("busy")));
    drop(slow);
}
async fn begins_owned(port: u16, cookie: String) -> tokio::net::TcpStream {
    begins(port, "POST", "/api/cards", ("Cookie", &cookie), "{\"title\":\"x\"}").await
}
