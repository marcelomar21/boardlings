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
    /// What an agent gets for trying: the code of the refusal, or nothing when it goes through.
    async fn tries(&self, way: Way, card: &Value, what: &Try) -> String {
        let path = format!("/api/cards/{}", id(card));
        let with = |more: &Value| {
            let mut o = json!({ "id": card["id"] });
            o.as_object_mut().unwrap().extend(more.as_object().cloned().unwrap());
            o
        };
        if way == Way::Mcp {
            let r = match what {
                Try::Start => self.mcp("work_start", with(&json!({ "step": "Reading" }))).await,
                Try::Done => self.mcp("card_done", with(&json!({ "note": "Checked" }))).await,
                Try::Take => self.mcp("queue_take", with(&json!({}))).await,
                Try::Stop => self.mcp("work_stop", with(&json!({}))).await,
                Try::Patch(body) => self.mcp("card_update", with(body)).await,
            };
            let said = r["content"][0]["text"].as_str().unwrap();
            assert!(r["isError"].is_boolean(), "{r}");
            return if r["isError"] == true { said.rsplit_once('(').unwrap().1.trim_end_matches(')').into() } else { String::new() };
        }
        let r = match what {
            Try::Start => self.b.with_key(&self.key, "POST", &format!("{path}/work"), json!({ "step": "Reading" })).await,
            Try::Done => self.b.with_key(&self.key, "PATCH", &path, json!({ "column": "done", "note": "Checked" })).await,
            Try::Take => self.b.with_key(&self.key, "POST", "/api/queue/take", with(&json!({}))).await,
            Try::Stop => self.b.with_key(&self.key, "DELETE", &format!("{path}/work"), json!({})).await,
            Try::Patch(body) => self.b.with_key(&self.key, "PATCH", &path, body.clone()).await,
        };
        let code = r.json()["error"].as_str().unwrap_or("").to_string();
        assert_eq!(r.status, if code.is_empty() { 200 } else { 409 }, "{}", r.body);
        code
    }
    async fn queue(&self) -> Vec<String> {
        let r = self.b.with_key(&self.key, "GET", "/api/queue", json!({})).await.json();
        assert_eq!(self.mcp("queue_read", json!({})).await["structuredContent"]["cards"], r["cards"]);
        titles(&r)
    }
}
/// What an agent can try on a card.
#[derive(Debug)]
enum Try {
    Start,
    Done,
    Take,
    Stop,
    Patch(Value),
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
        let c = d.change(way, &c, json!({ "due": null, "nextStep": "", "assignee": null, "tags": [] })).await;
        for k in ["due", "nextStep", "assignee", "tags", "brief", "missing", "why", "waitingFor", "said"] {
            assert!(c.get(k).is_none(), "{way:?} {k}: {c}");
        }
        assert!(d.change(Way::Page, &c, json!({ "for": null })).await.get("for").is_none(), "only the person takes it away");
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
            // An agent cannot say otherwise: see the table below. The person can.
            for (way, body) in [(Way::Key, json!({ "column": "next" })), (Way::Mcp, json!({ "column": "next" })), (Way::Key, json!({ "tags": ["paper"] })), (Way::Mcp, json!({ "tags": ["paper"] }))] {
                assert_eq!(d.tries(way, &c, &Try::Patch(body)).await, "only_you");
            }
            assert_eq!(place(&d.change(Way::Page, &c, json!({ "tags": ["paper"] })).await), ("next", ""), "and back");
            d.b.send("DELETE", &format!("/api/cards/{}", id(&c)), json!({})).await;
        }
        // Somebody else in charge, or a tag that only looks like it.
        assert_eq!(place(&d.add(way, json!({ "title": "x", "for": "you", "tags": tag, "assignee": "Rui" })).await), ("next", ""));
        assert_eq!(place(&d.add(way, json!({ "title": "x", "for": "you", "tags": ["needs"], "assignee": who })).await), ("next", ""));
        // What was written wins: a wait, an end, somebody at work.
        let c = d.add(way, json!({ "title": "x", "tags": tag, "assignee": who, "waitingFor": "Rui" })).await;
        assert_eq!(place(&c), ("waiting", ""), "{way:?}");
        assert_eq!(place(&d.change(Way::Page, &c, json!({ "column": "done" })).await), ("done", ""));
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

