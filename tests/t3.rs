//! The T3 Code connection, against a made-up T3 Code.
mod common;
use boardlings::{paths, store, t3, util};
use common::*;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::Duration;

fn token_file(b: &Board) -> std::path::PathBuf {
    b.dir.0.join(paths::TOKEN)
}
async fn sign_in(b: &Board) -> String {
    let r = b.send("POST", "/api/t3/connect", json!({})).await;
    assert_eq!(r.status, 200, "{}", r.body);
    r.json()["url"].as_str().unwrap().to_string()
}
async fn waiting(f: &T3Code) -> Board {
    let b = board(Setup { t3: Some(f.port), ..Default::default() }).await;
    assert_eq!(b.send("POST", "/api/t3/find", json!({})).await.json()["state"], "found");
    b
}

#[tokio::test(flavor = "multi_thread")]
async fn conversations_become_cards_and_follow_along() {
    let f = t3_code().await;
    f.set(|f| {
        f.threads = vec![
            thread("run", "running", json!({ "title": "<img src=x onerror=alert(1)>", "pullRequests": [{ "url": "https://example.com/pull/1", "state": "open", "new": 1 }, { "url": "javascript:alert(1)", "state": "open" }, { "url": "https://example.com/pull/2", "state": "strange" }] })),
            thread("kid", "running", json!({ "parentThreadId": "run", "relationshipToParent": "subagent" })),
            thread("ask", "running", json!({ "waitingForInput": true, "link": "javascript:alert(1)" })),
            thread("bad", "failed", json!({})),
            thread("bg", "waiting", json!({ "pendingBackgroundTasks": [{ "taskId": "a", "description": "SECRET COMMAND" }, { "taskId": "b" }] })),
            thread("end", "completed", json!({})),
            thread("old", "completed", json!({ "updatedAt": util::iso(util::now_s() - 90_000) })),
            thread("set", "idle", json!({ "settled": true, "settledAt": util::iso(util::now_s() - 60) })),
            thread("gone", "idle", json!({ "settled": true, "settledAt": util::iso(util::now_s() - 90_000) })),
            thread("new", "idle", json!({})),
            thread("arc", "running", json!({ "archivedAt": util::iso(util::now_s()) })),
        ]
    });
    let b = connected(&f).await;
    let s = b.state().await;
    let mut seen: Vec<(String, String, String, Value)> =
        s["cards"].as_array().unwrap().iter().map(|c| (c["id"].as_str().unwrap().into(), c["column"].as_str().unwrap().into(), c["agent"]["step"].as_str().unwrap_or("-").into(), c["reason"].clone())).collect();
    seen.sort_by(|a, b| a.0.cmp(&b.0));
    let row = |id: &str, col: &str, step: &str, why: Value| (format!("t3-{id}"), col.to_string(), step.to_string(), why);
    assert_eq!(
        seen,
        [
            row("ask", "you", "Needs your answer", json!("input")),
            row("bad", "you", "The last run failed", json!("failed")),
            row("bg", "waiting", "Waiting on 2 background tasks", json!("background")),
            row("end", "done", "-", Value::Null),
            row("new", "done", "-", Value::Null),
            row("old", "done", "-", Value::Null),
            row("run", "working", "Working with 1 subagent", Value::Null),
            row("set", "done", "-", Value::Null),
        ]
    );
    // Only what was settled is done. The others stopped and nobody closed them, and a day does not take them away.
    let resting: Vec<&str> = s["cards"].as_array().unwrap().iter().filter(|c| c["resting"] == true).map(|c| c["id"].as_str().unwrap()).collect();
    assert_eq!(resting, ["t3-end", "t3-old", "t3-new"]);
    assert!(find(&s, "t3-set").get("resting").is_none(), "the field only comes when it is true");
    let c = find(&s, "t3-run");
    // Text stays text: escaping belongs to the page, and nothing here rewrites it.
    assert_eq!(c["title"], "<img src=x onerror=alert(1)>");
    assert_eq!((c["project"].as_str(), c["readOnly"].as_bool(), c["agent"]["name"].as_str(), c["agent"]["kind"].as_str(), c["agent"]["model"].as_str()), (Some("corner-shop"), Some(true), Some("Codex"), Some("codex"), Some("model-x")));
    assert_eq!(c["pulls"], json!([{ "url": "https://example.com/pull/1", "state": "open" }, { "url": "https://example.com/pull/2", "state": null }]));
    assert!(find(&s, "t3-ask")["link"].is_null() && c["link"].is_string());
    assert_eq!((s["t3"]["threads"].as_i64(), s["agents"].as_array().unwrap().len()), (Some(8), 4));
    assert!(!s.to_string().contains("SECRET COMMAND") && !s.to_string().contains("/made/up/path"));
    // Mirrors cannot be written.
    for (m, p) in [("PATCH", "/api/cards/t3-run"), ("DELETE", "/api/cards/t3-run"), ("DELETE", "/api/cards/t3-run/work")] {
        let r = b.send(m, p, json!({ "title": "x" })).await;
        assert_eq!((r.status, r.json()["error"].as_str()), (409, Some("read_only")), "{m} {p}");
    }
    // Nothing changed, so nothing is announced.
    let seq = b.state().await["seq"].clone();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(b.state().await["seq"], seq);
    // It ends: the character leaves, and the event is the one it has always been.
    let mut live = Live::open(b.port, &format!("/api/live?since={seq}"), "").await;
    f.set(|f| f.threads[0]["status"] = json!("completed"));
    f.set(|f| f.threads[1]["status"] = json!("completed"));
    let t = live.until("agent_gone").await;
    assert!(t.contains("\"resting\":true") && t.contains("\"type\":\"done\"") && t.contains("\"before\":{\"column\":\"working\"}"), "{t}");
    f.set(|f| drop(f.threads.remove(0)));
    live.until("\"removed\"").await;
    let calls = f.on.lock().unwrap().calls.clone();
    let mut calls: Vec<&str> = calls.iter().map(String::as_str).collect();
    calls.sort();
    calls.dedup();
    assert_eq!(calls, ["t3_environment_links", "t3_project_list", "t3_thread_list"], "these three tools, and no other");
}

