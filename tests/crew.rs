//! Agents with a name: the same on the board whatever happens to their key or their conversation.
mod common;
use boardlings::{spaces, util};
use common::*;
use serde_json::{json, Value};

async fn ask(b: &Board, method: &str, path: &str, body: Value) -> Value {
    b.send(method, path, body).await.json()
}
fn agent<'a>(s: &'a Value, id: &str) -> &'a Value {
    s["agents"].as_array().unwrap().iter().find(|a| a["id"] == id).unwrap_or(&Value::Null)
}
async fn desk() -> (Board, String) {
    let b = board(Setup { background: true, ..Default::default() }).await;
    let key = b.app.access.new_key("builder", false, "main").unwrap();
    (b, key)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_key_with_a_name_is_on_the_board_with_or_without_work() {
    let (b, key) = desk().await;
    let a = ask(&b, "POST", "/api/agents", json!({ "name": "Bia", "role": "Signs and paint", "figure": "bell", "key": "builder" })).await;
    assert_eq!((a["id"].as_str(), a["ownName"].as_bool()), (Some("bia"), Some(false)));
    let s = b.state().await;
    let bia = agent(&s, "crew-bia");
    assert_eq!((bia["name"].as_str(), bia["role"].as_str(), bia["figure"].as_str(), bia["state"].as_str(), bia["fixed"].as_bool()), (Some("Bia"), Some("Signs and paint"), Some("bell"), Some("idle"), Some(true)));
    // At work, by the same id and name, on the card, in the list and in the live line. Never twice.
    let mut live = Live::open(b.port, &format!("/api/live?since={}", s["seq"]), "").await;
    let c = b.with_key(&key, "POST", "/api/cards", json!({ "title": "Paint" })).await.json();
    let id = c["id"].as_str().unwrap();
    let work = format!("/api/cards/{id}/work");
    let c = b.with_key(&key, "POST", &work, json!({ "step": "First coat" })).await.json();
    assert_eq!((c["agent"]["id"].as_str(), c["agent"]["name"].as_str()), (Some("crew-bia"), Some("Bia")));
    let heard = live.until("\"type\":\"agent\"").await;
    assert!(heard.contains("crew-bia") && !heard.contains("agent-builder"), "{heard}");
    let s = b.state().await;
    assert_eq!((s["agents"].as_array().unwrap().len(), agent(&s, "crew-bia")["state"].as_str(), agent(&s, "crew-bia")["card"].as_str()), (1, Some("working"), Some(id)));
    assert_eq!(find(&s, id)["agent"]["id"], "crew-bia");
    b.with_key(&key, "DELETE", &work, json!({})).await;
    // Neither silence, nor a day, nor the end of the key takes it off the board.
    let store = b.app.spaces.get("main").unwrap().store.clone();
    b.with_key(&key, "POST", &work, json!({ "step": "Second coat" })).await;
    let mut live = Live::open(b.port, &format!("/api/live?since={}", b.state().await["seq"]), "").await;
    store.sweep(util::now_s() + 30 * 60, &["builder".to_string()]).unwrap();
    store.sweep(util::now_s() + 50 * 3600, &["builder".to_string()]).unwrap();
    let s = b.state().await;
    assert_eq!((agent(&s, "crew-bia")["state"].as_str(), agent(&s, "crew-bia")["card"].is_null()), (Some("idle"), true), "{}", s["agents"]);
    b.app.access.revoke("builder").unwrap();
    store.sweep(util::now_s() + 90 * 86400, &[]).unwrap();
    assert_eq!(b.state().await["agents"].as_array().unwrap().len(), 1);
    // An open page does not see it leave either.
    ask(&b, "POST", "/api/cards", json!({ "title": "the last one" })).await;
    let heard = live.until("the last one").await;
    assert!(heard.contains("crew-bia") && heard.contains("\"state\":\"idle\"") && !heard.contains("agent_gone"), "{heard}");
    // A new key with the same name is the same agent.
    let key = b.app.access.new_key("builder", false, "main").unwrap();
    b.with_key(&key, "POST", &work, json!({ "step": "Third coat" })).await;
    assert_eq!(agent(&b.state().await, "crew-bia")["step"], "Third coat");
    // Without the name, it is the key again.
    ask(&b, "DELETE", "/api/agents/bia", json!({})).await;
    let s = b.state().await;
    assert_eq!((agent(&s, "agent-builder")["step"].as_str(), find(&s, id)["agent"]["name"].as_str(), agent(&s, "crew-bia").is_null()), (Some("Third coat"), Some("builder"), true));
}

#[tokio::test(flavor = "multi_thread")]
async fn only_the_person_names_an_agent_unless_it_says_otherwise() {
    let (b, key) = desk().await;
    let other = b.app.access.new_key("other", false, "main").unwrap();
    let me = async |key: &str, body: Value| {
        let r = b.with_key(key, "PATCH", "/api/agents/me", body).await;
        (r.status, r.json()["error"].as_str().unwrap_or("").to_string())
    };
    assert_eq!(me(&key, json!({ "name": "Boss" })).await, (403, "no_own_name".into()));
    ask(&b, "POST", "/api/agents", json!({ "name": "Bia", "key": "builder" })).await;
    ask(&b, "POST", "/api/agents", json!({ "name": "Rui", "key": "other" })).await;
    assert_eq!(me(&key, json!({ "name": "Boss" })).await, (403, "name_is_fixed".into()));
    assert_eq!(me(&key, json!({ "role": "Boss" })).await, (403, "name_is_fixed".into()));
    for (method, path) in [("GET", "/api/agents"), ("POST", "/api/agents"), ("PATCH", "/api/agents/bia"), ("DELETE", "/api/agents/bia")] {
        assert_eq!(b.with_key(&key, method, path, json!({ "name": "Boss", "ownName": true })).await.json()["error"], "person_only", "{method} {path}");
    }
    assert_eq!(agent(&b.state().await, "crew-bia")["name"], "Bia");
    ask(&b, "PATCH", "/api/agents/bia", json!({ "ownName": true })).await;
    assert_eq!(me(&key, json!({ "name": "Bia Paints", "role": "Signs" })).await.0, 200);
    let s = b.state().await;
    assert_eq!((agent(&s, "crew-bia")["name"].as_str(), agent(&s, "crew-bia")["role"].as_str()), (Some("Bia Paints"), Some("Signs")));
    // That is all it may: not its piece, its key, its own leave, nor the name of somebody else.
    for body in [json!({ "figure": "bell" }), json!({ "key": "other" }), json!({ "ownName": true })] {
        assert_eq!(me(&key, body).await, (403, "person_only".into()));
    }
    assert_eq!(me(&key, json!({ "name": "RUI" })).await, (409, "agent_name_taken".into()));
    assert_eq!(me(&other, json!({ "name": "Boss" })).await, (403, "name_is_fixed".into()));
    let r = b.with_key(&other, "POST", "/mcp", json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "name_set", "arguments": { "name": "Boss" } } })).await.body;
    assert!(r.contains("name_is_fixed"), "{r}");
}