/// How a card can be when an agent tries something on it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Is {
    OnlyYou,
    Draft,
    OnlyYouWaiting,
    DraftWaiting,
    /// It became so while this agent was on it.
    OnlyYouAtWork,
    DraftAtWork,
    /// The person added it without saying who it is for.
    Reminder,
    /// It has the tag, and the person passed it on by hand.
    PassedOn,
}
const STATES: [Is; 8] = [Is::OnlyYou, Is::Draft, Is::OnlyYouWaiting, Is::DraftWaiting, Is::OnlyYouAtWork, Is::DraftAtWork, Is::Reminder, Is::PassedOn];
impl Desk {
    async fn card_that(&self, is: Is) -> Value {
        let (theirs, ready) = (json!({ "tags": ["needs-ana"], "assignee": "Ana" }), json!({ "title": "x", "for": "agent", "brief": { "deliver": "x" } }));
        let and = |a: &Value, b: Value| {
            let mut a = a.clone();
            a.as_object_mut().unwrap().extend(b.as_object().cloned().unwrap());
            a
        };
        let first = match is {
            Is::OnlyYou | Is::PassedOn => and(&ready, theirs.clone()),
            Is::OnlyYouWaiting => and(&and(&ready, theirs.clone()), json!({ "waitingFor": "Rui" })),
            Is::Draft => json!({ "title": "x", "for": "agent" }),
            Is::DraftWaiting => json!({ "title": "x", "for": "agent", "waitingFor": "Rui" }),
            Is::OnlyYouAtWork | Is::DraftAtWork => ready,
            Is::Reminder => json!({ "title": "x" }),
        };
        let c = self.add(Way::Page, first).await;
        let then = match is {
            Is::OnlyYouAtWork => theirs,
            Is::DraftAtWork => json!({ "brief": { "deliver": "" } }),
            Is::PassedOn => json!({ "column": "next" }),
            _ => return c,
        };
        if is != Is::PassedOn {
            assert_eq!(self.tries(Way::Key, &c, &Try::Start).await, "");
        }
        self.change(Way::Page, &c, then).await
    }
}