#[test]
fn where_each_conversation_goes() {
    let now = util::now_s();
    let (soon, past) = (util::iso(now + 3600), util::iso(now - 3600));
    let (off, asked) = (json!({ "snoozed": true, "snoozedUntil": soon }), json!({ "waitingForInput": true }));
    let with = |a: &Value, b: Value| {
        let mut a = a.clone();
        a.as_object_mut().unwrap().extend(b.as_object().unwrap().clone());
        a
    };
    let settled = json!({ "settled": true, "settledAt": past });
    for (status, more, to) in [
        // Nobody closed it, however it stopped.
        ("completed", json!({}), "resting"),
        ("interrupted", json!({}), "resting"),
        ("cancelled", json!({}), "resting"),
        ("rolled_back", json!({}), "resting"),
        ("idle", json!({}), "resting"),
        ("completed", json!({ "updatedAt": util::iso(now - 400 * 86400) }), "resting"),
        ("completed", json!({ "updatedAt": null }), "resting"),
        ("completed", settled.clone(), "done"),
        ("failed", settled.clone(), "done"),
        ("completed", json!({ "settled": true, "settledAt": util::iso(now - 90_000) }), "nowhere"),
        ("completed", json!({ "archivedAt": past }), "nowhere"),
        ("dreaming", json!({}), "nowhere"),
        // Who waits for the person, failed, or has something running stays where it was.
        ("completed", asked.clone(), "you"),
        ("running", asked.clone(), "you"),
        ("failed", json!({}), "you"),
        ("waiting", json!({}), "waiting"),
        ("completed", json!({ "pendingBackgroundTasks": [{ "taskId": "b" }] }), "waiting"),
        // Put off until later, with whatever it had to say.
        ("completed", off.clone(), "resting"),
        ("failed", off.clone(), "resting"),
        ("waiting", off.clone(), "resting"),
        ("running", with(&off, asked.clone()), "resting"),
        ("completed", json!({ "snoozedUntil": soon }), "resting"),
        ("failed", json!({ "snoozed": false, "snoozedUntil": past }), "you"),
        ("completed", with(&off, settled.clone()), "done"),
        // Back to work.
        ("running", off.clone(), "working"),
        ("queued", off.clone(), "working"),
        ("running", json!({}), "working"),
    ] {
        let cards = t3::to_cards(&[thread("a", status, more.clone())], &HashMap::new(), now);
        let place = cards.first().map_or("nowhere".into(), |c| if c.resting { "resting".into() } else { json!(c)["column"].as_str().unwrap().to_string() });
        assert_eq!(place, to, "{status} {more}");
        // Whoever does not know the field finds these cards where they have always been, with nobody on them.
        assert!(cards.iter().all(|c| !c.resting || (c.column == store::Column::Done && c.agent.is_none() && c.reason.is_none() && c.read_only)), "{status} {more}");
    }
    // Its subagents still run, so it is not at rest.
    let rows = [thread("a", "completed", json!({})), thread("kid", "running", json!({ "parentThreadId": "a", "relationshipToParent": "subagent" }))];
    let cards = t3::to_cards(&rows, &HashMap::new(), now);
    assert!(cards.len() == 1 && !cards[0].resting && cards[0].column == store::Column::Waiting);
}

/// The version before called done what is only resting. The first reading after the update sorts dozens of cards at once.
#[tokio::test(flavor = "multi_thread")]
async fn sorting_out_what_was_called_done_is_not_a_parade() {
    let f = t3_code().await;
    let rows = |settled: usize| (0..40).map(|n| thread(&format!("n{n}"), "completed", if n < settled { json!({ "settled": true, "settledAt": util::iso(util::now_s() - 60) }) } else { json!({}) })).collect::<Vec<_>>();
    f.set(|f| f.threads = rows(40));
    let b = connected(&f).await;
    b.until("all of them", |b| b["cards"].as_array().unwrap().len() == 40).await;
    let resting = |b: &Value| b["cards"].as_array().unwrap().iter().filter(|c| c["resting"] == true).count();
    let from = b.state().await["seq"].clone();
    let mut live = Live::open(b.port, &format!("/api/live?since={from}"), "").await;
    f.set(|f| f.threads = rows(10));
    b.until("sorted out", |b| resting(b) == 30).await;
    b.send("POST", "/api/cards", json!({ "title": "Marker" })).await;
    let heard = live.until("Marker").await;
    assert!(heard.contains("\"reset\"") && !heard.contains("t3-n"), "{heard}");
    // A few are told one by one.
    f.set(|f| f.threads = rows(12));
    let heard = live.until("t3-n11").await;
    assert!(heard.contains("\"edited\"") && !heard.contains("\"reset\""), "{heard}");
}

#[tokio::test(flavor = "multi_thread")]
async fn reads_every_page_and_every_shape_of_answer() {
    let f = t3_code().await;
    f.set(|f| {
        f.page = 7;
        f.threads = (0..30).map(|n| thread(&format!("n{n}"), "running", json!({}))).collect();
    });
    let b = connected(&f).await;
    assert_eq!(b.state().await["cards"].as_array().unwrap().len(), 30);
    // An older T3 Code that refuses our filters, answering as an event stream, after forgetting the session.
    f.set(|f| (f.old, f.event_stream, f.forget_session) = (true, true, true));
    f.set(|f| drop(f.threads.pop()));
    b.until("29 cards", |b| b["cards"].as_array().unwrap().len() == 29 && b["t3"]["state"] == "connected").await;
    assert!(f.on.lock().unwrap().sessions >= 2);
}

