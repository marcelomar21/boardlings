//! A card with everything: its fields, what the space asks of it, the queue of the agents, and what only the person can settle.
mod common;
use boardlings::store::{Actor, Store};
use common::*;
use serde_json::{json, Value};

/// The three ways in: the person on the page, an agent over HTTP, an agent over MCP. Each answers with the card.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    Page,
    Key,
    Mcp,
}
const WAYS: [Way; 3] = [Way::Page, Way::Key, Way::Mcp];
struct Desk {
    b: Board,
    key: String,
}
async fn desk() -> Desk {
    let b = board(Setup::default()).await;
    let key = b.app.access.new_key("builder", false, "main").unwrap();
    Desk { b, key }
}
/// Ana is the person, and `needs-ana` is the tag.
async fn anas() -> Desk {
    let d = desk().await;
    let r = d.b.send("PATCH", "/api/rules", json!({ "owner": "Ana", "personTag": "needs-ana" })).await;
    assert_eq!(r.status, 200, "{}", r.body);
    d
}
impl Desk {
    async fn mcp(&self, name: &str, args: Value) -> Value {
        mcp(&self.b, &self.key, name, args).await
    }
    async fn add(&self, way: Way, body: Value) -> Value {
        let c = match way {
            Way::Page => self.b.send("POST", "/api/cards", body).await.json(),
            Way::Key => self.b.with_key(&self.key, "POST", "/api/cards", body).await.json(),
            Way::Mcp => self.mcp("card_add", body).await["structuredContent"].clone(),
        };
        assert!(c["id"].is_string(), "{way:?}: {c}");
        c
    }
    async fn change(&self, way: Way, card: &Value, mut body: Value) -> Value {
        let path = format!("/api/cards/{}", id(card));
        let c = match way {
            Way::Page => self.b.send("PATCH", &path, body).await.json(),
            Way::Key => self.b.with_key(&self.key, "PATCH", &path, body).await.json(),
            Way::Mcp => {
                body["id"] = card["id"].clone();
                self.mcp("card_update", body).await["structuredContent"].clone()
            }
        };
        assert!(c["id"].is_string(), "{way:?}: {c}");
        // What was answered is what everyone reads.
        assert_eq!(find(&self.b.state().await, id(card)), &c);
        c
    }
    async fn queue(&self) -> Vec<String> {
        let r = self.b.with_key(&self.key, "GET", "/api/queue", json!({})).await.json();
        assert_eq!(self.mcp("queue_read", json!({})).await["structuredContent"]["cards"], r["cards"]);
        titles(&r)
    }
}
async fn mcp(b: &Board, key: &str, name: &str, args: Value) -> Value {
    b.with_key(key, "POST", "/mcp", json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": name, "arguments": args } })).await.json()["result"].clone()
}
fn id(c: &Value) -> &str {
    c["id"].as_str().unwrap()
}
fn titles(b: &Value) -> Vec<String> {
    b["cards"].as_array().unwrap().iter().map(|c| c["title"].as_str().unwrap().into()).collect()
}
fn place(c: &Value) -> (&str, &str) {
    (c["column"].as_str().unwrap(), c["why"].as_str().unwrap_or(""))
}

#[tokio::test(flavor = "multi_thread")]
async fn new_fields_come_only_when_filled() {
    let d = desk().await;
    let full = json!({ "title": "Print the menu", "for": "you", "due": "2027-02-28", "nextStep": " Ask  for\n two prices ", "assignee": "Ana", "tags": ["paper", " Paper ", "shop"] });
    for way in WAYS {
        let c = d.add(way, full.clone()).await;
        assert_eq!((c["due"].as_str(), c["nextStep"].as_str(), c["assignee"].as_str(), &c["tags"]), (Some("2027-02-28"), Some("Ask for two prices"), Some("Ana"), &json!(["paper", "shop"])));
        let c = d.change(way, &c, json!({ "due": null, "nextStep": "", "assignee": null, "tags": [], "for": null })).await;
        for k in ["due", "nextStep", "assignee", "tags", "for", "brief", "missing", "why", "waitingFor", "said"] {
            assert!(c.get(k).is_none(), "{way:?} {k}: {c}");
        }
    }
    let card = d.add(Way::Page, json!({ "title": "x" })).await;
    for (body, code) in [
        (json!({ "due": "2027-02-29" }), "bad_due"),
        (json!({ "due": "tomorrow" }), "bad_due"),
        (json!({ "due": "2027-2-1" }), "bad_due"),
        (json!({ "due": 7 }), "bad_field"),
        (json!({ "nextStep": "é".repeat(201) }), "too_long"),
        (json!({ "assignee": "x".repeat(81) }), "too_long"),
        (json!({ "waitingFor": "x".repeat(81) }), "too_long"),
        (json!({ "tags": ["x".repeat(31)] }), "too_long"),
        (json!({ "tags": "a" }), "bad_field"),
        (json!({ "tags": ["a,b"] }), "bad_tag"),
        (json!({ "tags": (0..11).map(|n| n.to_string()).collect::<Vec<_>>() }), "too_many_tags"),
        (json!({ "for": "them" }), "bad_for"),
        (json!({ "brief": "x" }), "bad_field"),
        (json!({ "brief": { "deliver": "x".repeat(2001) } }), "too_long"),
        (json!({ "brief": { "budget": "x" } }), "unknown_ask"),
        (json!({ "why": "only_you" }), "unknown_field"),
        (json!({ "said": true }), "unknown_field"),
        (json!({ "missing": [] }), "unknown_field"),
        (json!({ "waitingFor": "Rui", "column": "next" }), "bad_wait"),
    ] {
        let r = d.b.send("PATCH", &format!("/api/cards/{}", id(&card)), body.clone()).await;
        assert_eq!((r.status, r.json()["error"].as_str()), (422, Some(code)), "{body}");
    }
    assert_eq!(find(&d.b.state().await, id(&card)), &card, "nothing of it was kept");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_card_that_waits_says_for_whom() {
    let d = desk().await;
    for way in WAYS {
        let c = d.add(way, json!({ "title": "Quote", "waitingFor": "Rui" })).await;
        assert_eq!((place(&c), c["waitingFor"].as_str()), (("waiting", ""), Some("Rui")), "{way:?}");
        let c = d.change(way, &c, json!({ "column": "next" })).await;
        assert!(place(&c) == ("next", "") && c.get("waitingFor").is_none(), "the wait is over: {c}");
        let c = d.change(way, &c, json!({ "waitingFor": "Rui" })).await;
        assert_eq!(place(&c), ("waiting", ""));
        assert_eq!(place(&d.change(way, &c, json!({ "waitingFor": null })).await), ("waiting", ""), "still waiting, for nobody knows whom");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_incomplete_card_for_an_agent_is_a_draft_that_says_what_it_needs() {
    let d = desk().await;
    for way in WAYS {
        let c = d.add(way, json!({ "title": "Draw the sign", "for": "agent", "note": "Kept" })).await;
        assert_eq!((place(&c), &c["missing"], c["note"].as_str()), (("you", ""), &json!(["deliver"]), Some("Kept")), "{way:?}");
        assert!(d.queue().await.is_empty());
        // Saying that it is next does not make it complete.
        assert_eq!(place(&d.change(way, &c, json!({ "column": "next" })).await), ("you", ""));
        let c = d.change(way, &c, json!({ "brief": { "deliver": "A sign for the door" } })).await;
        assert!(place(&c) == ("next", "") && c.get("missing").is_none(), "{c}");
        assert_eq!(d.queue().await, ["Draw the sign"]);
        // Taking the answer away brings the draft back.
        assert_eq!(d.change(way, &c, json!({ "brief": { "deliver": " " } })).await["missing"], json!(["deliver"]));
        assert_eq!(d.b.send("DELETE", &format!("/api/cards/{}", id(&c)), json!({})).await.status, 200);
    }
    // In words too, for an agent that does not know the fields.
    let r = d.mcp("card_add", json!({ "title": "x", "for": "agent" })).await;
    let said = r["content"][1]["text"].as_str().unwrap();
    assert!(said.contains("draft") && said.contains("brief.deliver: What to deliver. For example: "), "{said}");
    assert!(d.mcp("card_add", json!({ "title": "x" })).await["content"][1].is_null());

    // The space chooses. From then on what an agent adds is for an agent, unless it says otherwise.
    let c = d.add(Way::Mcp, json!({ "title": "As before" })).await;
    assert!(place(&c) == ("next", "") && c.get("missing").is_none() && c.get("for").is_none(), "nobody chose: nothing changed");
    let r = d.b.send("PATCH", "/api/rules", json!({ "asks": ["context", { "name": "Budget", "example": "Up to 200" }, "check"] })).await;
    assert_eq!(r.json()["asks"][1], json!({ "id": "budget", "name": "Budget", "example": "Up to 200", "own": true }), "{}", r.body);
    assert!(find(&d.b.state().await, id(&c)).get("missing").is_none(), "the cards that were there stay");
    for way in [Way::Key, Way::Mcp] {
        let c = d.add(way, json!({ "title": "Now asked" })).await;
        assert_eq!((place(&c), &c["missing"], c["for"].as_str()), (("you", ""), &json!(["context", "budget", "check"]), Some("agent")));
        assert_eq!(d.change(way, &c, json!({ "brief": { "context": "a", "budget": "b" } })).await["missing"], json!(["check"]));
        assert!(d.add(way, json!({ "title": "Mine", "for": "you" })).await.get("missing").is_none());
    }
    assert!(d.add(Way::Page, json!({ "title": "A reminder" })).await.get("missing").is_none());
    let tools = d.b.with_key(&d.key, "POST", "/mcp", json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" })).await.json();
    assert_eq!(tools["result"]["tools"][1]["inputSchema"]["properties"]["brief"]["properties"]["budget"]["description"], "Budget. For example: Up to 200");
    // A new name for the same question keeps the answers.
    let c = d.add(Way::Page, json!({ "title": "x", "for": "agent", "brief": { "budget": "150" } })).await;
    let r = d.b.send("PATCH", "/api/rules", json!({ "asks": [{ "id": "budget", "name": "Money", "example": "" }] })).await.json();
    assert_eq!(r["asks"], json!([{ "id": "budget", "name": "Money", "example": null, "own": true }]));
    assert_eq!(place(find(&d.b.state().await, id(&c))), ("next", ""));
    // One that is not asked any more stays on the card, and can still be changed.
    d.b.send("PATCH", "/api/rules", json!({ "asks": [] })).await;
    assert_eq!(d.change(Way::Page, &c, json!({ "brief": { "budget": "160" } })).await["brief"], json!({ "budget": "160" }));
    for (bad, code) in [
        (json!({ "asks": "x" }), "bad_field"),
        (json!({ "asks": [{}] }), "no_ask_name"),
        (json!({ "asks": ["check", "check"] }), "same_ask"),
        (json!({ "asks": [{ "name": "A" }, { "name": "a" }] }), "same_ask"),
        (json!({ "asks": [{ "name": "x".repeat(41) }] }), "too_long"),
        (json!({ "asks": [{ "name": "A", "example": "x".repeat(201) }] }), "too_long"),
        (json!({ "asks": [{ "id": "../x", "name": "A" }] }), "bad_field"),
        (json!({ "asks": (0..7).map(|n| json!({ "name": format!("q{n}") })).collect::<Vec<_>>() }), "too_many_asks"),
        (json!({ "owner": "x".repeat(81) }), "too_long"),
        (json!({ "personTag": "a,b" }), "bad_tag"),
        (json!({ "demo": true }), "unknown_field"),
    ] {
        let r = d.b.send("PATCH", "/api/rules", bad.clone()).await;
        assert_eq!((r.status, r.json()["error"].as_str()), (422, Some(code)), "{bad}");
    }
    // Names that leave nothing for an id, or the id of another question.
    let r = d.b.send("PATCH", "/api/rules", json!({ "asks": [{ "name": "日本" }, { "name": "中国" }, { "name": "Check" }] })).await.json();
    assert_eq!(r["asks"].as_array().unwrap().iter().map(|a| a["id"].as_str().unwrap()).collect::<Vec<_>>(), ["space", "space-2", "check-2"]);
    assert_eq!(d.b.with_key(&d.key, "PATCH", "/api/rules", json!({ "asks": [] })).await.status, 403, "only the person");
    assert_eq!(d.b.with_key(&d.key, "GET", "/api/rules", json!({})).await.json(), r);
}

#[tokio::test(flavor = "multi_thread")]
async fn what_only_the_person_settles_goes_to_the_person() {
    let d = anas().await;
    let (tag, who) = (json!(["paper", "Needs-Ana"]), "ana");
    for way in WAYS {
        // At birth, and when the tag or the person in charge changes, in either order.
        let born = d.add(way, json!({ "title": "Sign the lease", "column": "next", "tags": tag, "assignee": who })).await;
        assert_eq!(place(&born), ("you", "only_you"), "{way:?}");
        for (first, last) in [(json!({ "tags": tag }), json!({ "assignee": who })), (json!({ "assignee": who }), json!({ "tags": tag }))] {
            let c = d.add(way, json!({ "title": "Sign", "for": "agent", "brief": { "deliver": "x" } })).await;
            assert_eq!(place(&d.change(way, &c, first.clone()).await), ("next", ""), "{way:?} {first}");
            assert!(d.queue().await.contains(&"Sign".into()));
            assert_eq!(place(&d.change(way, &c, last.clone()).await), ("you", "only_you"), "{way:?} {last}");
            assert!(!d.queue().await.contains(&"Sign".into()));
            for body in [json!({}), json!({ "id": c["id"] })] {
                let r = d.b.with_key(&d.key, "POST", "/api/queue/take", body).await;
                assert!(r.json()["card"].is_null(), "{}", r.body);
            }
            // An agent cannot say otherwise.
            for way in [Way::Key, Way::Mcp] {
                assert_eq!(place(&d.change(way, &c, json!({ "column": "next" })).await), ("you", "only_you"));
            }
            assert_eq!(place(&d.change(way, &c, json!({ "tags": ["paper"] })).await), ("next", ""), "and back");
            d.b.send("DELETE", &format!("/api/cards/{}", id(&c)), json!({})).await;
        }
        // Somebody else in charge, or a tag that only looks like it.
        assert_eq!(place(&d.add(way, json!({ "title": "x", "for": "you", "tags": tag, "assignee": "Rui" })).await), ("next", ""));
        assert_eq!(place(&d.add(way, json!({ "title": "x", "for": "you", "tags": ["needs"], "assignee": who })).await), ("next", ""));
        // What was written wins: a wait, an end, somebody at work.
        let c = d.add(way, json!({ "title": "x", "tags": tag, "assignee": who, "waitingFor": "Rui" })).await;
        assert_eq!(place(&c), ("waiting", ""), "{way:?}");
        assert_eq!(place(&d.change(way, &c, json!({ "column": "done" })).await), ("done", ""));
    }
    let working = d.add(Way::Mcp, json!({ "title": "Under way" })).await;
    d.mcp("work_start", json!({ "id": id(&working), "step": "Reading" })).await;
    assert_eq!(place(&d.change(Way::Mcp, &working, json!({ "tags": tag, "assignee": who })).await), ("working", ""), "it stays with the agent");
    assert_eq!(place(&d.mcp("work_stop", json!({ "id": id(&working) })).await["structuredContent"]), ("you", "only_you"));

    // The word of the person is above the rule, until the tag or the person in charge changes.
    let c = d.add(Way::Page, json!({ "title": "Said", "for": "agent", "brief": { "deliver": "x" }, "tags": tag, "assignee": who })).await;
    assert_eq!(place(&d.change(Way::Page, &c, json!({ "title": "Said so", "column": "you" })).await), ("you", "only_you"), "the column it already had says nothing");
    assert_eq!(place(&d.change(Way::Page, &c, json!({ "column": "next" })).await), ("next", ""));
    assert_eq!(d.queue().await, ["Said so"]);
    assert_eq!(place(&d.change(Way::Mcp, &c, json!({ "note": "still" })).await), ("next", ""));
    d.mcp("queue_take", json!({})).await;
    assert_eq!(place(&d.mcp("work_stop", json!({ "id": id(&c) })).await["structuredContent"]), ("next", ""), "also after some work");
    d.change(Way::Mcp, &c, json!({ "tags": [] })).await;
    assert_eq!(place(&d.change(Way::Mcp, &c, json!({ "tags": tag })).await), ("you", "only_you"), "a new tag is a new reason");
    d.change(Way::Page, &c, json!({ "column": "next" })).await;
    assert_eq!(place(&d.change(Way::Page, &c, json!({ "column": "you" })).await), ("you", "only_you"), "and back by hand");
    // Put in the column of the person by hand, before any rule: it stays there.
    let c = d.add(Way::Page, json!({ "title": "By hand", "column": "you" })).await;
    assert_eq!(place(&d.change(Way::Page, &c, json!({ "tags": tag, "assignee": who })).await), ("you", "only_you"));
    assert_eq!(place(&d.change(Way::Page, &c, json!({ "tags": [] })).await), ("you", ""));

    // Without the rule there is nothing to work out, for the same cards.
    for off in [json!({ "owner": null }), json!({ "owner": "Ana", "personTag": "" })] {
        d.b.send("PATCH", "/api/rules", off).await;
        assert!(d.b.state().await["cards"].as_array().unwrap().iter().all(|c| c.get("why").is_none()));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn changing_the_rules_tells_every_open_page() {
    let d = desk().await;
    d.add(Way::Page, json!({ "title": "Sign", "tags": ["needs-ana"], "assignee": "Ana" })).await;
    let seq = d.b.state().await["seq"].as_i64().unwrap();
    let mut l = Live::open(d.b.port, &format!("/api/live?since={seq}"), "").await;
    d.b.send("PATCH", "/api/rules", json!({ "owner": "Ana", "personTag": "needs-ana" })).await;
    l.until("\"reset\"").await;
    d.b.app.spaces.sync().unwrap();
    // The command writes to the file from another program, and the board notices.
    let other = Store::open_existing(&d.b.dir.0.join("board.db")).unwrap();
    other.change_rules(&json!({ "owner": "Bia" })).unwrap();
    assert_eq!(place(&d.b.state().await["cards"][0]), ("next", ""), "at once for who asks");
    d.b.app.spaces.sync().unwrap();
    let heard = l.until("\"reset\"").await;
    assert_eq!(heard.matches("event: change").count(), 1, "{heard}");
    let seq = d.b.state().await["seq"].as_i64().unwrap();
    d.b.app.spaces.sync().unwrap();
    d.b.send("PATCH", "/api/rules", json!({ "owner": "Bia" })).await;
    assert_eq!(d.b.state().await["seq"], seq, "nothing new, nothing said");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_queue_has_only_what_an_agent_can_take() {
    let d = desk().await;
    let ready = |title: &str, more: Value| {
        let mut c = json!({ "title": title, "for": "agent", "brief": { "deliver": "x" } });
        c.as_object_mut().unwrap().extend(more.as_object().cloned().unwrap());
        c
    };
    for c in [
        json!({ "title": "A reminder" }),
        json!({ "title": "A draft", "for": "agent" }),
        ready("Old", json!({})),
        ready("Later", json!({ "due": "2027-05-01" })),
        ready("Soon", json!({ "due": "2027-01-02" })),
        ready("Waits", json!({ "waitingFor": "Rui" })),
        ready("With the person", json!({ "column": "you" })),
        ready("Over", json!({ "column": "done" })),
    ] {
        d.add(Way::Page, c).await;
    }
    d.add(Way::Mcp, json!({ "title": "From an agent" })).await;
    assert_eq!(d.queue().await, ["Soon", "Later", "Old", "From an agent"]);
    let c = d.mcp("queue_take", json!({ "step": "Reading" })).await["structuredContent"]["card"].clone();
    assert_eq!((c["title"].as_str(), place(&c), c["agent"]["step"].as_str()), (Some("Soon"), ("working", ""), Some("Reading")));
    assert_eq!(d.queue().await, ["Later", "Old", "From an agent"]);
    // It is on a card, so it does not leave with a second one, nor push the first one back.
    let again = d.b.with_key(&d.key, "POST", "/api/queue/take", json!({})).await;
    assert_eq!((again.status, again.json()["error"].as_str()), (409, Some("on_a_card")));
    assert!(again.json()["message"].as_str().unwrap().contains(id(&c)));
    let other = d.b.app.access.new_key("reviewer", false, "main").unwrap();
    let take = async |body: Value| {
        let r = d.b.with_key(&other, "POST", "/api/queue/take", body).await;
        (r.status, r.json()["error"].as_str().unwrap_or("").to_string())
    };
    let s = d.b.state().await;
    let by = |title: &str| s["cards"].as_array().unwrap().iter().find(|c| c["title"] == title).unwrap()["id"].clone();
    assert_eq!(take(json!({ "id": c["id"] })).await, (409, "taken".into()));
    for no in ["A reminder", "A draft", "Waits", "With the person", "Over"] {
        assert_eq!(take(json!({ "id": by(no) })).await, (409, "not_ready".into()), "{no}");
    }
    assert_eq!(take(json!({ "id": "missing" })).await, (404, "not_found".into()));
    assert_eq!(take(json!({ "id": 7 })).await, (422, "bad_field".into()));
    assert_eq!(take(json!({ "id": by("Old") })).await.0, 200);
    assert_eq!(d.b.send("POST", "/api/queue/take", json!({})).await.status, 403, "the person has no hands there");
    assert_eq!(d.mcp("card_done", json!({ "id": id(&c) })).await["structuredContent"]["column"], "done");
    // The queue ends.
    for want in ["Later", "From an agent"] {
        let c = d.mcp("queue_take", json!({})).await["structuredContent"]["card"].clone();
        assert_eq!(c["title"], want);
        d.mcp("card_done", json!({ "id": id(&c) })).await;
    }
    assert_eq!(d.mcp("queue_take", json!({})).await["structuredContent"], json!({ "card": null }));
    // The example is nobody's work.
    d.b.send("POST", "/api/demo", json!({ "on": true })).await;
    assert!(d.queue().await.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn two_agents_never_take_the_same_card() {
    let d = desk().await;
    let keys: Vec<String> = (0..12).map(|n| d.b.app.access.new_key(&format!("agent-{n}"), false, "main").unwrap()).collect();
    for round in 0..6 {
        // Fewer cards than agents, half of them over HTTP and half over MCP, all at the same moment.
        for n in 0..7 {
            d.add(Way::Page, json!({ "title": format!("{round}.{n}"), "for": "agent", "brief": { "deliver": "x" } })).await;
        }
        let first = d.b.with_key(&d.key, "GET", "/api/queue", json!({})).await.json()["cards"][0]["id"].clone();
        let port = d.b.port;
        let all: Vec<_> = keys
            .iter()
            .cloned()
            .enumerate()
            .map(|(n, key)| {
                // Some want the first by name: only one gets it.
                let args = if n % 4 == 0 { json!({ "id": first }) } else { json!({}) };
                let (path, body) = if n % 2 == 0 { ("/api/queue/take", args) } else { ("/mcp", json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "queue_take", "arguments": args } })) };
                tokio::spawn(async move {
                    let auth = format!("Bearer {key}");
                    let r = raw(port, "POST", path, &[("Authorization", &auth), ("Content-Type", "application/json")], Some(&body.to_string())).await.json();
                    let r = if r["result"].is_object() { r["result"]["structuredContent"].clone() } else { r };
                    r["card"]["id"].as_str().map(String::from)
                })
            })
            .collect();
        let mut got = vec![];
        for t in all {
            got.extend(t.await.unwrap());
        }
        let mut one_each = got.clone();
        one_each.sort();
        one_each.dedup();
        assert_eq!((one_each.len(), got.len()), (7, 7), "round {round}: {got:?}");
        for c in got {
            d.b.send("DELETE", &format!("/api/cards/{c}"), json!({})).await;
        }
    }
}

#[test]
fn an_agent_that_goes_silent_gives_the_card_back_to_the_queue() {
    let s = Store::open(None).unwrap();
    let me = Actor::Agent("builder".into());
    s.create(&Actor::You, &json!({ "title": "one", "for": "agent", "brief": { "deliver": "x" } })).unwrap();
    s.take(&me, None, &json!("Reading")).unwrap().unwrap();
    assert!(s.queue().unwrap().is_empty());
    s.sweep(boardlings::util::now_s() + 21 * 60, &["builder".into()]).unwrap();
    assert_eq!(s.queue().unwrap().len(), 1);
    assert!(s.take(&Actor::Agent("other".into()), None, &json!(null)).unwrap().is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn comments_have_an_author_and_leave_the_version_alone() {
    let d = desk().await;
    let c = d.add(Way::Page, json!({ "title": "Sign" })).await;
    let path = format!("/api/cards/{}/comments", id(&c));
    let seq = d.b.state().await["seq"].as_i64().unwrap();
    let mut l = Live::open(d.b.port, &format!("/api/live?since={seq}"), "").await;
    let one = d.b.send("POST", &path, json!({ "text": "  <b>Which</b> size?\n" })).await;
    assert_eq!((one.status, one.json()["who"].clone(), one.json()["text"].as_str()), (201, json!({ "kind": "you" }), Some("<b>Which</b> size?")));
    assert!(l.until("commented").await.contains("Which"));
    d.b.with_key(&d.key, "POST", &path, json!({ "text": "A3" })).await;
    let two = d.mcp("comment_add", json!({ "id": id(&c), "text": "A3, on matte paper" })).await["structuredContent"].clone();
    assert_eq!((&two["who"], boardlings::util::seconds_of(two["at"].as_str().unwrap()).is_some()), (&json!({ "kind": "agent", "name": "builder" }), true));
    let read = d.mcp("card_read", json!({ "id": id(&c) })).await["structuredContent"].clone();
    assert_eq!(read["comments"].as_array().unwrap().iter().map(|c| c["text"].as_str().unwrap()).collect::<Vec<_>>(), ["<b>Which</b> size?", "A3", "A3, on matte paper"]);
    let (you, agent) = (json!({ "kind": "you" }), json!({ "kind": "agent", "name": "builder" }));
    assert_eq!(read["comments"].as_array().unwrap().iter().map(|c| &c["who"]).collect::<Vec<_>>(), [&you, &agent, &agent], "as it was stored");
    assert_eq!(d.b.with_key(&d.key, "GET", &path, json!({})).await.json()["comments"], read["comments"]);
    // Whoever was editing the card goes on.
    let now = find(&d.b.state().await, id(&c)).clone();
    assert_eq!((now["comments"].as_i64(), &now["version"]), (Some(3), &c["version"]));
    assert_eq!(d.change(Way::Page, &c, json!({ "note": "x", "version": c["version"] })).await["comments"], 3);
    for (bad, code) in [(json!({}), "no_text"), (json!({ "text": " " }), "no_text"), (json!({ "text": 1 }), "bad_field"), (json!({ "text": "x".repeat(4001) }), "too_long"), (json!({ "text": "x", "who": "Ana" }), "unknown_field")] {
        assert_eq!(d.b.send("POST", &path, bad.clone()).await.json()["error"], code, "{bad}");
    }
    // The person takes one out, and it is gone from the events that quoted it too.
    let gone = format!("{path}/{}", two["id"]);
    assert_eq!(d.b.with_key(&d.key, "DELETE", &gone, json!({})).await.status, 403);
    assert_eq!((d.b.send("DELETE", &gone, json!({})).await.status, d.b.send("DELETE", &gone, json!({})).await.status), (200, 404));
    assert_eq!(find(&d.b.state().await, id(&c))["comments"], 2);
    let again = Live::open(d.b.port, "/api/live?since=0", "").await.until("\"note\":\"x\"").await;
    assert!(again.contains("Which") && !again.contains("matte"), "{again}");
    // Nor does a comment of another card go by its number.
    let other = d.add(Way::Page, json!({ "title": "Other" })).await;
    assert_eq!(d.b.send("DELETE", &format!("/api/cards/{}/comments/{}", id(&other), one.json()["id"]), json!({})).await.status, 404);
    // Everything goes with the card.
    d.b.send("DELETE", &format!("/api/cards/{}", id(&c)), json!({})).await;
    assert_eq!(d.b.get(&path).await.status, 404);
    let file = rusqlite::Connection::open(d.b.dir.0.join("board.db")).unwrap();
    for table in ["comments", "history"] {
        assert_eq!(file.query_row(&format!("SELECT count(*) FROM {table} WHERE card=?1"), [id(&c)], |r| r.get::<_, i64>(0)).unwrap(), 0, "{table}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_history_says_who_changed_what() {
    let d = anas().await;
    let c = d.add(Way::Page, json!({ "title": "Sign", "for": "agent" })).await;
    d.change(Way::Mcp, &c, json!({ "brief": { "deliver": "A sign" }, "due": "2027-01-02" })).await;
    d.change(Way::Page, &c, json!({ "note": "x".repeat(900), "title": "Sign" })).await;
    d.mcp("queue_take", json!({})).await;
    d.mcp("work_start", json!({ "id": id(&c), "step": "Second step" })).await;
    d.mcp("card_done", json!({ "id": id(&c), "proof": "https://example.com/sign" })).await;
    let h = d.b.get(&format!("/api/cards/{}/history", id(&c))).await.json()["history"].clone();
    let lines: Vec<String> = h
        .as_array()
        .unwrap()
        .iter()
        .map(|l| {
            format!(
                "{} {}: {}",
                l["who"]["name"].as_str().unwrap_or(l["who"]["kind"].as_str().unwrap()),
                l["what"].as_str().unwrap(),
                l["changes"].as_array().unwrap().iter().map(|c| c["field"].as_str().unwrap()).collect::<Vec<_>>().join(" ")
            )
        })
        .collect();
    assert_eq!(lines, ["you created: ", "builder changed: brief.deliver column due", "you changed: note", "builder changed: agent column", "builder changed: agent column proof"]);
    assert_eq!(h[1]["changes"][1], json!({ "field": "column", "from": "you", "to": "next" }), "as everyone saw it");
    assert_eq!(h[2]["changes"][0]["to"].as_str().unwrap().chars().count(), 200, "what changed, and not a copy");
    assert_eq!(h[3]["changes"][0], json!({ "field": "agent", "from": null, "to": "builder" }));
    assert_eq!(d.b.with_key(&d.key, "GET", &format!("/api/cards/{}/history", id(&c)), json!({})).await.json()["history"], h);
    // It does not grow for ever.
    let s = Store::open(None).unwrap();
    let c = s.create(&Actor::You, &json!({ "title": "0" })).unwrap();
    for n in 1..320 {
        s.edit(&Actor::You, &c.id, &json!({ "title": n.to_string() })).unwrap();
    }
    let h = s.history(&c.id).unwrap();
    assert_eq!((h.len(), h[299]["changes"][0]["to"].as_str()), (300, Some("319")));
    // An agent taken off for its silence was not anybody's doing.
    s.work(&Actor::Agent("builder".into()), &c.id, &json!("x")).unwrap();
    s.sweep(boardlings::util::now_s() + 21 * 60, &["builder".into()]).unwrap();
    assert_eq!(s.history(&c.id).unwrap()[299]["who"], json!({ "kind": "board" }));
}

#[tokio::test(flavor = "multi_thread")]
async fn finishing_takes_proof_only_where_the_space_asks() {
    let d = desk().await;
    for way in WAYS {
        let c = d.add(way, json!({ "title": "As before" })).await;
        assert!(d.change(way, &c, json!({ "column": "done" })).await.get("proof").is_none(), "{way:?}");
    }
    assert_eq!(d.b.send("PATCH", "/api/rules", json!({ "proof": "yes" })).await.status, 422);
    assert_eq!(d.b.send("PATCH", "/api/rules", json!({ "proof": true })).await.json()["proof"], true);
    for way in WAYS {
        let c = d.add(way, json!({ "title": "Sign" })).await;
        let path = format!("/api/cards/{}", id(&c));
        for body in [json!({ "column": "done" }), json!({ "column": "done", "proof": " " })] {
            let said = match way {
                Way::Page => d.b.send("PATCH", &path, body).await.body,
                Way::Key => d.b.with_key(&d.key, "PATCH", &path, body).await.body,
                Way::Mcp => {
                    let mut args = json!({ "id": id(&c) });
                    args["proof"] = body["proof"].as_str().unwrap_or("").into();
                    d.mcp("card_done", args).await.to_string() + &d.mcp("card_update", json!({ "id": id(&c), "column": "done" })).await.to_string()
                }
            };
            assert!(said.contains("needs_proof") && said.contains("link"), "{way:?}: {said}");
        }
        assert_eq!(place(find(&d.b.state().await, id(&c))), ("next", ""));
        let done = d.change(way, &c, json!({ "column": "done", "proof": "It is on the door" })).await;
        assert_eq!((place(&done), done["proof"].as_str()), (("done", ""), Some("It is on the door")));
        // Still done, so nothing more to show. Taking the proof away is another matter.
        d.change(way, &c, json!({ "note": "x" })).await;
        assert_eq!(d.b.send("PATCH", &path, json!({ "proof": "" })).await.json()["error"], "needs_proof");
        // Sent back and finished again: the old proof does not count.
        assert!(d.change(way, &c, json!({ "column": "next" })).await.get("proof").is_none());
        assert_eq!(d.b.send("PATCH", &path, json!({ "column": "done" })).await.json()["error"], "needs_proof");
        assert_eq!(d.b.send("PATCH", &path, json!({ "proof": "early" })).await.json()["error"], "bad_proof");
    }
    assert_eq!(d.b.send("POST", "/api/cards", json!({ "title": "x", "column": "done" })).await.json()["error"], "needs_proof");
    let tools = d.b.with_key(&d.key, "POST", "/mcp", json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" })).await.json();
    assert_eq!(tools["result"]["tools"][3]["inputSchema"]["required"], json!(["id", "proof"]));
    // The example is there to be played with.
    d.b.send("POST", "/api/demo", json!({ "on": true })).await;
    assert_eq!(d.b.send("PATCH", "/api/cards/demo-2", json!({ "column": "done" })).await.status, 200);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_archive_keeps_what_is_done_and_gives_it_back() {
    let d = desk().await;
    let done = d.add(Way::Page, json!({ "title": "Pintar o portão", "note": "Tinta azul", "column": "done", "tags": ["casa"] })).await;
    let open = d.add(Way::Page, json!({ "title": "Open" })).await;
    let path = |c: &Value| format!("/api/cards/{}/archive", id(c));
    assert_eq!(d.b.send("POST", &path(&open), json!({})).await.json()["error"], "not_done");
    for (method, path) in [("POST", path(&done)), ("DELETE", path(&done)), ("POST", "/api/archive".into())] {
        assert_eq!(d.b.with_key(&d.key, method, &path, json!({})).await.status, 403, "{method} {path}");
    }
    let seq = d.b.state().await["seq"].as_i64().unwrap();
    let mut l = Live::open(d.b.port, &format!("/api/live?since={seq}"), "").await;
    let c = d.b.send("POST", &path(&done), json!({})).await.json();
    assert!(c["archived"].is_string() && l.until("\"archived\"").await.contains(id(&done)));
    assert_eq!(titles(&d.b.state().await), ["Open"]);
    // It is read, and not changed, from where it is.
    let r = d.b.send("PATCH", &format!("/api/cards/{}", id(&done)), json!({ "title": "x" })).await;
    assert_eq!((r.status, r.json()["error"].as_str()), (409, Some("archived")));
    assert_eq!(d.b.send("POST", &path(&done), json!({})).await.json()["error"], "archived");
    let read = d.mcp("card_read", json!({ "id": id(&done) })).await["structuredContent"].clone();
    assert_eq!(read["history"].as_array().unwrap().last().unwrap()["what"], "archived");
    for (search, n) in [("", 1), ("PORTAO azul", 1), ("cas", 1), ("portao verde", 0)] {
        assert_eq!(d.mcp("archive_read", json!({ "search": search })).await["structuredContent"]["total"], n, "{search}");
    }
    let c = d.b.send("DELETE", &path(&done), json!({})).await.json();
    assert!(c.get("archived").is_none() && l.until("\"unarchived\"").await.contains("azul"));
    assert_eq!(place(find(&d.b.state().await, id(&done))), ("done", ""));
    // All at once, page by page, and only what is done.
    for n in 0..60 {
        d.add(Way::Page, json!({ "title": format!("Old {n}"), "column": "done" })).await;
    }
    assert_eq!(d.b.send("POST", "/api/archive", json!({})).await.json()["archived"], 61);
    assert_eq!(titles(&d.b.state().await), ["Open"]);
    let first = d.b.get("/api/archive?search=old").await.json();
    assert_eq!((first["total"].as_i64(), first["cards"].as_array().unwrap().len(), first["cards"][0]["title"].as_str()), (Some(60), 50, Some("Old 59")));
    assert_eq!(titles(&d.b.get("/api/archive?search=old&after=50").await.json()).len(), 10);
    assert_eq!(d.b.get("/api/archive?after=x").await.status, 422);
    // Deleting is the person's too, from there.
    assert_eq!(d.b.send("DELETE", &format!("/api/cards/{}", id(&done)), json!({})).await.status, 200);
    assert_eq!(d.b.get("/api/archive").await.json()["total"], 60);
}