#[tokio::test(flavor = "multi_thread")]
async fn what_does_not_fit_is_refused() {
    let (b, _) = desk().await;
    let studio = spaces::create(&b.dir.0, &b.app.access, "Studio").unwrap();
    b.app.spaces.sync().unwrap();
    b.app.access.new_key("printer", false, &studio).unwrap();
    assert_eq!(ask(&b, "POST", "/api/agents", json!({ "name": "Me", "key": "builder" })).await["id"], "me-2", "me is how an agent calls itself");
    for (body, code) in [
        (json!({}), "no_agent_name"),
        (json!({ "name": "me" }), "agent_name_taken"),
        (json!({ "name": "Bia", "key": "builder" }), "link_taken"),
        (json!({ "name": "Bia", "key": "nobody" }), "unknown_key"),
        (json!({ "name": "Bia", "key": "printer" }), "unknown_key"),
        (json!({ "name": "Bia", "key": "builder", "conversation": "x" }), "one_link"),
        (json!({ "name": "Bia", "figure": "dragon" }), "bad_figure"),
        (json!({ "name": "Bia", "role": "x".repeat(61) }), "too_long"),
        (json!({ "name": "Bia", "at": "t3-a" }), "unknown_field"),
    ] {
        assert_eq!(ask(&b, "POST", "/api/agents", body.clone()).await["error"], code, "{body}");
    }
    assert_eq!(ask(&b, "PATCH", "/api/agents/nope", json!({ "name": "x" })).await["error"], "no_agent");
    // One without any link is on the board too, resting. The keys to choose from are those of the space.
    ask(&b, "POST", "/api/agents?space=studio", json!({ "name": "Rui" })).await;
    let r = b.get("/api/agents?space=studio").await.json();
    assert_eq!((r["agents"][0]["name"].as_str(), &r["keys"]), (Some("Rui"), &json!(["printer"])));
    assert!(!b.state().await["agents"].to_string().contains("Rui"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_conversation_that_starts_again_is_the_same_agent() {
    let f = t3_code().await;
    let old = json!({ "title": "SECRET Painter", "createdAt": util::iso(util::now_s() - 900) });
    f.set(|f| f.threads = vec![thread("a", "running", old.clone()), thread("z", "running", json!({}))]);
    let b = connected(&f).await;
    b.until("there", |s| !find(s, "t3-a").is_null()).await;
    let plain = b.app.access.new_key("plain", false, "main").unwrap();
    ask(&b, "POST", "/api/agents", json!({ "name": "Rui SECRET", "role": "SECRET walls", "conversation": "secret  painter" })).await;
    let s = b.state().await;
    assert_eq!((agent(&s, "crew-rui-secret")["card"].as_str(), agent(&s, "crew-rui-secret")["state"].as_str(), find(&s, "t3-a")["agent"]["name"].as_str()), (Some("t3-a"), Some("working"), Some("Rui SECRET")));
    assert_eq!((s["agents"].as_array().unwrap().len(), agent(&s, "t3-a").is_null()), (2, true));
    let mut live = Live::open(b.port, &format!("/api/live?since={}", s["seq"]), &format!("Authorization: Bearer {plain}\r\n")).await;
    // Another conversation with the same title takes over: the agent moves with it.
    f.set(|f| {
        f.threads[0]["status"] = json!("idle");
        f.threads.push(thread("b", "running", json!({ "title": "SECRET Painter" })));
    });
    let s = b.until("the new one", |s| agent(s, "crew-rui-secret")["card"] == "t3-b").await;
    assert_eq!((s["agents"].as_array().unwrap().len(), find(&s, "t3-b")["agent"]["id"].as_str()), (2, Some("crew-rui-secret")));
    // With none left it rests, and does not leave.
    f.set(|f| f.threads.clear());
    let s = b.until("resting", |s| s["agents"].as_array().unwrap().len() == 1).await;
    assert_eq!((agent(&s, "crew-rui-secret")["state"].as_str(), agent(&s, "crew-rui-secret")["card"].is_null()), (Some("idle"), true));
    f.set(|f| f.threads = vec![thread("c", "running", json!({ "title": "SECRET Painter" }))]);
    b.until("back", |s| agent(s, "crew-rui-secret")["card"] == "t3-c").await;
    // By the id of the conversation, whatever its title.
    ask(&b, "PATCH", "/api/agents/rui-secret", json!({ "conversation": "c" })).await;
    f.set(|f| f.threads[0]["title"] = json!("Something else"));
    let s = b.until("renamed", |s| find(s, "t3-c")["title"] == "Something else").await;
    assert_eq!(agent(&s, "crew-rui-secret")["card"], "t3-c");
    // A key that may not know of T3 Code does not learn that there is such an agent, in any way.
    for r in [b.with_key(&plain, "GET", "/api/board", json!({})).await.body, b.with_key(&plain, "GET", "/api/agents", json!({})).await.body] {
        assert!(!r.contains("SECRET") && !r.contains("crew-"), "{r}");
    }
    f.set(|f| f.threads.clear());
    b.until("resting again", |s| agent(s, "crew-rui-secret")["state"] == "idle").await;
    ask(&b, "POST", "/api/cards", json!({ "title": "the last one" })).await;
    let heard = live.until("the last one").await;
    assert!(!heard.contains("SECRET") && !heard.contains("crew-"), "{heard}");
    // Without T3 Code there is no work to show, and the name stays for when it comes back.
    ask(&b, "POST", "/api/t3/disconnect", json!({})).await;
    assert_eq!(agent(&b.state().await, "crew-rui-secret")["state"], "idle");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_name_stays_in_its_space_when_the_project_moves() {
    let f = t3_code().await;
    f.set(|f| f.threads = vec![thread("a", "running", json!({ "title": "Painter" }))]);
    let b = connected(&f).await;
    b.until("there", |s| !find(s, "t3-a").is_null()).await;
    let studio = spaces::create(&b.dir.0, &b.app.access, "Studio").unwrap();
    b.app.spaces.sync().unwrap();
    let key = b.app.access.new_key("printer", true, &studio).unwrap();
    ask(&b, "POST", "/api/agents", json!({ "name": "Rui", "conversation": "Painter" })).await;
    ask(&b, "POST", "/api/t3/projects", json!({ "id": "p1", "space": "studio" })).await;
    assert_eq!(agent(&b.state().await, "crew-rui")["state"], "idle");
    let there = b.with_key(&key, "GET", "/api/board", json!({})).await;
    assert!(there.body.contains("t3-a") && !there.body.contains("Rui"), "{}", there.body);
}
