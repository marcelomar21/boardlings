//! Areas: each space has its own, a card has at most one, and putting one away loses nothing.
mod common;
use boardlings::spaces;
use common::*;
use serde_json::{json, Value};

async fn desk() -> (Board, String) {
    let b = board(Setup { background: true, ..Default::default() }).await;
    let key = b.app.access.new_key("builder", false, "main").unwrap();
    (b, key)
}
fn studio(b: &Board) -> String {
    let id = spaces::create(&b.dir.0, &b.app.access, "Studio").unwrap();
    b.app.spaces.sync().unwrap();
    id
}
/// What a write answers: the body, or the code of the error.
async fn ask(b: &Board, method: &str, path: &str, body: Value) -> Value {
    b.send(method, path, body).await.json()
}
async fn mcp(b: &Board, key: &str, name: &str, args: Value) -> Value {
    b.with_key(key, "POST", "/mcp", json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": name, "arguments": args } })).await.json()["result"].clone()
}
fn ids(v: &Value) -> Vec<&str> {
    v["areas"].as_array().unwrap().iter().map(|a| a["id"].as_str().unwrap()).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn an_area_keeps_its_id_whatever_happens_to_it() {
    let (b, _) = desk().await;
    assert_eq!(b.state().await["areas"], json!([]));
    let a = ask(&b, "POST", "/api/areas", json!({ "name": "  Shop   window " })).await;
    assert_eq!((a["id"].as_str(), a["name"].as_str(), a["color"].as_str(), a["state"].is_null()), (Some("shop-window"), Some("Shop window"), Some("blue"), true));
    // Each new one gets a color that nobody has.
    assert_eq!(ask(&b, "POST", "/api/areas", json!({ "name": "Menu" })).await["color"], "teal");
    assert_eq!(ask(&b, "POST", "/api/areas", json!({ "name": "店" })).await["id"], "area");
    let a = ask(&b, "PATCH", "/api/areas/shop-window", json!({ "name": "Front", "color": "plum", "state": "Half\npainted" })).await;
    assert_eq!((a["id"].as_str(), a["name"].as_str(), a["color"].as_str(), a["state"].as_str()), (Some("shop-window"), Some("Front"), Some("plum"), Some("Half painted")));
    assert!(a["stateBy"]["kind"] == "you" && a["stateAt"].is_string());
    // The id of a renamed one is still taken.
    assert_eq!(ask(&b, "POST", "/api/areas", json!({ "name": "Shop window" })).await["id"], "shop-window-2");
    assert_eq!(ids(&ask(&b, "PUT", "/api/areas", json!({ "order": ["menu", "shop-window"] })).await), ["menu", "shop-window", "area", "shop-window-2"]);
    assert_eq!(ids(&b.state().await), ["menu", "shop-window", "area", "shop-window-2"]);
    let a = ask(&b, "PATCH", "/api/areas/shop-window", json!({ "state": "" })).await;
    assert!(a["state"].is_null() && a["stateAt"].is_null() && a["stateBy"].is_null(), "{a}");
    for (method, path, body, code) in [
        ("POST", "/api/areas", json!({}), "no_area_name"),
        ("POST", "/api/areas", json!({ "name": "MENU" }), "area_name_taken"),
        ("PATCH", "/api/areas/menu", json!({ "name": "front" }), "area_name_taken"),
        ("POST", "/api/areas", json!({ "name": "x", "color": "red" }), "bad_color"),
        ("POST", "/api/areas", json!({ "name": "x".repeat(41) }), "too_long"),
        ("PATCH", "/api/areas/menu", json!({ "state": "x".repeat(141) }), "too_long"),
        ("PATCH", "/api/areas/menu", json!({ "id": "x" }), "unknown_field"),
        ("PATCH", "/api/areas/menu", json!({ "archived": "yes" }), "bad_field"),
        ("PATCH", "/api/areas/nope", json!({ "state": "x" }), "no_area"),
        ("PUT", "/api/areas", json!({ "order": ["nope"] }), "no_area"),
        ("PUT", "/api/areas", json!({ "order": "menu" }), "bad_field"),
    ] {
        assert_eq!(ask(&b, method, path, body.clone()).await["error"], code, "{method} {path} {body}");
    }
    for n in 0..26 {
        assert!(ask(&b, "POST", "/api/areas", json!({ "name": format!("n{n}") })).await["id"].is_string());
    }
    assert_eq!(ask(&b, "POST", "/api/areas", json!({ "name": "one more" })).await["error"], "too_many_areas");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_card_has_one_area_and_putting_it_away_loses_nothing() {
    let (b, key) = desk().await;
    let c = ask(&b, "POST", "/api/cards", json!({ "title": "Paint" })).await;
    assert!(c.get("area").is_none(), "without areas a card is as it was: {c}");
    let card = format!("/api/cards/{}", c["id"].as_str().unwrap());
    let r = ask(&b, "PATCH", &card, json!({ "area": "window" })).await;
    assert!(r["error"] == "unknown_area" && r["message"].as_str().unwrap().contains("no areas"), "{r}");
    ask(&b, "POST", "/api/areas", json!({ "name": "Window" })).await;
    ask(&b, "POST", "/api/areas", json!({ "name": "Menu" })).await;
    let r = ask(&b, "PATCH", &card, json!({ "area": "door" })).await;
    assert!(r["message"].as_str().unwrap().contains("window (Window), menu (Menu)"), "{r}");
    assert_eq!(ask(&b, "PATCH", &card, json!({ "area": ["window"] })).await["error"], "bad_field");
    assert_eq!(ask(&b, "PATCH", &card, json!({ "area": "window" })).await["area"], "window");
    // The history, by the id: the page says the name.
    let h = b.get(&format!("{card}/history")).await.body;
    assert!(h.contains("\"area\"") && h.contains("window"), "{h}");
    // Put away, the card is still there, still says it, and can still be changed.
    ask(&b, "PATCH", "/api/areas/window", json!({ "archived": true })).await;
    let s = b.state().await;
    assert_eq!((find(&s, c["id"].as_str().unwrap())["area"].as_str(), s["areas"][0]["archived"].is_string()), (Some("window"), true));
    assert_eq!(ask(&b, "PATCH", &card, json!({ "title": "Paint it", "area": "window" })).await["title"], "Paint it");
    assert_eq!(ask(&b, "POST", "/api/cards", json!({ "title": "x", "area": "window" })).await["error"], "area_archived");
    assert_eq!(ask(&b, "PATCH", "/api/areas/window", json!({ "state": "x" })).await["error"], "area_archived");
    ask(&b, "PATCH", "/api/areas/window", json!({ "archived": false, "state": "Back" })).await;
    // For an agent: the same field, a filter, the search by the name on the screen, and the error in words.
    let made = mcp(&b, &key, "card_add", json!({ "title": "List the soups", "area": "menu" })).await["structuredContent"].clone();
    assert_eq!(made["area"], "menu");
    for (args, found) in [(json!({ "area": "menu" }), vec!["List the soups"]), (json!({ "search": "WINDOW" }), vec!["Paint it"]), (json!({ "area": "" }), vec!["Paint it", "List the soups"])] {
        let r = mcp(&b, &key, "board_read", args.clone()).await["structuredContent"].clone();
        let titles: Vec<&str> = r["cards"].as_array().unwrap().iter().map(|c| c["title"].as_str().unwrap()).collect();
        assert_eq!((titles, r["areas"][0]["state"].as_str()), (found, Some("Back")), "{args}");
    }
    for (name, args) in [("board_read", json!({ "area": "door" })), ("card_add", json!({ "title": "x", "area": "door" }))] {
        let r = mcp(&b, &key, name, args).await;
        assert!(r["isError"] == true && r["content"][0]["text"].as_str().unwrap().contains("menu (Menu)"), "{r}");
    }
    assert_eq!(mcp(&b, &key, "board_read", json!({ "area": 3 })).await["isError"], true);
    // The archive finds it by the name of the area too.
    let id = made["id"].as_str().unwrap();
    ask(&b, "PATCH", &format!("/api/cards/{id}"), json!({ "column": "done" })).await;
    ask(&b, "POST", &format!("/api/cards/{id}/archive"), json!({})).await;
    assert_eq!((b.get("/api/archive?search=menu").await.json()["total"].as_i64(), b.get("/api/archive?search=window").await.json()["total"].as_i64()), (Some(1), Some(0)));
    assert_eq!(ask(&b, "PATCH", &card, json!({ "area": null })).await.get("area"), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_writes_how_an_area_is_going_and_nothing_else() {
    let (b, key) = desk().await;
    ask(&b, "POST", "/api/areas", json!({ "name": "Window" })).await;
    let r = mcp(&b, &key, "area_state", json!({ "id": "window", "state": "Primer is dry" })).await;
    assert_eq!((r["structuredContent"]["state"].as_str(), r["structuredContent"]["stateBy"]["name"].as_str()), (Some("Primer is dry"), Some("builder")));
    for (method, path, body) in [
        ("POST", "/api/areas", json!({ "name": "Mine" })),
        ("PUT", "/api/areas", json!({ "order": ["window"] })),
        ("PATCH", "/api/areas/window", json!({ "name": "Mine" })),
        ("PATCH", "/api/areas/window", json!({ "color": "plum" })),
        ("PATCH", "/api/areas/window", json!({ "state": "x", "archived": true })),
    ] {
        let r = b.with_key(&key, method, path, body.clone()).await;
        assert_eq!((r.status, r.json()["error"].as_str()), (403, Some("person_only")), "{method} {path} {body}");
    }
    let a = b.with_key(&key, "GET", "/api/areas", json!({})).await.json();
    assert_eq!((a["areas"][0]["name"].as_str(), a["areas"][0]["state"].as_str()), (Some("Window"), Some("Primer is dry")));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_space_can_ask_for_the_area_of_a_card() {
    let (b, key) = desk().await;
    ask(&b, "PATCH", "/api/rules", json!({ "asks": ["area"] })).await;
    // With no area to choose, nothing is asked: the card would never leave the draft.
    let c = mcp(&b, &key, "card_add", json!({ "title": "Paint", "for": "agent" })).await["structuredContent"].clone();
    let id = c["id"].as_str().unwrap().to_string();
    assert_eq!((c["column"].as_str(), c.get("missing")), (Some("next"), None));
    let seq = b.state().await["seq"].as_i64().unwrap();
    let mut live = Live::open(b.port, &format!("/api/live?since={seq}"), "").await;
    ask(&b, "POST", "/api/areas", json!({ "name": "Window" })).await;
    live.until("\"reset\"").await;
    assert_eq!((find(&b.state().await, &id)["column"].as_str(), find(&b.state().await, &id)["missing"][0].as_str()), (Some("you"), Some("area")));
    let r = mcp(&b, &key, "work_start", json!({ "id": id, "step": "x" })).await;
    let said = r["content"][0]["text"].as_str().unwrap();
    assert!(said.contains("area (Area)") && !said.contains("brief.area"), "{said}");
    let r = mcp(&b, &key, "card_update", json!({ "id": id, "note": "n" })).await;
    assert!(r["content"][1]["text"].as_str().unwrap().contains("- area: Area."), "{r}");
    assert_eq!(b.with_key(&key, "PATCH", &format!("/api/cards/{id}"), json!({ "brief": { "area": "window" } })).await.json()["error"], "unknown_ask");
    assert_eq!(mcp(&b, &key, "card_update", json!({ "id": id, "area": "window" })).await["structuredContent"]["column"], "next");
    assert_eq!(mcp(&b, &key, "work_start", json!({ "id": id, "step": "x" })).await["structuredContent"]["column"], "working");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_same_id_in_two_spaces_is_two_areas() {
    let (b, main) = desk().await;
    let space = studio(&b);
    let printer = b.app.access.new_key("printer", true, &space).unwrap();
    ask(&b, "POST", "/api/areas", json!({ "name": "Window", "state": "Ours" })).await;
    ask(&b, "POST", "/api/areas?space=studio", json!({ "name": "Window", "state": "ULTRAMARINE" })).await;
    ask(&b, "POST", "/api/areas?space=studio", json!({ "name": "Paper" })).await;
    let seq = b.state().await["seq"].as_i64().unwrap();
    let mut live = Live::open(b.port, &format!("/api/live?since={seq}"), &format!("Authorization: Bearer {main}\r\n")).await;
    ask(&b, "PATCH", "/api/areas/window?space=studio", json!({ "name": "ULTRAMARINE glass" })).await;
    assert_eq!(mcp(&b, &printer, "area_state", json!({ "id": "window", "state": "ULTRAMARINE too" })).await["isError"], false);
    // To a key, the areas of the other space are as unknown as those that never were.
    for (id, never) in [("paper", "nope")] {
        for (method, path, body) in [("PATCH", "/api/areas/{}", json!({ "state": "x" })), ("PATCH", "/api/areas/{}", json!({ "name": "x" }))] {
            let at = async |id: &str| b.with_key(&main, method, &path.replace("{}", id), body.clone()).await.body;
            assert_eq!(at(id).await, at(never).await);
        }
        let named = async |id: &str| mcp(&b, &main, "card_add", json!({ "title": "x", "area": id })).await.to_string().replace(id, "*");
        assert_eq!(named(id).await, named(never).await);
    }
    ask(&b, "PATCH", "/api/areas/window", json!({ "state": "the last word" })).await;
    let heard = live.until("the last word").await;
    for said in [heard, b.with_key(&main, "GET", "/api/board", json!({})).await.body, b.with_key(&main, "GET", "/api/areas", json!({})).await.body, mcp(&b, &main, "board_read", json!({})).await.to_string()] {
        assert!(said.contains("Window") && !said.contains("ULTRAMARINE") && !said.contains("aper"), "{said}");
    }
    // The person has both, each one under its space.
    let all = b.get("/api/board?space=all").await.json()["areas"].clone();
    assert_eq!((all["main"][0]["name"].as_str(), all["studio"][0]["name"].as_str(), all["studio"][0]["state"].as_str()), (Some("Window"), Some("ULTRAMARINE glass"), Some("ULTRAMARINE too")));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_conversations_of_a_project_go_to_its_area() {
    let f = t3_code().await;
    f.set(|f| f.threads = vec![thread("a", "running", json!({})), thread("b", "running", json!({ "projectId": "p2" }))]);
    let b = connected(&f).await;
    b.until("both", |s| !find(s, "t3-a").is_null() && !find(s, "t3-b").is_null()).await;
    let key = b.app.access.new_key("builder", true, "main").unwrap();
    ask(&b, "POST", "/api/areas", json!({ "name": "Window" })).await;
    ask(&b, "POST", "/api/areas", json!({ "name": "Menu" })).await;
    let send = async |id: &str, area: Value| ask(&b, "POST", "/api/t3/area", json!({ "id": id, "area": area })).await;
    let r = send("p1", json!("window")).await;
    let row = |v: &Value, id: &str| v["projects"].as_array().unwrap().iter().find(|p| p["id"] == id).unwrap().clone();
    assert_eq!((row(&r, "p1")["area"].as_str(), row(&r, "p2")["area"].is_null()), (Some("window"), true));
    // At once, for the ones that are here, and for those that come.
    let s = b.state().await;
    assert_eq!((find(&s, "t3-a")["area"].as_str(), find(&s, "t3-b").get("area")), (Some("window"), None));
    f.set(|f| f.threads.push(thread("c", "running", json!({}))));
    assert_eq!(find(&b.until("the new one", |s| !find(s, "t3-c").is_null()).await, "t3-c")["area"], "window");
    // A mirrored card takes its area only from there, and only the person says so.
    assert_eq!(ask(&b, "PATCH", "/api/cards/t3-a", json!({ "area": "menu" })).await["error"], "read_only");
    assert_eq!(b.with_key(&key, "POST", "/api/t3/area", json!({ "id": "p1", "area": "menu" })).await.status, 403);
    assert_eq!((send("p1", json!("nope")).await["error"].as_str(), send("p9", json!("menu")).await["error"].as_str()), (Some("unknown_area"), Some("not_found")));
    // In another space, with an area of the same id, the card arrives without one.
    let space = studio(&b);
    ask(&b, "POST", "/api/areas?space=studio", json!({ "name": "Window" })).await;
    let r = ask(&b, "POST", "/api/t3/projects", json!({ "id": "p1", "space": space })).await;
    assert!(row(&r, "p1")["area"].is_null(), "{r}");
    let there = async || b.get("/api/board?space=studio").await.json();
    assert_eq!((find(&there().await, "t3-a")["id"].as_str(), find(&there().await, "t3-a").get("area")), (Some("t3-a"), None));
    send("p1", json!("window")).await;
    assert_eq!(find(&there().await, "t3-a")["area"], "window");
    ask(&b, "POST", "/api/t3/projects", json!({ "id": "p1", "space": "main" })).await;
    assert_eq!(find(&b.state().await, "t3-a").get("area"), None, "the rule of before does not come back");
    send("p1", json!("menu")).await;
    send("p1", Value::Null).await;
    tokio::time::sleep(std::time::Duration::from_millis(150)).await;
    assert_eq!(find(&b.state().await, "t3-a").get("area"), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_open_pages_hear_of_what_the_command_line_did() {
    let (b, _) = desk().await;
    let seq = b.state().await["seq"].as_i64().unwrap();
    let mut live = Live::open(b.port, &format!("/api/live?since={seq}"), "").await;
    let other = boardlings::store::Store::open(Some(&b.dir.0.join(boardlings::paths::DATABASE))).unwrap();
    other.new_area(&boardlings::store::Actor::You, &json!({ "name": "Window" })).unwrap();
    live.until("\"reset\"").await;
    assert_eq!(ids(&b.state().await), ["window"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_area_of_a_project_follows_its_machine() {
    let (b, _) = desk().await;
    let s = &b.app.spaces.main().store;
    for name in ["Menu", "Garden"] {
        ask(&b, "POST", "/api/areas", json!({ "name": name })).await;
    }
    let rules = || {
        let mut l: Vec<_> = s.area_projects().unwrap().into_iter().map(|(p, a)| format!("{}={a}", p.replace('\u{1f}', "/"))).collect();
        l.sort();
        l.join(" ")
    };
    // Before anybody said whose it is.
    s.send_to_area("p1", &json!("menu")).unwrap();
    s.areas_follow_home("near").unwrap();
    s.send_to_area("far\u{1f}p1", &json!("garden")).unwrap();
    assert_eq!(rules(), "far/p1=garden p1=menu", "the same project id on two machines");
    for _ in 0..2 {
        s.areas_follow_home("far").unwrap();
        assert_eq!(rules(), "near/p1=menu p1=garden", "twice is the same as once");
    }
    s.areas_follow_home("near").unwrap();
    s.areas_of_machine("far", "farther").unwrap();
    assert_eq!(rules(), "farther/p1=garden p1=menu");
}