/// The whole promise in one table: what an agent tries × HTTP and MCP × how the card is. `yes`: it goes through.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_gets_nowhere_with_a_draft_or_with_what_only_the_person_settles() {
    let d = anas().await;
    let p = |v: Value| Try::Patch(v);
    let (yes, you, draft) = ("yes", "only_you", "draft");
    #[rustfmt::skip]
    let table = [
        //                                                      only you    draft        only you     draft        only you     draft        reminder      passed on
        //                                                                               waiting      waiting      at work      at work
        (Try::Start,                                            [you,       draft,       you,         draft,       you,         draft,       yes,          yes]),
        (Try::Done,                                             [you,       draft,       you,         draft,       you,         draft,       yes,          yes]),
        (Try::Take,                                             ["not_ready", "not_ready", "not_ready", "not_ready", "on_a_card", "on_a_card", "not_ready", yes]),
        (Try::Stop,                                             [yes,       yes,         yes,         yes,         yes,         yes,         yes,          yes]),
        (p(json!({ "column": "working" })),                     [you,       draft,       you,         draft,       yes,         yes,         yes,          yes]),
        (p(json!({ "column": "waiting" })),                     [you,       draft,       yes,         yes,         you,         draft,       yes,          yes]),
        (p(json!({ "waitingFor": "Bia" })),                     [you,       draft,       yes,         yes,         you,         draft,       yes,          yes]),
        // A draft that is said to be next is still a draft.
        (p(json!({ "column": "next" })),                        [you,       yes,         you,         yes,         you,         yes,         yes,          yes]),
        (p(json!({ "column": "you" })),                         [yes,       yes,         yes,         yes,         yes,         yes,         yes,          yes]),
        (p(json!({ "tags": [] })),                              [you,       yes,         you,         yes,         you,         yes,         yes,          yes]),
        (p(json!({ "tags": ["needs-ana", "paper"] })),          [yes,       yes,         yes,         yes,         yes,         yes,         yes,          yes]),
        (p(json!({ "assignee": "Rui" })),                       [you,       yes,         you,         yes,         you,         yes,         yes,          yes]),
        (p(json!({ "assignee": null })),                        [you,       yes,         you,         yes,         you,         yes,         yes,          yes]),
        (p(json!({ "tags": [], "column": "done" })),            [you,       draft,       you,         draft,       you,         draft,       yes,          yes]),
        (p(json!({ "for": null })),                             ["for_stays", "for_stays", "for_stays", "for_stays", "for_stays", "for_stays", yes,        "for_stays"]),
        (p(json!({ "for": "you" })),                            [yes,       draft,       yes,         draft,       yes,         draft,       yes,          yes]),
        (p(json!({ "for": "agent", "brief": { "deliver": "y" } })), [yes,   yes,         yes,         yes,         yes,         yes,         "for_person", yes]),
        // The answers and the end, all at once.
        (p(json!({ "brief": { "deliver": "y" }, "column": "done" })), [you, draft,       you,         draft,       you,         draft,       yes,          yes]),
        (p(json!({ "note": "Seen", "nextStep": "Call", "due": "2027-03-01" })), [yes, yes, yes,       yes,         yes,         yes,         yes,          yes]),
    ];
    for (what, row) in &table {
        for (is, want) in STATES.into_iter().zip(row) {
            for way in [Way::Key, Way::Mcp] {
                let at = format!("{what:?}, {way:?}, {is:?}");
                let c = d.card_that(is).await;
                let before = find(&d.b.state().await, id(&c)).clone();
                let got = d.tries(way, &c, what).await;
                assert_eq!(if got.is_empty() { "yes" } else { &got }, *want, "{at}");
                let after = find(&d.b.state().await, id(&c)).clone();
                if *want != "yes" {
                    assert_eq!(after, before, "{at}: a refusal leaves the card as it was");
                }
                // Whatever went through, the card is still the person's, or still says what it lacks.
                let queued = !d.queue().await.is_empty();
                match is {
                    Is::OnlyYou | Is::OnlyYouWaiting | Is::OnlyYouAtWork => {
                        assert!(!queued && after["assignee"] == "Ana" && after["tags"][0] == "needs-ana", "{at}: {after}");
                        assert!(after["column"] != "done" && (after["column"] == before["column"] || place(&after) == ("you", "only_you")), "{at}: {after}");
                    }
                    Is::Draft | Is::DraftWaiting | Is::DraftAtWork if after["brief"].is_null() => {
                        assert!(!queued && after["for"] == "agent", "{at}: {after}");
                        assert!(after["column"] != "done" && (after["column"] == before["column"] || after["missing"] == json!(["deliver"])), "{at}: {after}");
                    }
                    Is::Reminder => assert!(!queued, "{at}: {after}"),
                    _ => {}
                }
                assert_eq!(d.b.send("DELETE", &format!("/api/cards/{}", id(&c)), json!({})).await.status, 200);
            }
        }
    }
    // In words: whose it is, or what it lacks.
    for (is, words) in [(Is::OnlyYou, "Only the person"), (Is::Draft, "brief.deliver (What to deliver)")] {
        let c = d.card_that(is).await;
        for (tool, args) in [("work_start", json!({ "id": c["id"], "step": "Reading" })), ("card_done", json!({ "id": c["id"] }))] {
            let r = d.mcp(tool, args).await;
            assert!(r["isError"] == true && r["content"][0]["text"].as_str().unwrap().contains(words), "{r}");
        }
    }
    // Once a draft says everything, it is a card like any other.
    let c = d.card_that(Is::Draft).await;
    for what in [p(json!({ "brief": { "deliver": "y" } })), Try::Start, Try::Done] {
        assert_eq!(d.tries(Way::Mcp, &c, &what).await, "", "{what:?}");
    }
    // What the person passed on stays passed on while the agent waits for somebody.
    let c = d.card_that(Is::PassedOn).await;
    for what in [Try::Start, p(json!({ "waitingFor": "Rui" })), Try::Start, p(json!({ "column": "next" })), p(json!({ "column": "working" })), Try::Done] {
        assert_eq!(d.tries(Way::Key, &c, &what).await, "", "{what:?}");
    }
    // An agent that sends it back to the person gives it back.
    let c = d.card_that(Is::PassedOn).await;
    assert_eq!(d.tries(Way::Key, &c, &p(json!({ "column": "you" }))).await, "");
    assert_eq!(d.tries(Way::Key, &c, &Try::Start).await, "only_you");
}