#[test]
fn missing_and_strange_fields_do_no_harm() {
    let rows = [
        json!({}),
        json!(null),
        json!("text"),
        json!({ "threadId": 7, "status": "running" }),
        json!({ "threadId": "bare", "status": "running" }),
        json!({ "threadId": "future", "status": "dreaming" }),
        json!({ "threadId": "odd/../id?x", "status": "running", "title": 5, "link": {}, "pullRequests": "no", "pendingBackgroundTasks": 3, "updatedAt": "yesterday", "model": null }),
        json!({ "threadId": "loop1", "status": "running", "parentThreadId": "loop2", "relationshipToParent": "subagent" }),
        json!({ "threadId": "loop2", "status": "running", "parentThreadId": "loop1", "relationshipToParent": "subagent" }),
        json!({ "threadId": "orphan", "status": "running", "parentThreadId": "elsewhere", "relationshipToParent": "subagent" }),
        json!({ "threadId": "fork", "status": "running", "parentThreadId": "bare", "relationshipToParent": "fork" }),
        json!({ "threadId": "end", "status": "completed" }),
        json!({ "threadId": "bare", "status": "failed" }),
    ];
    let cards = t3::to_cards(&rows, &HashMap::new(), util::now_s());
    let ids: Vec<&str> = cards.iter().map(|c| c.id.as_str()).collect();
    assert_eq!((ids.len(), ids[0], ids[2], ids[3]), (4, "t3-bare", "t3-fork", "t3-end"), "a subagent gets no card, even when nobody knows its mother");
    assert!(cards[3].resting, "without a date it is still at rest");
    assert!(ids[1].len() == 35 && ids[1][3..].bytes().all(|b| b.is_ascii_hexdigit()));
    assert_eq!((cards[0].title.as_str(), cards[0].agent.as_ref().unwrap().name.as_str()), ("Untitled", "Agent"));
    // Only a conversation without a title gets ours. One called like that has a title.
    let named = t3::to_cards(&[json!({ "threadId": "named", "status": "running", "title": "Untitled" })], &HashMap::new(), util::now_s());
    let of = |c: &boardlings::store::Card| json!(c)["untitled"].clone();
    assert_eq!((named[0].title.as_str(), of(&named[0]), of(&cards[0])), ("Untitled", Value::Null, json!(true)));
}

#[test]
fn the_name_of_an_agent_never_has_the_nickname_of_the_account() {
    for (instance, name) in [
        ("claudeAgent", "Claude"),
        ("claudeAgent_corner_desk", "Claude"),
        ("claude-corner-desk", "Claude"),
        ("codex", "Codex"),
        ("codex_corner_desk", "Codex"),
        ("cursor_corner_desk", "Cursor"),
        ("opencode_corner_desk", "OpenCode"),
        ("openCode_corner_desk", "OpenCode"),
        ("workshop_corner_desk", "Workshop"),
        ("someNewAgent_corner_desk", "Some New"),
        ("claudeAgent:corner_desk", "Claude"),
        ("claudeAgent.corner", "Claude"),
        ("claudeAgent corner desk", "Claude"),
        ("claudeAgent＿corner", "Claude"),
        ("workshop/corner", "Workshop"),
        ("_", "Agent"),
        ("GPTAgent_corner_desk", "GPT"),
        ("GPTHelper_corner_desk", "GPT Helper"),
        ("openAI_corner_desk", "Open AI"),
        ("x_corner_desk", "X"),
        ("Agent", "Agent"),
        ("_corner_desk", "Agent"),
        ("aVeryLongKindOfAgentThatNobodyKnowsYet_corner_desk", "A Very Long Kind Of Age…"),
    ] {
        let cards = t3::to_cards(&[json!({ "threadId": "a", "status": "running", "providerInstanceId": instance, "model": "claude-opus-5-6" })], &HashMap::new(), util::now_s());
        let agent = cards[0].agent.as_ref().unwrap();
        // What was there before stays as it came: other programs may read it.
        assert_eq!((agent.name.as_str(), agent.kind.as_str(), agent.model.as_deref()), (name, instance, Some("claude-opus-5-6")));
    }
}

