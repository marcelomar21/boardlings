//! The board itself: cards, events, limits, agents over HTTP and MCP, and the example.
mod common;
use boardlings::store::{Actor, Source, Store};
use boardlings::util;
use common::*;
use serde_json::{json, Value};

/// A page reads the board as soon as it hears that the example ended. If the board still called it on, that page would say so until the next change.
#[test]
fn once_its_cards_are_gone_the_example_is_off() {
    let store = std::sync::Arc::new(Store::open(None).unwrap());
    let demo = boardlings::demo::Demo::new(store.clone(), true, false).unwrap();
    for turn in 0..300 {
        demo.set(true).unwrap();
        std::thread::scope(|s| {
            let page = s.spawn(|| {
                while !store.view(true).unwrap()["cards"].as_array().unwrap().is_empty() {}
                demo.on()
            });
            demo.set(false).unwrap();
            assert!(!page.join().unwrap(), "in turn {turn}");
        });
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_card_from_birth_to_done() {
    let b = board(Setup::default()).await;
    let mut live = Live::open(b.port, "/api/live?since=0", "").await;
    let r = b.send("POST", "/api/cards", json!({ "title": " Fix <b>it</b> ", "link": "https://example.com/1", "project": "shop" })).await;
    assert_eq!(r.status, 201);
    let c = r.json();
    assert_eq!((c["title"].as_str(), c["column"].as_str(), c["source"].as_str(), c["version"].as_i64()), (Some("Fix <b>it</b>"), Some("next"), Some("you"), Some(1)));
    let mut keys: Vec<&str> = c.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort();
    assert_eq!(keys, ["agent", "column", "createdAt", "doneAt", "id", "link", "lostSince", "machine", "note", "project", "pulls", "readOnly", "reason", "source", "title", "updatedAt", "version"]);
    let p = format!("/api/cards/{}", c["id"].as_str().unwrap());
    let r = b.send("PATCH", &p, json!({ "column": "done", "version": 1 })).await.json();
    assert!(r["doneAt"].is_string() && r["version"] == 2);
    assert_eq!(b.send("PATCH", &p, json!({ "title": "late", "version": 1 })).await.status, 409);
    let r = b.send("PATCH", &p, json!({ "column": "you", "link": null })).await.json();
    assert!(r["doneAt"].is_null() && r["link"].is_null());
    b.send("PATCH", &p, json!({ "note": "hi" })).await;
    assert_eq!(b.send("DELETE", &p, json!({})).await.status, 200);
    assert_eq!(b.send("DELETE", &p, json!({})).await.status, 404);
    let seen = live.until("\"removed\"").await;
    let kinds: Vec<Value> = seen.lines().filter_map(|l| l.strip_prefix("data: ")).map(|d| serde_json::from_str::<Value>(d).unwrap()).collect();
    assert_eq!(kinds.iter().map(|e| e["type"].as_str().unwrap()).collect::<Vec<_>>(), ["created", "done", "sent_back", "edited", "removed"]);
    assert_eq!(kinds[1]["before"], json!({ "column": "next" }));
    assert!(kinds.windows(2).all(|w| w[0]["seq"].as_i64().unwrap() + 1 == w[1]["seq"].as_i64().unwrap()));
    assert!(seen.contains("event: change") && seen.contains("id: 1"));
}

#[tokio::test(flavor = "multi_thread")]
async fn refuses_what_does_not_fit() {
    let b = board(Setup::default()).await;
    for (body, code) in [
        (json!({}), "no_title"),
        (json!({ "title": "  " }), "no_title"),
        (json!({ "title": 7 }), "bad_field"),
        (json!({ "title": "x".repeat(201) }), "too_long"),
        (json!({ "title": "a", "note": "x".repeat(4001) }), "too_long"),
        (json!({ "title": "a", "column": "later" }), "bad_column"),
        (json!({ "title": "a", "link": "javascript:alert(1)" }), "bad_link"),
        (json!({ "title": "a", "source": "t3" }), "unknown_field"),
        (json!({ "title": "a", "readOnly": true }), "unknown_field"),
    ] {
        let r = b.send("POST", "/api/cards", body.clone()).await;
        assert_eq!((r.status, r.json()["error"].as_str()), (422, Some(code)), "{body}");
        assert!(r.json()["message"].as_str().unwrap().ends_with('.'));
    }
    assert_eq!(b.send("POST", "/api/cards", json!({ "title": "é".repeat(200) })).await.status, 201);
    assert_eq!(b.send("POST", "/api/cards", json!([1])).await.status, 422);
    let write = [("X-Boardlings", "1"), ("Content-Type", "application/json")];
    assert_eq!(raw(b.port, "POST", "/api/cards", &write, Some("{oops")).await.status, 400);
    assert_eq!(raw(b.port, "POST", "/api/cards", &write, Some(&"x".repeat(70_000))).await.status, 413);
    assert_eq!(raw(b.port, "POST", "/api/cards", &[("X-Boardlings", "1"), ("Content-Type", "text/plain")], Some("{}")).await.status, 400);
    assert_eq!(b.get("/api/nothing").await.status, 404);
    assert_eq!(b.send("PUT", "/api/cards", json!({})).await.status, 404);
}

#[tokio::test(flavor = "multi_thread")]
async fn live_lines_catch_up_reload_and_have_a_limit() {
    let b = board(Setup::default()).await;
    for n in 0..3 {
        b.send("POST", "/api/cards", json!({ "title": format!("card {n}") })).await;
    }
    let seq = b.state().await["seq"].as_i64().unwrap();
    let mut l = Live::open(b.port, &format!("/api/live?since={}", seq - 1), "").await;
    let t = l.until("card 2").await;
    assert!(!t.contains("card 1"));
    // The browser's own cursor wins over the one in the address.
    let mut l2 = Live::open(b.port, "/api/live?since=0", &format!("Last-Event-ID: {seq}\r\n")).await;
    b.send("POST", "/api/cards", json!({ "title": "card new" })).await;
    let t = l2.until("card new").await;
    assert!(!t.contains("card 2"));
    for bad in ["/api/live", "/api/live?since=999999", "/api/live?since=x"] {
        Live::open(b.port, bad, "").await.until("event: reload").await;
    }
    let mut open = vec![];
    for _ in 0..10 {
        open.push(Live::open(b.port, &format!("/api/live?since={seq}"), "").await);
    }
    let r = b.get("/api/live?since=0").await;
    assert_eq!((r.status, r.json()["error"].as_str()), (429, Some("too_many_tabs")));
}

#[tokio::test(flavor = "multi_thread")]
async fn agents_work_with_a_key() {
    let b = board(Setup::default()).await;
    let key = b.app.access.new_key("builder", false, "main").unwrap();
    let other = b.app.access.new_key("reviewer", false, "main").unwrap();
    assert!(b.app.access.new_key("builder", false, "main").is_err() && b.app.access.new_key("no spaces", false, "main").is_err());
    let id = b.send("POST", "/api/cards", json!({ "title": "one" })).await.json()["id"].as_str().unwrap().to_string();
    let second = b.with_key(&key, "POST", "/api/cards", json!({ "title": "two" })).await.json();
    assert_eq!(second["source"], "agent");
    let work = format!("/api/cards/{id}/work");
    assert_eq!(b.send("POST", &work, json!({ "step": "me" })).await.status, 403);
    assert_eq!(b.with_key("bl_wrong", "POST", &work, json!({ "step": "x" })).await.status, 401);
    assert_eq!(b.with_key(&key, "POST", &work, json!({})).await.status, 422);
    let c = b.with_key(&key, "POST", &work, json!({ "step": "Reading" })).await.json();
    assert_eq!((c["column"].as_str(), c["agent"]["name"].as_str(), c["agent"]["state"].as_str()), (Some("working"), Some("builder"), Some("working")));
    assert_eq!(b.with_key(&other, "POST", &work, json!({ "step": "x" })).await.status, 409);
    assert_eq!(b.with_key(&other, "DELETE", &work, json!({})).await.status, 403);
    // One place at a time: starting the second card leaves the first.
    b.with_key(&key, "POST", &format!("/api/cards/{}/work", second["id"].as_str().unwrap()), json!({ "step": "Writing" })).await;
    let s = b.state().await;
    assert_eq!((find(&s, &id)["column"].as_str(), find(&s, &id)["agent"].is_null()), (Some("next"), true));
    assert_eq!((s["agents"].as_array().unwrap().len(), &s["agents"][0]["card"]), (1, &second["id"]));
    // The person moves the card away: the agent is free.
    b.send("PATCH", &format!("/api/cards/{}", second["id"].as_str().unwrap()), json!({ "column": "done" })).await;
    let s = b.state().await;
    assert_eq!((s["agents"][0]["state"].as_str(), s["agents"][0]["card"].is_null()), (Some("idle"), true));
    assert_eq!((s["agents"][0]["step"].as_str(), &s["agents"][0]["said"]), (Some("Finished: two"), &json!({ "code": "finished", "title": "two" })));
    // The same words from an agent at work are its own.
    b.with_key(&key, "POST", &work, json!({ "step": "Finished: half of it" })).await;
    assert!(b.state().await["agents"][0]["said"].is_null());
    // Only the person decides about T3 Code and the example.
    for p in ["/api/t3/find", "/api/t3/connect", "/api/t3/disconnect", "/api/demo"] {
        assert_eq!(b.with_key(&key, "POST", p, json!({ "on": true })).await.status, 403, "{p}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_silent_agent_does_not_pretend() {
    let s = Store::open(None).unwrap();
    let me = Actor::Agent("builder".into());
    let id = s.create(&Actor::You(None), &json!({ "title": "one" })).unwrap().id;
    s.work(&me, &id, &json!("Reading")).unwrap();
    let keys = ["builder".to_string()];
    s.sweep(util::now_s() + 19 * 60, &keys).unwrap();
    assert_eq!(s.board().unwrap()["agents"][0]["state"], "working");
    s.sweep(util::now_s() + 21 * 60, &keys).unwrap();
    let b = s.board().unwrap();
    assert_eq!((b["agents"][0]["state"].as_str(), b["cards"][0]["column"].as_str()), (Some("away"), Some("next")));
    // The sentence is ours, and the code is what the page translates.
    assert_eq!((b["agents"][0]["step"].as_str(), &b["agents"][0]["said"]), (Some("No signal for 20 minutes"), &json!({ "code": "silent" })));
    s.sweep(util::now_s() + 25 * 3600, &keys).unwrap();
    assert_eq!(s.board().unwrap()["agents"], json!([]));
    // A revoked key takes its agent along at once.
    s.work(&me, &id, &json!("Back")).unwrap();
    s.sweep(util::now_s(), &[]).unwrap();
    let b = s.board().unwrap();
    assert!(b["agents"] == json!([]) && b["cards"][0]["agent"].is_null());
}

#[tokio::test(flavor = "multi_thread")]
async fn only_the_words_of_the_example_are_marked_as_its_own() {
    let b = board(Setup { demo: true, ..Default::default() }).await;
    let key = b.app.access.new_key("builder", false, "main").unwrap();
    let both = json!(["title", "note"]);
    assert!(b.state().await["cards"].as_array().unwrap().iter().all(|c| c["example"] == both));
    let change = async |id: &str, body: Value| b.send("PATCH", &format!("/api/cards/{id}"), body).await.json()["example"].clone();
    assert_eq!(change("demo-6", json!({ "column": "next" })).await, both);
    // Another text of the example, or the same one, written by a person, is of the person.
    assert_eq!(change("demo-7", json!({ "title": "Remove the old login screen" })).await, json!(["note"]));
    assert_eq!(change("demo-7", json!({ "note": "Waiting for the full test run." })).await, Value::Null);
    assert_eq!(change("demo-8", json!({ "title": "Write the release notes for version 2.4" })).await, json!(["note"]));

    // Whoever finishes a card says whose title it was.
    let mine = b.send("POST", "/api/cards", json!({ "title": "Export invoices as CSV" })).await.json();
    assert_eq!(mine["example"], Value::Null);
    let mine = mine["id"].as_str().unwrap();
    for (id, title, example) in [(mine, "Export invoices as CSV", None), ("demo-6", "Export invoices as CSV", Some(true)), ("demo-7", "Remove the old login screen", None)] {
        assert_eq!(b.with_key(&key, "POST", &format!("/api/cards/{id}/work"), json!({ "step": "Reading" })).await.status, 200, "{id}");
        b.send("PATCH", &format!("/api/cards/{id}"), json!({ "column": "done" })).await;
        let s = b.state().await;
        let said = &s["agents"].as_array().unwrap().iter().find(|a| a["id"] == "agent-builder").unwrap()["said"];
        assert_eq!((said["code"].as_str(), said["title"].as_str(), said["example"].as_bool()), (Some("finished"), Some(title), example), "{id}");
    }
}

#[test]
fn a_step_from_an_older_board_stays_with_its_agent() {
    let d = Temp::new();
    let f = d.0.join("board.db");
    let me = Actor::Agent("builder".into());
    let id = {
        let s = Store::open(Some(&f)).unwrap();
        let id = s.create(&Actor::You(None), &json!({ "title": "one" })).unwrap().id;
        s.work(&me, &id, &json!("Reading")).unwrap();
        s.edit(&Actor::You(None), &id, &json!({ "column": "done" })).unwrap();
        id
    };
    let c = rusqlite::Connection::open(&f).unwrap();
    for step in ["Finished: metade", "No signal for 20 minutes"] {
        c.execute("UPDATE agents SET data=json_set(json_remove(data,'$.said'),'$.step',?1)", [step]).unwrap();
        let s = Store::open(Some(&f)).unwrap();
        let a = s.board().unwrap()["agents"][0].clone();
        assert_eq!((a["step"].as_str(), &a["card"], &a["said"]), (Some(step), &Value::Null, &Value::Null));
    }
    // What the board says is kept with the agent, and goes away with the next step.
    let s = Store::open(Some(&f)).unwrap();
    s.edit(&Actor::You(None), &id, &json!({ "column": "next" })).unwrap();
    s.work(&me, &id, &json!("Reading")).unwrap();
    s.edit(&Actor::You(None), &id, &json!({ "column": "done" })).unwrap();
    drop(s);
    let s = Store::open(Some(&f)).unwrap();
    assert_eq!(s.board().unwrap()["agents"][0]["said"], json!({ "code": "finished", "title": "one" }));
    s.edit(&Actor::You(None), &id, &json!({ "column": "next" })).unwrap();
    s.work(&me, &id, &json!("Finished: one")).unwrap();
    assert_eq!(s.board().unwrap()["agents"][0]["said"], Value::Null);
}

#[tokio::test(flavor = "multi_thread")]
async fn mcp_speaks_to_agents_only() {
    let b = board(Setup::default()).await;
    let key = b.app.access.new_key("builder", false, "main").unwrap();
    let list = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" });
    assert_eq!(b.send("POST", "/mcp", list.clone()).await.status, 401);
    // An agent without a key hears about the key, not about a header of the page.
    let r = raw(b.port, "POST", "/mcp", &[("Content-Type", "application/json")], Some(&list.to_string())).await;
    assert!(r.status == 401 && r.body.contains("Authorization: Bearer") && !r.body.contains("X-Boardlings"), "{}", r.body);
    assert_eq!(b.with_key(&key, "GET", "/mcp", json!({})).await.status, 405);
    let init = b.with_key(&key, "POST", "/mcp", json!({ "jsonrpc": "2.0", "id": "a", "method": "initialize", "params": { "protocolVersion": "2025-03-26" } })).await.json();
    assert_eq!((init["id"].as_str(), init["result"]["protocolVersion"].as_str()), (Some("a"), Some("2025-03-26")));
    assert_eq!(b.with_key(&key, "POST", "/mcp", json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).await.status, 202);
    let t = b.with_key(&key, "POST", "/mcp", list).await.json();
    let names: Vec<&str> = t["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["board_read", "card_add", "card_update", "card_done", "card_read", "comment_add", "archive_read", "work_start", "work_stop", "queue_read", "queue_take"]);
    let call = async |name: &str, args: Value| b.with_key(&key, "POST", "/mcp", json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": { "name": name, "arguments": args } })).await.json()["result"].clone();
    let c = call("card_add", json!({ "title": "Write docs", "project": "Guide" })).await["structuredContent"].clone();
    let id = c["id"].clone();
    assert_eq!(call("work_start", json!({ "id": id, "step": "Outline" })).await["structuredContent"]["column"], "working");
    assert_eq!(call("work_stop", json!({ "id": id })).await["structuredContent"]["column"], "next");
    assert_eq!(call("card_update", json!({ "id": id, "note": "n", "version": 1 })).await["isError"], true);
    assert_eq!(call("card_update", json!({ "id": id, "note": "n" })).await["structuredContent"]["note"], "n");
    assert_eq!(call("board_read", json!({ "search": "guide" })).await["structuredContent"]["cards"].as_array().unwrap().len(), 1);
    assert_eq!(call("board_read", json!({ "search": "zzz" })).await["structuredContent"]["cards"], json!([]));
    let d = call("card_done", json!({ "id": id, "note": "Read it aloud" })).await["structuredContent"].clone();
    assert_eq!((d["column"].as_str(), d["note"].as_str()), (Some("done"), Some("Read it aloud")));
    assert_eq!(call("board_read", json!({})).await["structuredContent"]["cards"], json!([]));
    assert_eq!(call("board_read", json!({ "column": "done" })).await["structuredContent"]["cards"].as_array().unwrap().len(), 1);
    for (name, args) in [("nope", json!({})), ("card_add", json!({})), ("card_add", json!({ "title": "a", "x": 1 })), ("board_read", json!({ "column": "later" })), ("work_start", json!({ "id": "missing", "step": "a" }))] {
        assert_eq!(call(name, args.clone()).await["isError"], true, "{name} {args}");
    }
    b.app.access.revoke("builder").unwrap();
    assert_eq!(b.with_key(&key, "POST", "/mcp", json!({ "id": 1, "method": "ping" })).await.status, 401);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_example_moves_and_leaves() {
    let b = board(Setup { demo: true, ..Default::default() }).await;
    let s = b.state().await;
    assert_eq!((s["demo"].as_bool(), s["cards"].as_array().unwrap().len()), (Some(true), 10));
    assert!(s["cards"].as_array().unwrap().iter().all(|c| c["source"] == "demo" && c["readOnly"] == false));
    // A card someone played with is left alone by the script.
    b.send("PATCH", "/api/cards/demo-3", json!({ "column": "you" })).await;
    for n in 0..27 {
        b.app.spaces.main().demo.beat(n).unwrap();
    }
    let s = b.state().await;
    assert_eq!((find(&s, "demo-3")["column"].as_str(), find(&s, "demo-8")["column"].as_str()), (Some("you"), Some("done")));
    b.app.spaces.main().demo.beat(28).unwrap();
    assert_eq!(find(&b.state().await, "demo-3")["column"], "working");
    b.send("POST", "/api/cards", json!({ "title": "mine" })).await;
    let r = b.send("POST", "/api/demo", json!({ "on": false })).await;
    assert_eq!(r.json(), json!({ "demo": false }));
    let s = b.state().await;
    assert_eq!((s["cards"].as_array().unwrap().len(), s["agents"].as_array().unwrap().len(), s["demo"].as_bool()), (1, 0, Some(false)));
    assert_eq!(b.send("POST", "/api/demo", json!({})).await.status, 422);
    // It does not come back by itself.
    let again = board_in(b.dir.clone(), Setup { demo: true, ..Default::default() }).await;
    assert_eq!(again.state().await["demo"], false);
}

#[test]
fn forgetting_a_source_leaves_no_trace() {
    let d = Temp::new();
    let f = d.0.join("board.db");
    let s = Store::open(Some(&f)).unwrap();
    let card = |n: usize| {
        let mut c = boardlings::store::Card::new(format!("t3-{n}"), Source::T3, format!("Unforgettable title {n}"), boardlings::store::Column::Next);
        c.note = "x".repeat(500);
        c
    };
    s.mirror(Source::T3, (0..40).map(card).collect()).unwrap();
    let seq = s.board().unwrap()["seq"].as_i64().unwrap();
    s.purge(Source::T3).unwrap();
    for f in ["board.db", "board.db-wal"] {
        let raw = std::fs::read(d.0.join(f)).unwrap_or_default();
        assert!(!String::from_utf8_lossy(&raw).contains("Unforgettable"), "{f}");
    }
    assert!(s.since(seq).unwrap().is_none() && s.since(0).unwrap().is_none());
    assert!(s.board().unwrap()["seq"].as_i64().unwrap() > seq);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_key_sees_t3_code_only_when_allowed() {
    let f = t3_code().await;
    f.set(|f| f.threads = vec![thread("a", "running", json!({ "title": "SECRET PLAN" }))]);
    let b = connected(&f).await;
    let (plain, allowed) = (b.app.access.new_key("plain", false, "main").unwrap(), b.app.access.new_key("allowed", true, "main").unwrap());
    let mine = b.send("POST", "/api/cards", json!({ "title": "one of yours" })).await.json();
    let read = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "board_read", "arguments": {} } });
    for (key, sees) in [(&plain, false), (&allowed, true)] {
        let s = b.with_key(key, "GET", "/api/board", json!({})).await.json();
        let t = b.with_key(key, "POST", "/mcp", read.clone()).await.body;
        assert_eq!((s.to_string().contains("SECRET PLAN"), t.contains("SECRET PLAN")), (sees, sees));
        assert_eq!((s.to_string().contains("t3-a"), t.contains("t3-a"), s["t3"].is_null()), (sees, sees, !sees));
        assert!(!find(&s, mine["id"].as_str().unwrap()).is_null() && t.contains("one of yours"));
        // Asking for the card by its id does not even say that it exists.
        let status = if sees { 409 } else { 404 };
        for (method, path) in [("PATCH", "/api/cards/t3-a"), ("DELETE", "/api/cards/t3-a"), ("POST", "/api/cards/t3-a/work"), ("DELETE", "/api/cards/t3-a/work")] {
            assert_eq!(b.with_key(key, method, path, json!({ "step": "x" })).await.status, status, "{method} {path}");
        }
        let done = b.with_key(key, "POST", "/mcp", json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "card_done", "arguments": { "id": "t3-a" } } })).await.body;
        assert_eq!(done.contains("read_only"), sees, "{done}");
    }
    // Live: what is missed and what is new.
    let seq = b.state().await["seq"].as_i64().unwrap();
    f.set(|f| f.threads[0]["title"] = json!("SECRET PLAN TWO"));
    b.until("renamed", |s| find(s, "t3-a")["title"] == "SECRET PLAN TWO").await;
    let mut lines = vec![];
    for key in [&plain, &allowed] {
        lines.push(Live::open(b.port, &format!("/api/live?since={seq}"), &format!("Authorization: Bearer {key}\r\n")).await);
    }
    f.set(|f| f.threads[0]["title"] = json!("SECRET PLAN THREE"));
    b.until("renamed again", |s| find(s, "t3-a")["title"] == "SECRET PLAN THREE").await;
    f.set(|f| f.threads.clear());
    b.until("gone", |s| find(s, "t3-a").is_null()).await;
    b.send("POST", "/api/t3/disconnect", json!({})).await;
    b.send("POST", "/api/cards", json!({ "title": "the last one" })).await;
    let mut seen = vec![];
    for l in &mut lines {
        seen.push(l.until("the last one").await);
    }
    assert!(!seen[0].contains("SECRET PLAN") && !seen[0].contains("t3-a") && !seen[0].contains("\"type\":\"t3\""), "{}", seen[0]);
    assert!(seen[1].contains("SECRET PLAN TWO") && seen[1].contains("SECRET PLAN THREE") && seen[1].contains("t3-a"), "{}", seen[1]);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_deletes_only_the_cards_it_made() {
    let b = board(Setup::default()).await;
    let (key, other) = (b.app.access.new_key("builder", false, "main").unwrap(), b.app.access.new_key("reviewer", false, "main").unwrap());
    let path = |c: Value| format!("/api/cards/{}", c["id"].as_str().unwrap());
    let yours = path(b.send("POST", "/api/cards", json!({ "title": "yours" })).await.json());
    let theirs = path(b.with_key(&key, "POST", "/api/cards", json!({ "title": "theirs" })).await.json());
    for (key, card) in [(&key, &yours), (&other, &yours), (&other, &theirs)] {
        let r = b.with_key(key, "DELETE", card, json!({})).await;
        assert_eq!((r.status, r.json()["error"].as_str()), (403, Some("not_yours")), "{card}");
    }
    // Changing a card does not make it yours.
    assert_eq!(b.with_key(&other, "PATCH", &theirs, json!({ "note": "seen" })).await.status, 200);
    assert_eq!(b.with_key(&other, "DELETE", &theirs, json!({})).await.status, 403);
    assert_eq!(b.with_key(&key, "DELETE", &theirs, json!({})).await.status, 200);
    let again = path(b.with_key(&key, "POST", "/api/cards", json!({ "title": "again" })).await.json());
    assert_eq!((b.send("DELETE", &again, json!({})).await.status, b.send("DELETE", &yours, json!({})).await.status), (200, 200));
}

#[test]
fn a_board_from_before_opens_and_gives_nothing_away() {
    let d = Temp::new();
    let f = d.0.join("board.db");
    let c = rusqlite::Connection::open(&f).unwrap();
    c.execute_batch(
        "CREATE TABLE keys(hash TEXT PRIMARY KEY, name TEXT NOT NULL UNIQUE, created TEXT NOT NULL);
         CREATE TABLE cards(ord INTEGER PRIMARY KEY AUTOINCREMENT, id TEXT NOT NULL UNIQUE, source TEXT NOT NULL, data TEXT NOT NULL);",
    )
    .unwrap();
    c.execute("INSERT INTO keys VALUES(?1,'old','2026-01-01T00:00:00Z')", [util::sha("bl_old")]).unwrap();
    let card = boardlings::store::Card::new("one".into(), Source::Agent, "One".into(), boardlings::store::Column::Next);
    c.execute("INSERT INTO cards(id,source,data) VALUES('one','agent',?1)", [json!(card).to_string()]).unwrap();
    for _ in 0..2 {
        let (a, s) = (boardlings::access::Access::open(Some(&f)).unwrap(), Store::open(Some(&f)).unwrap());
        let k = a.agent("bl_old").unwrap().unwrap();
        assert_eq!((k.name.as_str(), k.t3, k.space.as_str()), ("old", false, "main"));
        assert_eq!(s.delete(&Actor::Agent("old".into()), "one").unwrap_err().1, "not_yours");
    }
}