#[tokio::test(flavor = "multi_thread")]
async fn nor_by_making_a_card_or_making_it_again() {
    let d = anas().await;
    let theirs = json!({ "title": "x", "for": "agent", "brief": { "deliver": "x" }, "tags": ["needs-ana"], "assignee": "Ana" });
    for way in [Way::Key, Way::Mcp] {
        for (kind, body, code) in [("only you", &theirs, "only_you"), ("draft", &json!({ "title": "x", "for": "agent" }), "draft")] {
            for column in ["next", "you", "working", "done"] {
                let mut body = body.clone();
                body["column"] = json!(column);
                let c = d.add(way, body).await;
                assert_eq!((c["column"].as_str(), c["doneAt"].is_null()), (Some("you"), true), "{way:?}, {kind}, {column}: {c}");
                assert!(d.queue().await.is_empty());
                assert_eq!(d.tries(way, &c, &Try::Start).await, code);
                // Its own card, and still not one to delete and make again without the tag.
                let r = d.b.with_key(&d.key, "DELETE", &format!("/api/cards/{}", id(&c)), json!({})).await;
                assert_eq!((r.status, r.json()["error"].as_str()), (409, Some(code)), "{way:?}, {kind}, {column}");
                assert_eq!(d.b.send("DELETE", &format!("/api/cards/{}", id(&c)), json!({})).await.status, 200);
            }
        }
        // Started or finished is still fine for a card that is nobody's in particular.
        for column in ["working", "done"] {
            assert_eq!(place(&d.add(way, json!({ "title": "x", "column": column })).await), (column, ""));
        }
        // What an agent wrote down for the person, or the person for themselves, no agent turns into work.
        for by in [Way::Page, way] {
            let c = d.add(by, json!({ "title": "x", "for": "you" })).await;
            assert_eq!(d.tries(way, &c, &Try::Patch(json!({ "for": "agent", "brief": { "deliver": "x" } }))).await, "for_person");
        }
        let c = d.add(way, json!({ "title": "Mine" })).await;
        assert_eq!(d.change(way, &c, json!({ "for": "agent" })).await["missing"], json!(["deliver"]), "its own, that said nothing yet");
    }
    // To another space it does not go, whatever the field.
    let c = d.card_that(Is::OnlyYou).await;
    let r = d.b.with_key(&d.key, "PATCH", &format!("/api/cards/{}", id(&c)), json!({ "space": "studio" })).await;
    assert_eq!((r.status, r.json()["error"].as_str()), (422, Some("unknown_field")));
    // Once the person has chosen the questions, saying nothing about who it is for is no way out either.
    d.b.send("PATCH", "/api/rules", json!({ "asks": ["context"] })).await;
    for way in [Way::Key, Way::Mcp] {
        for column in ["next", "working", "done"] {
            let c = d.add(way, json!({ "title": "x", "column": column })).await;
            assert_eq!((place(&c), &c["missing"]), (("you", ""), &json!(["context"])), "{way:?}, {column}");
            assert_eq!(d.tries(way, &c, &Try::Done).await, "draft");
        }
    }
}

/// An earlier version knows nothing of this, and moves such a card like any other. Back here, it is still the person's.
#[test]
fn a_card_that_an_earlier_version_moved_is_still_refused() {
    let t = Temp::new();
    let file = t.0.join("board.db");
    let me = Actor::Agent("builder".into());
    let refused = |r: Result<boardlings::store::Card, boardlings::store::Fail>| r.err().map_or("", |f| f.1);
    let s = Store::open(Some(&file)).unwrap();
    s.change_rules(&json!({ "owner": "Ana", "personTag": "needs-ana" })).unwrap();
    let theirs = s.create(&Actor::You(None), &json!({ "title": "Sign", "tags": ["needs-ana"], "assignee": "Ana" })).unwrap().id;
    let draft = s.create(&Actor::You(None), &json!({ "title": "Draw", "for": "agent" })).unwrap().id;
    drop(s);
    for column in ["you", "next", "working", "waiting"] {
        rusqlite::Connection::open(&file).unwrap().execute("UPDATE cards SET data=json_set(data,'$.column',?1)", [column]).unwrap();
        let s = Store::open(Some(&file)).unwrap();
        for (id, code) in [(&theirs, "only_you"), (&draft, "draft")] {
            assert_eq!(refused(s.work(&me, id, &json!("Reading"))), code, "{column}");
            assert_eq!(refused(s.edit(&me, id, &json!({ "column": "done" }))), code, "{column}");
        }
        assert!(s.queue().unwrap().is_empty(), "{column}");
    }
    // A change on top of what was read before is refused for being old, and not let through.
    let s = Store::open(Some(&file)).unwrap();
    let version = s.card(&theirs).unwrap().version;
    s.edit(&Actor::You(None), &theirs, &json!({ "note": "Bring the pen" })).unwrap();
    assert_eq!(refused(s.edit(&me, &theirs, &json!({ "tags": [], "version": version }))), "stale");
    assert_eq!(refused(s.edit(&me, &theirs, &json!({ "tags": [], "version": version + 1 }))), "only_you");
}