/// Version 0.2.0 stored the nickname as the name. T3 Code may be closed when the new version opens, so nothing comes to correct it.
#[tokio::test(flavor = "multi_thread")]
async fn a_folder_of_the_version_before_loses_the_nicknames_before_t3_code_answers() {
    let f = t3_code().await;
    let b = waiting(&f).await;
    assert_eq!(b.get(&f.approve(&sign_in(&b).await)).await.status, 200);
    let thread = |id: &str, kind: Value| thread(id, "running", json!({ "providerInstanceId": kind }));
    let rows = [thread("a", json!("claudeAgent_corner_desk")), thread("b", json!("workshop_corner_desk")), thread("c", json!("codex")), thread("d", Value::Null)];
    let file = b.dir.0.join(paths::DATABASE);
    let before = store::Store::open(Some(&file)).unwrap();
    before.mirror(store::Source::T3, t3::to_cards(&rows, &HashMap::new(), util::now_s())).unwrap();
    // A card of the person that says the same words is theirs.
    before.create(&store::Actor::You(None), &json!({ "title": "claudeAgent_corner_desk" })).unwrap();
    drop(before);
    let sql = rusqlite::Connection::open(&file).unwrap();
    sql.execute_batch(
        "UPDATE cards SET data=json_set(data,'$.agent.name',data->>'$.agent.kind') WHERE source='t3' AND data->>'$.agent.kind' LIKE '%desk';
         UPDATE agents SET data=json_set(data,'$.name',data->>'$.kind') WHERE source='t3' AND data->>'$.kind' LIKE '%desk';
         UPDATE events SET body=json_set(body,'$.card.agent.name',body->>'$.card.agent.kind') WHERE body->>'$.card.agent.kind' LIKE '%desk';
         UPDATE events SET body=json_set(body,'$.agent.name',body->>'$.agent.kind') WHERE body->>'$.agent.kind' LIKE '%desk';
         INSERT INTO events(source,body) VALUES('t3','not json');",
    )
    .unwrap();
    let stored = || {
        let mut all: Vec<(String, String)> = vec![];
        for q in ["SELECT 'card '||id, data FROM cards ORDER BY id", "SELECT 'agent '||id, data FROM agents ORDER BY id", "SELECT 'event '||seq, body FROM events ORDER BY seq"] {
            let mut q = sql.prepare(q).unwrap();
            all.extend(q.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(Result::unwrap));
        }
        all
    };
    let old = stored();
    let named = |rows: &[(String, String)]| rows.iter().filter(|r| r.1.contains(r#""name":"claudeAgent_corner_desk""#) || r.1.contains(r#""name":"workshop_corner_desk""#)).count();
    assert_eq!(named(&old), 8, "two cards, two agents and the events of each");

    drop(store::Store::open(Some(&file)).unwrap());
    let new = stored();
    assert_eq!(named(&new), 0);
    // Nothing else changed, so the version before still opens it and loses nothing.
    let same = |s: &str| {
        let Ok(mut v) = serde_json::from_str::<Value>(s) else { return s.to_string() };
        for at in ["/name", "/agent/name", "/card/agent/name"] {
            v.pointer_mut(at).map(Value::take);
        }
        v.to_string()
    };
    assert_eq!(new.len(), old.len() + 1, "an open page is told to read the board again");
    assert!(new.last().unwrap().1.contains("\"type\":\"reset\""));
    assert!(old.iter().zip(new.iter()).all(|(o, n)| o.0 == n.0 && same(&o.1) == same(&n.1)));
    drop(store::Store::open(Some(&file)).unwrap());
    assert_eq!(stored(), new, "once is enough");
    sql.execute("DELETE FROM events WHERE body='not json'", []).unwrap();

    f.set(|f| f.down = true);
    let b = board_in(b.dir.clone(), Setup { t3: Some(f.port), background: true, ..Default::default() }).await;
    let s = b.state().await;
    for (id, name, kind) in [("t3-a", "Claude", "claudeAgent_corner_desk"), ("t3-b", "Workshop", "workshop_corner_desk"), ("t3-c", "Codex", "codex"), ("t3-d", "Agent", "")] {
        let agent = &find(&s, id)["agent"];
        assert_eq!((agent["name"].as_str(), agent["kind"].as_str()), (Some(name), Some(kind)));
        assert_eq!(s["agents"].as_array().unwrap().iter().find(|a| a["id"] == id).unwrap()["name"], name);
    }
    assert!(s["t3"]["state"] != "connected" && s["cards"].as_array().unwrap().len() == 5, "{}", s["t3"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_token_stays_in_its_file() {
    let f = t3_code().await;
    f.set(|f| f.threads = vec![thread("a", "running", json!({}))]);
    let b = connected(&f).await;
    let file = token_file(&b);
    assert!(std::fs::read_to_string(&file).unwrap().contains(TOKEN));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
    }
    let mut seen = b.state().await.to_string();
    for p in ["/t3-token.json", "/api/t3", "/health", "/"] {
        seen += &b.get(p).await.body;
    }
    seen += &b.send("POST", "/api/t3/find", json!({})).await.body;
    seen += &Live::open(b.port, "/api/live?since=0", "").await.until("connected").await;
    for e in std::fs::read_dir(&b.dir.0).unwrap().map(|e| e.unwrap()).filter(|e| e.file_name() != paths::TOKEN) {
        seen += &String::from_utf8_lossy(&std::fs::read(e.path()).unwrap());
    }
    assert!(!seen.contains(TOKEN) && !seen.contains("made-up.token"));
}

#[tokio::test(flavor = "multi_thread")]
async fn asks_for_read_only_and_gives_back_anything_more() {
    let f = t3_code().await;
    for scope in ["orchestration:read orchestration:operate", "orchestration:operate", "", "ORCHESTRATION:READ"] {
        f.set(|f| f.scope = scope.into());
        let b = waiting(&f).await;
        let r = b.get(&f.approve(&sign_in(&b).await)).await;
        assert!(r.status == 400 && r.body.contains("Read only"), "{scope}: {}", r.body);
        assert!(!token_file(&b).exists());
        let s = b.state().await;
        assert_eq!((s["t3"]["state"].as_str(), f.on.lock().unwrap().tokens.len()), (Some("found"), 0));
        assert!(s["t3"]["message"].as_str().unwrap().contains("Right before you approve") && s["t3"]["code"] == "not_read_only");
    }
    assert_eq!(f.on.lock().unwrap().revoked.len(), 4);
    f.set(|f| f.refuse_revoke = true);
    let b = waiting(&f).await;
    assert!(b.get(&f.approve(&sign_in(&b).await)).await.body.contains("revoke it in T3 Code"));
    assert_eq!(b.state().await["t3"]["code"], "not_read_only_left");
    let reg = f.on.lock().unwrap().registered[0].clone();
    assert_eq!((reg["scope"].as_str(), reg["token_endpoint_auth_method"].as_str()), (Some(t3::SCOPE), Some("none")));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_forged_return_gets_nothing() {
    let f = t3_code().await;
    let b = waiting(&f).await;
    let url = sign_in(&b).await;
    let q = query(&url);
    assert_eq!(q["redirect_uri"], format!("http://127.0.0.1:{}/t3/callback", b.port));
    assert!(q["state"].len() >= 43 && q["code_challenge"].len() == 43 && !url.contains("verifier"));
    let good = f.approve(&url);
    for forged in ["/t3/callback", "/t3/callback?code=x", "/t3/callback?code=x&state=", "/t3/callback?code=x&state=guess"] {
        let r = b.get(forged).await;
        assert!(r.status == 400 && r.body.contains("data-t=\"t3_old_link\">This sign-in link is not valid any more"), "{forged}");
        assert_eq!(b.state().await["t3"]["state"], "connecting");
    }
    // Text from the address never reaches the page.
    let r = b.get("/t3/callback?error=%3Cscript%3E&error_description=%3Cscript%3Ealert(1)%3C/script%3E&state=%3Cscript%3E").await;
    assert!(!r.body.contains("alert") && !r.body.contains("<script>") && r.status == 400 && r.body.contains("not valid any more"), "{}", r.body);
    // It arrives as a navigation from T3 Code, and only that way when it comes from another site.
    let nav = [("Sec-Fetch-Site", "cross-site"), ("Sec-Fetch-Mode", "no-cors"), ("Sec-Fetch-Dest", "image")];
    assert_eq!(raw(b.port, "GET", &good, &nav, None).await.status, 403);
    let nav = [("Sec-Fetch-Site", "cross-site"), ("Sec-Fetch-Mode", "navigate"), ("Sec-Fetch-Dest", "document")];
    assert_eq!(raw(b.port, "GET", &good, &nav, None).await.status, 200);
    // Once only.
    assert_eq!(b.get(&good).await.status, 400);
    assert_eq!(b.send("POST", "/api/t3/connect", json!({})).await.status, 409);

    // Another issuer, a refusal, and a code that does not match the verifier.
    let b = waiting(&f).await;
    let back = f.approve(&sign_in(&b).await);
    assert!(b.get(&back.replace("&iss=http", "&iss=https")).await.body.contains("did not come from"));
    assert_eq!(b.get(&back).await.status, 400);
    let state = query(&sign_in(&b).await)["state"].clone();
    assert!(b.get(&format!("/t3/callback?error=access_denied&state={state}")).await.body.contains("not approved"));
    let (one, two) = (f.approve(&sign_in(&b).await), sign_in(&b).await);
    let code = one.split("code=").nth(1).unwrap().split('&').next().unwrap();
    assert_eq!(b.get(&format!("/t3/callback?code={code}&state={}", query(&two)["state"])).await.status, 400);
    assert!(!token_file(&b).exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_return_works_without_our_cookie_when_the_board_is_locked() {
    let f = t3_code().await;
    let b = board(Setup { t3: Some(f.port), host: Some("board.example"), ..Default::default() }).await;
    let key = b.app.access.new_access_key().unwrap();
    let r = b.send("POST", "/enter", json!({ "key": key })).await;
    let cookie = r.header("set-cookie").unwrap().split(';').next().unwrap().to_string();
    let r = raw(b.port, "POST", "/api/t3/connect", &[("X-Boardlings", "1"), ("Cookie", &cookie)], None).await;
    let good = f.approve(r.json()["url"].as_str().unwrap());
    assert_eq!(b.get("/t3/callback?code=x&state=guess").await.status, 401);
    assert_eq!(b.get(&good).await.status, 200);
    assert_eq!(b.get(&good).await.status, 401);
}

#[tokio::test(flavor = "multi_thread")]
async fn http_only_goes_to_a_t3_code_on_this_computer() {
    let f = t3_code().await;
    let b = board(Setup::default()).await;
    for (o, why) in [("http://example.com:3773", "plain_http"), ("http://192.0.2.9:3773/mcp", "plain_http"), ("http://127.0.0.1@example.com:3773", "bad_origin"), ("https://127.0.0.1@example.com", "bad_origin"), ("nonsense", "bad_origin")] {
        let r = b.send("POST", "/api/t3/find", json!({ "origin": o })).await;
        assert_eq!((r.status, r.json()["error"].as_str()), (422, Some(why)), "{o}");
    }
    assert_eq!(b.send("POST", "/api/t3/find", json!({ "origin": 5 })).await.status, 422);
    assert_eq!(b.send("POST", "/api/t3/connect", json!({})).await.status, 503);
    // Something else answers at that port: not T3 Code.
    let other = board(Setup::default()).await;
    assert_eq!(b.send("POST", "/api/t3/find", json!({ "origin": format!("http://127.0.0.1:{}", other.port) })).await.json()["state"], "not_found");
    let there = json!({ "origin": format!("http://127.0.0.1:{}/mcp", f.port) });
    assert_eq!(b.send("POST", "/api/t3/find", there.clone()).await.json()["state"], "found");
    // Its doors have to be at the same place.
    f.set(|f| f.issuer = Some("http://example.com".into()));
    assert_eq!(b.send("POST", "/api/t3/find", there).await.json()["state"], "not_found");
    assert_eq!(f.on.lock().unwrap().registered.len(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn survives_t3_code_going_away() {
    let f = t3_code().await;
    f.set(|f| f.threads = vec![thread("a", "running", json!({}))]);
    let b = connected(&f).await;
    f.set(|f| f.down = true);
    // One answer can carry the cards from just before and the state from just after, so wait for both.
    let s = b.until("lost", |b| b["t3"]["state"] == "lost" && b["agents"][0]["state"] == "away").await;
    // The card stays, and its character stops pretending.
    assert_eq!((find(&s, "t3-a")["agent"]["state"].as_str(), s["agents"][0]["state"].as_str()), (Some("away"), Some("away")));
    f.set(|f| f.down = false);
    b.until("back", |b| b["t3"]["state"] == "connected" && b["agents"][0]["state"] == "working").await;
    f.set(|f| f.garbage = true);
    let s = b.until("lost again", |b| b["t3"]["state"] == "lost").await;
    assert!(s["t3"]["message"].as_str().unwrap().contains("does not understand"));
    f.set(|f| f.garbage = false);
    b.until("back again", |b| b["t3"]["state"] == "connected").await;
    // Revoked in T3 Code: the token and the cards go.
    f.set(|f| f.tokens.clear());
    // One answer can carry the cards from just before and the state from just after: a `reset` follows it.
    b.until("expired", |b| b["t3"]["state"] == "expired" && b["cards"] == json!([])).await;
    assert!(!token_file(&b).exists());
    let r = b.get(&f.approve(&sign_in(&b).await)).await;
    assert_eq!(r.status, 200);
    b.until("connected again", |b| b["t3"]["state"] == "connected" && b["cards"].as_array().unwrap().len() == 1).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn disconnecting_clears_both_sides() {
    let f = t3_code().await;
    f.set(|f| f.threads = vec![thread("a", "running", json!({}))]);
    let b = connected(&f).await;
    b.send("POST", "/api/cards", json!({ "title": "mine" })).await;
    let r = b.send("POST", "/api/t3/disconnect", json!({})).await;
    assert_eq!((r.status, r.json()), (200, json!({ "revoked": true })));
    let s = b.state().await;
    assert_eq!((s["cards"].as_array().unwrap().len(), s["agents"].as_array().unwrap().len(), s["t3"]["state"].as_str()), (1, 0, Some("found")));
    assert!(!token_file(&b).exists() && f.on.lock().unwrap().revoked == [TOKEN]);

    // T3 Code is closed: everything here still goes, and the person is told.
    let b = connected(&f).await;
    f.set(|f| f.down = true);
    assert_eq!(b.send("POST", "/api/t3/disconnect", json!({})).await.json(), json!({ "revoked": false }));
    let s = b.state().await;
    assert!(s["cards"] == json!([]) && !token_file(&b).exists() && s["t3"]["message"].as_str().unwrap().contains("Revoke"));
    f.set(|f| f.down = false);

    // `boardlings disconnect` in a terminal, under a running board.
    let b = connected(&f).await;
    let mut live = Live::open(b.port, &format!("/api/live?since={}", b.state().await["seq"]), "").await;
    assert_eq!(t3::disconnect_file(&token_file(&b)).await.unwrap(), Some(true));
    live.until("\"reset\"").await;
    b.until("found", |b| b["t3"]["state"] == "found" && b["cards"] == json!([])).await;

    // The command empties the spaces by itself. The open page hears of it even when the board finds nothing left to take out.
    let b = connected(&f).await;
    let mut live = Live::open(b.port, &format!("/api/live?since={}", b.state().await["seq"]), "").await;
    std::fs::remove_file(token_file(&b)).unwrap();
    boardlings::spaces::forget_t3(token_file(&b).parent().unwrap(), &b.app.access).unwrap();
    live.until("\"reset\"").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_left_to_revoke_stays_until_the_person_acts() {
    let f = t3_code().await;
    let b = waiting(&f).await;
    assert_eq!(b.get(&f.approve(&sign_in(&b).await)).await.status, 200);
    // A board that opens already connected, as on any other day.
    let b = board_in(b.dir.clone(), Setup { t3: Some(f.port), look_again: Some(20), background: true, ..Default::default() }).await;
    b.until("connected", |b| b["t3"]["state"] == "connected").await;
    f.set(|f| f.down = true);
    assert_eq!(b.send("POST", "/api/t3/disconnect", json!({})).await.json(), json!({ "revoked": false }));
    // One look asks at most twice, so this is several of them.
    let looks = async || {
        let (t, from) = (std::time::Instant::now(), f.on.lock().unwrap().asked);
        while f.on.lock().unwrap().asked < from + 8 {
            assert!(t.elapsed() < Duration::from_secs(10), "it stopped looking");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    let told = |s: &Value| s["t3"]["message"].as_str().is_some_and(|m| m.contains("Revoke Boardlings there"));
    looks().await;
    let s = b.state().await;
    assert!(s["t3"]["state"] == "not_found" && told(&s), "{}", s["t3"]);
    // T3 Code is back, which is when it can be revoked.
    f.set(|f| f.down = false);
    b.until("found", |b| b["t3"]["state"] == "found").await;
    looks().await;
    let s = b.state().await;
    assert!(s["t3"]["state"] == "found" && told(&s), "{}", s["t3"]);
    // The person looks again: they have read it.
    let s = b.send("POST", "/api/t3/find", json!({})).await.json();
    assert_eq!((s["state"].as_str(), s["message"].as_str()), (Some("found"), None));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_look_that_was_on_its_way_does_not_bring_the_old_address_back() {
    let (old, new) = (t3_code().await, t3_code().await);
    let b = board(Setup { t3: Some(old.port), look_again: Some(20), background: true, ..Default::default() }).await;
    b.until("found", |b| b["t3"]["origin"] == old.origin.as_str()).await;
    // From now on there is always a look at the old address under way.
    old.set(|f| f.slow_doors = Duration::from_millis(200));
    tokio::time::sleep(Duration::from_millis(100)).await;
    let r = b.send("POST", "/api/t3/find", json!({ "origin": new.origin })).await.json();
    assert_eq!(r["origin"], new.origin.as_str());
    for _ in 0..20 {
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!(b.state().await["t3"]["origin"], new.origin.as_str());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn connecting_ends_the_example_and_survives_a_restart() {
    let f = t3_code().await;
    f.set(|f| f.threads = vec![thread("a", "running", json!({}))]);
    let b = board(Setup { t3: Some(f.port), demo: true, ..Default::default() }).await;
    // It follows T3 Code in a runtime of its own, which can end the way a program does.
    let life = tokio::runtime::Runtime::new().unwrap();
    {
        let _inside = life.enter();
        boardlings::http::background(&b.app);
    }
    assert_eq!(b.state().await["demo"], true);
    b.get(&f.approve(&sign_in(&b).await)).await;
    // The answer reads the cards before the state, so it may say connected a moment before it has them.
    b.until("connected", |b| b["t3"]["state"] == "connected" && b["demo"] == false && b["cards"].as_array().unwrap().len() == 1).await;
    let dir = b.dir.clone();
    // Two programs never share a folder: the first one ends, and only then the second one opens.
    tokio::task::spawn_blocking(move || drop(life)).await.unwrap();
    // The same folder, opened again, before the first answer from T3 Code.
    let again = board_in(dir, Setup { t3: Some(f.port), ..Default::default() }).await;
    let s = again.state().await;
    assert_eq!((s["t3"]["state"].as_str(), s["agents"][0]["state"].as_str()), (Some("connecting"), Some("away")));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_token_never_goes_to_another_user() {
    let f = t3_code().await;
    f.set(|f| f.threads = vec![thread("a", "running", json!({}))]);
    let b = connected(&f).await;
    // T3 Code closes and another user of this computer takes its port.
    STRANGERS.lock().unwrap().insert(f.port);
    f.set(|f| f.hang_up = true);
    let s = b.until("lost", |b| b["t3"]["state"] == "lost").await;
    assert!(s["t3"]["message"].as_str().unwrap().contains("Another user"), "{}", s["t3"]);
    let asked = f.on.lock().unwrap().asked;
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(f.on.lock().unwrap().asked, asked, "nothing was sent");
    // The token is still there for when T3 Code is back.
    assert!(token_file(&b).exists());
    STRANGERS.lock().unwrap().remove(&f.port);
    b.until("back", |b| b["t3"]["state"] == "connected").await;
    // Revoking sends the token too.
    STRANGERS.lock().unwrap().insert(f.port);
    b.until("lost again", |b| b["t3"]["state"] == "lost").await;
    let asked = f.on.lock().unwrap().asked;
    assert_eq!(b.send("POST", "/api/t3/disconnect", json!({})).await.json(), json!({ "revoked": false }));
    assert_eq!((f.on.lock().unwrap().asked, token_file(&b).exists()), (asked, false));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sign_in_never_goes_through_another_user() {
    let f = t3_code().await;
    let b = waiting(&f).await;
    let back = f.approve(&sign_in(&b).await);
    STRANGERS.lock().unwrap().insert(f.port);
    let asked = f.on.lock().unwrap().asked;
    let r = b.get(&back).await;
    assert!(r.status == 400 && r.body.contains("Another user"), "{}", r.body);
    let s = b.send("POST", "/api/t3/find", json!({})).await.json();
    assert!(s["state"] == "not_found" && s["message"].as_str().unwrap().contains("Another user"), "{s}");
    assert_eq!(b.send("POST", "/api/t3/connect", json!({})).await.status, 503);
    assert_eq!(f.on.lock().unwrap().asked, asked, "nothing was sent");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_slow_t3_code_is_not_called_another_user() {
    let f = t3_code().await;
    let b = connected(&f).await;
    SLOW.lock().unwrap().insert(f.port);
    f.set(|f| f.hang_up = true);
    let s = b.until("lost", |b| b["t3"]["state"] == "lost").await;
    let said = |s: &Value| s["message"].as_str().unwrap_or("").contains("could not confirm in time");
    assert!(said(&s["t3"]), "{}", s["t3"]);
    let asked = f.on.lock().unwrap().asked;
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!((f.on.lock().unwrap().asked, token_file(&b).exists()), (asked, true), "nothing was sent, and the token waits");
    SLOW.lock().unwrap().remove(&f.port);
    b.until("back", |b| b["t3"]["state"] == "connected").await;
    // The same while signing in, and while looking for it.
    let b = waiting(&f).await;
    let back = f.approve(&sign_in(&b).await);
    SLOW.lock().unwrap().insert(f.port);
    let r = b.get(&back).await;
    assert!(r.status == 400 && r.body.contains("could not confirm in time"), "{}", r.body);
    let s = b.send("POST", "/api/t3/find", json!({})).await.json();
    assert!(s["state"] == "not_found" && said(&s), "{s}");
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[tokio::test(flavor = "multi_thread")]
async fn a_connection_taken_too_late_gets_nothing() {
    use boardlings::client::{owner, Line, Origin, Silence};
    use std::time::Duration;
    use tokio::io::AsyncReadExt;
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let to = Origin::parse(&format!("http://{}", l.local_addr().unwrap())).unwrap();
    let got = tokio::spawn(async move {
        // The check gives up after a second, plus one last look.
        tokio::time::sleep(Duration::from_secs(4)).await;
        let mut all = vec![];
        l.accept().await.unwrap().0.read_to_end(&mut all).await.unwrap();
        all
    });
    let a = Line::new(&to, owner).call(hyper::Method::GET, "/", &[("authorization", "Bearer made-up")], String::new(), Duration::from_secs(5)).await;
    assert_eq!(a.err(), Some(Silence::Unproven));
    assert!(got.await.unwrap().is_empty());
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[tokio::test(flavor = "multi_thread")]
async fn the_system_says_who_answers() {
    use boardlings::client::{owner, Who};
    use std::{net::SocketAddr, time::Duration};
    use tokio::net::{TcpListener, TcpStream};
    for at in ["127.0.0.1:0", "0.0.0.0:0"] {
        let l = TcpListener::bind(at).await.unwrap();
        let theirs = SocketAddr::from(([127, 0, 0, 1], l.local_addr().unwrap().port()));
        let c = TcpStream::connect(theirs).await.unwrap();
        let ours = c.local_addr().unwrap();
        // Nobody took the connection. That a program of ours listens there is no proof: it may have come later.
        assert_eq!(owner(ours, theirs).await, Who::Unproven, "{at}");
        // A T3 Code that needs a moment to take it is waited for.
        let taken = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(300)).await;
            l.accept().await.unwrap()
        });
        assert_eq!(owner(ours, theirs).await, Who::Ours, "{at}");
        let _taken = taken.await.unwrap();
        assert_eq!(owner("127.0.0.1:1".parse().unwrap(), theirs).await, Who::Unproven, "a connection that is not there");
    }
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn the_t3_program_is_asked_before_the_usual_port() {
    use std::os::unix::fs::PermissionsExt;
    let (usual, real) = (t3_code().await, t3_code().await);
    let d = Temp::new();
    let cli = d.0.join("t3");
    std::fs::write(&cli, format!("#!/bin/sh\ncase \"$1\" in --help) echo '  mcp   For agents' ;; mcp) echo '{{\"url\":\"http://127.0.0.1:{}/mcp\"}}' ;; esac\n", real.port)).unwrap();
    std::fs::set_permissions(&cli, std::fs::Permissions::from_mode(0o755)).unwrap();
    for background in [false, true] {
        let b = board(Setup { t3: Some(usual.port), cli: Some(cli.clone()), background, ..Default::default() }).await;
        if !background {
            b.send("POST", "/api/t3/find", json!({})).await;
        }
        let s = b.until("found", |b| b["t3"]["state"] == "found").await;
        assert_eq!(s["t3"]["origin"], format!("http://127.0.0.1:{}", real.port));
    }
    assert_eq!(usual.on.lock().unwrap().registered.len(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_401_does_not_leave_a_good_token_behind() {
    let f = t3_code().await;
    let b = connected(&f).await;
    f.set(|f| f.deny = true);
    let s = b.until("expired", |b| b["t3"]["state"] == "expired").await;
    assert_eq!((f.on.lock().unwrap().revoked.as_slice(), token_file(&b).exists()), (&[TOKEN.to_string()][..], false));
    assert!(!s["t3"]["message"].as_str().unwrap().contains("revoke it"));
    // It could not be given back: the person is told.
    f.set(|f| f.deny = false);
    let b = connected(&f).await;
    f.set(|f| (f.deny, f.refuse_revoke) = (true, true));
    let s = b.until("expired", |b| b["t3"]["state"] == "expired").await;
    assert!(s["t3"]["message"].as_str().unwrap().contains("revoke it there"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_broken_database_does_not_stop_the_revocation() {
    let f = t3_code().await;
    let b = connected(&f).await;
    rusqlite::Connection::open(b.dir.0.join(paths::DATABASE)).unwrap().execute_batch("PRAGMA busy_timeout=5000; DROP TABLE cards").unwrap();
    let r = b.send("POST", "/api/t3/disconnect", json!({})).await;
    assert_eq!((r.status, r.json()["error"].as_str()), (503, Some("storage")));
    assert_eq!((f.on.lock().unwrap().revoked.as_slice(), token_file(&b).exists()), (&[TOKEN.to_string()][..], false));
}

#[tokio::test(flavor = "multi_thread")]
async fn looking_again_hurries_the_next_try() {
    let f = t3_code().await;
    let b = connected_with(&f, Setup { every: Some(300), ..Default::default() }).await;
    f.set(|f| f.down = true);
    b.until("lost", |b| b["t3"]["state"] == "lost").await;
    // By now the wait between two tries is almost five seconds long.
    tokio::time::sleep(Duration::from_millis(4000)).await;
    f.set(|f| f.down = false);
    let t = std::time::Instant::now();
    assert_eq!(b.send("POST", "/api/t3/find", json!({})).await.status, 200);
    b.until("back", |b| b["t3"]["state"] == "connected").await;
    assert!(t.elapsed() < Duration::from_millis(2500), "{:?}", t.elapsed());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_slow_check_does_not_slow_the_board_down() {
    let f = t3_code().await;
    LATE.lock().unwrap().insert(f.port, Duration::from_millis(900));
    let b = connected(&f).await;
    let t = std::time::Instant::now();
    f.set(|f| f.threads = vec![thread("a", "running", json!({}))]);
    b.until("the news", |b| !find(b, "t3-a").is_null()).await;
    // Ten times the check would be nine seconds of silence.
    assert!(t.elapsed() < Duration::from_secs(4), "{:?}", t.elapsed());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_connection_does_not_wait_for_the_old_one() {
    let f = t3_code().await;
    f.far("m-far", "Far", Far { threads: vec![thread("b", "running", json!({}))], ..Default::default() });
    // What waits for its turn is not waited for either.
    let b = connected_with(&f, Setup { machines: Some(20_000), ..Default::default() }).await;
    b.until("the far one", |b| b["cards"].as_array().unwrap().len() == 1).await;
    f.set(|f| (f.slow, f.threads) = (Duration::from_secs(9), vec![thread("a", "running", json!({}))]));
    while f.on.lock().unwrap().waiting == 0 {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    b.send("POST", "/api/t3/disconnect", json!({})).await;
    f.set(|f| f.slow = Duration::ZERO);
    let t = std::time::Instant::now();
    connect(&b, &f).await;
    b.until("both", |b| b["cards"].as_array().unwrap().len() == 2).await;
    assert!(t.elapsed() < Duration::from_secs(4), "{:?}", t.elapsed());
}