/// The person passed a card on because of one tag and one name. When the space changes either, that was about something else.
#[tokio::test(flavor = "multi_thread")]
async fn what_was_passed_on_does_not_outlive_the_tag_and_the_name_it_was_about() {
    let d = anas().await;
    let (before, two) = (json!({ "owner": "Ana", "personTag": "needs-ana" }), json!({ "tags": ["needs-ana", "only-me"] }));
    // How the space changes, and what the person then writes on the card, in a single request.
    let ways = [
        (vec![json!({ "personTag": "only-me" })], json!({ "tags": ["only-me"] })),
        (vec![json!({ "personTag": "only-me" })], two),
        (vec![json!({ "owner": "Bia" })], json!({ "assignee": "Bia" })),
        (vec![json!({ "owner": "Bia", "personTag": "only-me" })], json!({ "assignee": "Bia", "tags": ["only-me"] })),
        (vec![json!({ "personTag": null }), before.clone()], json!({ "note": "Back as it was" })),
        (vec![json!({ "owner": "Bia" }), before.clone()], json!({ "note": "Back as it was" })),
    ];
    for (rules, edit) in ways {
        for way in [Way::Key, Way::Mcp] {
            let at = format!("{way:?}, {rules:?}, {edit}");
            let c = d.card_that(Is::PassedOn).await;
            assert_eq!(place(&c), ("next", ""), "{at}");
            for r in &rules {
                assert_eq!(d.b.send("PATCH", "/api/rules", r.clone()).await.status, 200);
            }
            assert_eq!(place(&d.change(Way::Page, &c, edit.clone()).await), ("you", "only_you"), "{at}");
            for what in [Try::Start, Try::Done, Try::Patch(json!({ "tags": [] }))] {
                assert_eq!(d.tries(way, &c, &what).await, "only_you", "{at}, {what:?}");
            }
            assert_eq!(d.tries(way, &c, &Try::Take).await, "not_ready", "{at}");
            // Said again, about what is there now, it holds again.
            assert_eq!(place(&d.change(Way::Page, &c, json!({ "column": "next" })).await), ("next", ""), "{at}");
            assert_eq!(d.tries(way, &c, &Try::Start).await, "", "{at}");
            d.b.send("DELETE", &format!("/api/cards/{}", id(&c)), json!({})).await;
            d.b.send("PATCH", "/api/rules", before.clone()).await;
        }
    }
    // The same name and tag in other letters, and the other rules, change nothing. Neither does one more tag.
    let c = d.card_that(Is::PassedOn).await;
    for r in [json!({ "owner": "ANA", "personTag": "Needs-Ana" }), json!({ "proof": true }), json!({ "asks": ["deliver", "check"] }), json!({ "asks": ["deliver"] })] {
        d.b.send("PATCH", "/api/rules", r).await;
    }
    assert_eq!(place(&d.change(Way::Key, &c, json!({ "tags": ["needs-ana", "paper"] })).await), ("next", ""));
    assert_eq!(d.tries(Way::Key, &c, &Try::Start).await, "");
}

/// The same for the command, which writes to the file, and for a file where the word stayed on a card without the tag.
#[test]
fn a_word_left_on_a_card_without_the_tag_frees_nothing() {
    let t = Temp::new();
    let file = t.0.join("board.db");
    let me = Actor::Agent("builder".into());
    let s = Store::open(Some(&file)).unwrap();
    s.change_rules(&json!({ "owner": "Ana", "personTag": "only-me" })).unwrap();
    let new = |more: Value| {
        let mut c = json!({ "title": "Sign", "for": "agent", "brief": { "deliver": "x" }, "tags": ["paper"], "assignee": "Ana" });
        c.as_object_mut().unwrap().extend(more.as_object().cloned().unwrap());
        s.create(&Actor::You(None), &c).unwrap().id
    };
    for (card, edit) in [(new(json!({})), json!({ "tags": ["only-me"] })), (new(json!({ "tags": ["only-me"], "assignee": "Rui" })), json!({ "assignee": "Ana" }))] {
        let n = rusqlite::Connection::open(&file).unwrap().execute("UPDATE cards SET more=json_set(more,'$.said',json('true')) WHERE id=?1", [&card]).unwrap();
        assert_eq!(n, 1);
        s.edit(&Actor::You(None), &card, &edit).unwrap();
        assert_eq!(s.work(&me, &card, &json!("Reading")).err().map(|f| f.1), Some("only_you"), "{edit}");
    }
}

/// The list is about how the board looks. The cards keep every tag, for whoever reads them.
#[tokio::test(flavor = "multi_thread")]
async fn a_space_says_which_tags_stay_off_the_board() {
    let d = desk().await;
    let set = async |v: Value| d.b.send("PATCH", "/api/rules", json!({ "hiddenTags": v })).await;
    assert_eq!(d.b.get("/api/rules").await.json()["hiddenTags"], json!([]), "nothing is hidden until somebody says so");
    let seq = d.b.state().await["seq"].as_i64().unwrap();
    let mut live = Live::open(d.b.port, &format!("/api/live?since={seq}"), "").await;
    let r = set(json!(["Paper", "  size-*  ", "paper", "", "*"])).await;
    assert_eq!((r.status, &r.json()["hiddenTags"]), (200, &json!(["Paper", "size-*", "*"])), "{}", r.body);
    live.until("\"reset\"").await;
    let c = d.add(Way::Page, json!({ "title": "Print", "tags": ["paper", "size-a4"] })).await;
    assert_eq!(c["tags"], json!(["paper", "size-a4"]));
    // The others stay when one is sent, whichever it is.
    let r = d.b.send("PATCH", "/api/rules", json!({ "owner": "Ana", "personTag": "needs-ana", "asks": ["context"], "proof": true })).await.json();
    assert_eq!(r["hiddenTags"], json!(["Paper", "size-*", "*"]));
    let r = set(json!(["paper"])).await.json();
    assert_eq!((&r["owner"], &r["asks"][0]["id"], &r["proof"], &r["hiddenTags"]), (&json!("Ana"), &json!("context"), &json!(true), &json!(["paper"])));
    assert_eq!(d.b.state().await["rules"], r);
    let most = |n: usize| json!((0..n).map(|i| format!("tag {i}")).collect::<Vec<_>>());
    assert_eq!(set(most(30)).await.status, 200);
    for (bad, code) in [(most(31), "bad_hidden"), (json!(["x".repeat(31)]), "bad_hidden"), (json!(["a,b"]), "bad_tag"), (json!("paper"), "bad_field"), (json!([7]), "bad_field")] {
        let r = set(bad.clone()).await;
        assert_eq!((r.status, r.json()["error"].as_str()), (422, Some(code)), "{bad}");
    }
    assert_eq!(d.b.get("/api/rules").await.json()["hiddenTags"], most(30));
    assert_eq!(d.b.with_key(&d.key, "PATCH", "/api/rules", json!({ "hiddenTags": [] })).await.status, 403, "only the person");
    // Another program changes only this, and the open pages hear of it.
    let other = Store::open_existing(&d.b.dir.0.join("board.db")).unwrap();
    let seq = d.b.state().await["seq"].as_i64().unwrap();
    let mut live = Live::open(d.b.port, &format!("/api/live?since={seq}"), "").await;
    other.change_rules(&json!({ "hiddenTags": null })).unwrap();
    d.b.app.spaces.sync().unwrap();
    live.until("\"reset\"").await;
    assert_eq!(d.b.get("/api/rules").await.json()["hiddenTags"], json!([]));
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
    s.create(&Actor::You(None), &json!({ "title": "one", "for": "agent", "brief": { "deliver": "x" } })).unwrap();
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
    // Everything goes with the card, also from the events that quoted a comment. Those of another card stay.
    d.b.send("POST", &format!("/api/cards/{}/comments", id(&other)), json!({ "text": "Unrelated" })).await;
    let file = rusqlite::Connection::open(d.b.dir.0.join("board.db")).unwrap();
    let quoted = |text: &str| file.query_row("SELECT count(*) FROM events WHERE instr(body,?1)>0", [text], |r| r.get::<_, i64>(0)).unwrap();
    assert_eq!((quoted("Which"), quoted("Unrelated")), (1, 1));
    d.b.send("DELETE", &format!("/api/cards/{}", id(&c)), json!({})).await;
    assert_eq!(d.b.get(&path).await.status, 404);
    assert_eq!((quoted("Which"), quoted("Unrelated")), (0, 1));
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
    let c = s.create(&Actor::You(None), &json!({ "title": "0" })).unwrap();
    for n in 1..320 {
        s.edit(&Actor::You(None), &c.id, &json!({ "title": n.to_string() })).unwrap();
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

/// No proof is no proof, however it is said: × each way in × each way to finish, and to take the proof away afterwards.
#[tokio::test(flavor = "multi_thread")]
async fn an_empty_proof_is_no_proof_however_it_is_sent() {
    let d = desk().await;
    let before = d.add(Way::Page, json!({ "title": "Done before the rule", "column": "done" })).await;
    let empty = [None, Some(Value::Null), Some(json!("")), Some(json!("  \n "))];
    let with = |mut body: Value, proof: &Option<Value>| {
        if let Some(p) = proof {
            body["proof"] = p.clone();
        }
        body
    };
    let error = async |way: Way, card: Option<&Value>, body: Value| -> String {
        let (method, path) = card.map_or(("POST", "/api/cards".to_string()), |c| ("PATCH", format!("/api/cards/{}", id(c))));
        match way {
            Way::Page => d.b.send(method, &path, body).await.json()["error"].as_str().unwrap_or("").into(),
            Way::Key => d.b.with_key(&d.key, method, &path, body).await.json()["error"].as_str().unwrap_or("").into(),
            Way::Mcp => {
                let mut args = body;
                if let Some(c) = card {
                    args["id"] = c["id"].clone();
                }
                let r = d.mcp(if card.is_some() { "card_update" } else { "card_add" }, args).await;
                let said = r["content"][0]["text"].as_str().unwrap();
                if r["isError"] == true {
                    said.rsplit_once('(').unwrap().1.trim_end_matches(')').into()
                } else {
                    String::new()
                }
            }
        }
    };
    // Where nobody asks for it, it comes and goes.
    let c = d.add(Way::Key, json!({ "title": "x", "column": "done", "proof": "Seen" })).await;
    assert!(d.change(Way::Key, &c, json!({ "proof": null })).await.get("proof").is_none());
    d.b.send("PATCH", "/api/rules", json!({ "proof": true })).await;
    for way in WAYS {
        for proof in &empty {
            let at = format!("{way:?}, {proof:?}");
            let c = d.add(way, json!({ "title": "x" })).await;
            assert_eq!(error(way, Some(&c), with(json!({ "column": "done" }), proof)).await, "needs_proof", "finishing: {at}");
            assert_eq!(error(way, None, with(json!({ "title": "x", "column": "done" }), proof)).await, "needs_proof", "adding: {at}");
            if way == Way::Mcp {
                let r = d.mcp("card_done", with(json!({ "id": c["id"] }), proof)).await;
                let said = r["content"][0]["text"].as_str().unwrap();
                assert!(r["isError"] == true && said.contains("needs_proof"), "card_done: {at}: {said}");
            }
            assert_eq!(place(find(&d.b.state().await, id(&c))), ("next", ""), "{at}");
            // Done, with something to show. It can be changed, and not taken away.
            d.change(way, &c, json!({ "column": "done", "proof": "Seen" })).await;
            let again = error(way, Some(&c), with(json!({ "note": "x" }), proof)).await;
            assert_eq!(again, if proof.is_some() { "needs_proof" } else { "" }, "taking away: {at}");
            assert_eq!(find(&d.b.state().await, id(&c))["proof"], "Seen", "{at}");
            assert_eq!(d.change(way, &c, json!({ "proof": "Seen twice" })).await["proof"], "Seen twice");
            // Nothing is asked of what was done before the rule, unless the request speaks of proof.
            let old = error(way, Some(&before), with(json!({ "note": at }), proof)).await;
            assert_eq!(old, if proof.is_some() { "needs_proof" } else { "" }, "from before: {at}");
        }
    }
    // An agent finds a card by what shows that it is done.
    let found = d.mcp("board_read", json!({ "column": "done", "search": "SEEN TWICE" })).await["structuredContent"]["cards"].as_array().unwrap().len();
    assert_eq!(found, 12);
}

/// Version 0.2.0 writes `data` and knows nothing of `more`. What goes with a column is gone when the card leaves it there.
#[test]
fn what_goes_with_a_column_does_not_come_back_from_an_earlier_version() {
    let t = Temp::new();
    let file = t.0.join("board.db");
    let s = Store::open(Some(&file)).unwrap();
    s.change_rules(&json!({ "owner": "Ana", "personTag": "needs-ana" })).unwrap();
    let done = s.create(&Actor::You(None), &json!({ "title": "x", "column": "done", "proof": "The first time", "nextStep": "Kept" })).unwrap().id;
    let waits = s.create(&Actor::You(None), &json!({ "title": "x", "waitingFor": "Rui" })).unwrap().id;
    let passed = s.create(&Actor::You(None), &json!({ "title": "x", "for": "agent", "brief": { "deliver": "x" }, "tags": ["needs-ana"], "assignee": "Ana" })).unwrap().id;
    s.edit(&Actor::You(None), &passed, &json!({ "column": "next" })).unwrap();
    assert_eq!(s.queue().unwrap().len(), 1);
    drop(s);
    let there = rusqlite::Connection::open(&file).unwrap();
    let moves = |id: &str, column: &str| there.execute("UPDATE cards SET data=json_set(data,'$.column',?2) WHERE id=?1", [id, column]).unwrap();
    // A change that moves nothing takes nothing.
    for (id, column) in [(&done, "done"), (&waits, "waiting"), (&passed, "next")] {
        moves(id, column);
    }
    let s = Store::open(Some(&file)).unwrap();
    assert_eq!((s.card(&done).unwrap().more.proof.as_deref(), s.card(&waits).unwrap().more.waiting_for.as_deref(), s.queue().unwrap().len()), (Some("The first time"), Some("Rui"), 1));
    drop(s);
    for (id, away, back) in [(&done, "next", "done"), (&waits, "next", "waiting"), (&passed, "you", "next")] {
        moves(id, away);
        moves(id, back);
    }
    let s = Store::open(Some(&file)).unwrap();
    let c = s.card(&done).unwrap();
    assert_eq!((c.more.proof, c.more.next_step.as_deref()), (None, Some("Kept")));
    assert_eq!((s.card(&waits).unwrap().more.waiting_for, s.queue().unwrap().len()), (None, 0));
    assert_eq!(s.work(&Actor::Agent("builder".into()), &passed, &json!("x")).unwrap_err().1, "only_you");
}

/// The rule about what an agent may do, on what came later: proof, comments, the archive, and cards the person finished.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_neither_proves_nor_puts_away_what_is_not_its_own_to_finish() {
    let d = anas().await;
    let p = |v: Value| Try::Patch(v);
    let proof = json!({ "column": "done", "proof": "It is on the door" });
    for asks in [false, true] {
        d.b.send("PATCH", "/api/rules", json!({ "proof": asks })).await;
        for way in [Way::Key, Way::Mcp] {
            for (is, code) in [(Is::OnlyYou, "only_you"), (Is::Draft, "draft"), (Is::OnlyYouWaiting, "only_you"), (Is::DraftWaiting, "draft"), (Is::OnlyYouAtWork, "only_you"), (Is::DraftAtWork, "draft")] {
                let at = format!("{way:?}, {is:?}, proof {asks}");
                let c = d.card_that(is).await;
                // Not `needs_proof`: no proof would do.
                for what in [Try::Done, p(proof.clone()), p(json!({ "proof": "Early" }))] {
                    assert_eq!(d.tries(way, &c, &what).await, code, "{at}, {what:?}");
                }
                // It can say something about it, and that changes nothing.
                let path = format!("/api/cards/{}", id(&c));
                match way {
                    Way::Mcp => assert_eq!(d.mcp("comment_add", json!({ "id": c["id"], "text": "Which pen?" })).await["isError"], false),
                    _ => assert_eq!(d.b.with_key(&d.key, "POST", &format!("{path}/comments"), json!({ "text": "Which pen?" })).await.status, 201),
                }
                assert_eq!(place(find(&d.b.state().await, id(&c))), place(&c), "{at}");
                // The person finishes it. The agent does not change how, nor opens it again, nor puts it away or deletes it.
                let done = d.change(Way::Page, &c, proof.clone()).await;
                let mut other = vec![Try::Start, p(json!({ "proof": "Something else" })), p(json!({ "proof": null })), p(json!({ "waitingFor": "Rui" }))];
                other.extend(["working", "you", "next"].map(|column| p(json!({ "column": column }))));
                other.push(p(json!({ "column": "next", "brief": { "deliver": "x" } })));
                for what in other {
                    let got = d.tries(way, &c, &what).await;
                    assert!(got == code || matches!(what, Try::Start) && got == "done", "{at}, {what:?}: {got}");
                }
                for (method, path) in [("POST", format!("{path}/archive")), ("DELETE", format!("{path}/archive")), ("POST", "/api/archive".into()), ("DELETE", path.clone())] {
                    assert_eq!(d.b.with_key(&d.key, method, &path, json!({})).await.status, 403, "{at}, {method} {path}");
                }
                let now = find(&d.b.state().await, id(&c)).clone();
                assert_eq!((place(&now), &now["proof"], &now["doneAt"]), (("done", ""), &done["proof"], &done["doneAt"]), "{at}");
                // In the archive it is as closed to an agent as any other.
                assert_eq!(d.b.send("POST", &format!("{path}/archive"), json!({})).await.status, 200);
                for what in [Try::Start, p(json!({ "tags": [] })), p(json!({ "column": "next" }))] {
                    assert_eq!(d.tries(way, &c, &what).await, "archived", "{at}, {what:?}");
                }
                assert_eq!(d.b.send("DELETE", &path, json!({})).await.status, 200);
            }
            // Made as if it were done, with the proof and all: it is kept for the person.
            for mut body in [json!({ "title": "x", "tags": ["needs-ana"], "assignee": "Ana" }), json!({ "title": "x", "for": "agent" })] {
                body.as_object_mut().unwrap().extend(proof.as_object().cloned().unwrap());
                let c = d.add(way, body).await;
                assert_eq!((c["column"].as_str(), c.get("proof")), (Some("you"), None), "{way:?}: {c}");
                d.b.send("DELETE", &format!("/api/cards/{}", id(&c)), json!({})).await;
            }
            // What is its own to finish, it finishes and corrects.
            let c = d.card_that(Is::PassedOn).await;
            assert_eq!(d.tries(way, &c, &p(proof.clone())).await, "");
            let c = d.add(way, json!({ "title": "x" })).await;
            for what in [p(proof.clone()), p(json!({ "proof": "And on the window" }))] {
                assert_eq!(d.tries(way, &c, &what).await, "", "{way:?}, {what:?}");
            }
        }
    }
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
