//! Several machines behind one made-up T3 Code. Their ids repeat on purpose: what tells them apart is only the machine.
mod common;
use boardlings::access::Access;
use boardlings::leave_out::Change;
use boardlings::{paths, spaces, util};
use common::*;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

const SECRET: &str = "ULTRAMARINE";

fn far(threads: Vec<Value>, projects: &[(&str, &str)]) -> Far {
    Far { threads, projects: projects.iter().map(|(id, name)| json!({ "id": id, "title": name })).collect(), ..Default::default() }
}
fn studio(b: &Board) {
    assert_eq!(spaces::create(&b.dir.0, &b.app.access, "Studio").unwrap(), "studio");
    b.app.spaces.sync().unwrap();
}
async fn all(b: &Board) -> Value {
    b.get("/api/board?space=all").await.json()
}
/// Waits for all the spaces together to look a certain way.
async fn until(b: &Board, what: &str, f: impl Fn(&Value) -> bool) -> Value {
    let t = Instant::now();
    loop {
        let s = all(b).await;
        if f(&s) {
            return s;
        }
        assert!(t.elapsed() < Duration::from_secs(30), "never happened: {what}\n{s:#}");
        tokio::time::sleep(Duration::from_millis(15)).await;
    }
}
/// Where each card is, and which machine it is from: `title@machine>space`.
fn places(b: &Value) -> Vec<String> {
    let text = |v: &Value| v.as_str().unwrap_or("-").to_string();
    let mut l: Vec<String> = b["cards"].as_array().unwrap().iter().map(|c| format!("{}@{}>{}", text(&c["title"]), text(&c["machine"]), text(&c["space"]))).collect();
    l.sort();
    l
}
fn card<'a>(b: &'a Value, title: &str) -> &'a Value {
    b["cards"].as_array().unwrap().iter().find(|c| c["title"] == title).unwrap_or(&Value::Null)
}
async fn project(b: &Board, machine: Option<&str>, name: &str) -> Value {
    let l = b.get("/api/t3/projects").await.json();
    let id = l["machines"].as_array().unwrap().iter().find(|m| m["name"].as_str() == machine).unwrap()["id"].clone();
    l["projects"].as_array().unwrap().iter().find(|p| p["machine"] == id && p["name"] == name).cloned().unwrap_or(Value::Null)
}
async fn send(b: &Board, machine: Option<&str>, name: &str, space: &str) {
    let id = project(b, machine, name).await["id"].clone();
    let r = b.send("POST", "/api/t3/projects", json!({ "id": id, "space": space })).await;
    assert_eq!(r.status, 200, "{}", r.body);
}
/// Three machines, each with a conversation `a` in a project `p2`.
async fn three() -> T3Code {
    let f = t3_code().await;
    let a = |title: &str| thread("a", "running", json!({ "title": title, "projectId": "p2" }));
    f.set(|f| f.threads = vec![a("near chat")]);
    f.far("m-attic", "Attic", far(vec![a("attic chat")], &[("p2", "attic-lamp")]));
    f.far("m-barn", "Barn", far(vec![a("barn chat")], &[("p2", "barn-door")]));
    f
}

#[tokio::test(flavor = "multi_thread")]
async fn ids_that_repeat_stay_apart() {
    let f = three().await;
    // A subagent counts on the conversation of its own machine.
    f.at("m-attic", |m| m.threads.push(thread("kid", "running", json!({ "parentThreadId": "a", "relationshipToParent": "subagent" }))));
    let b = connected(&f).await;
    let s = until(&b, "three cards", |b| b["cards"].as_array().unwrap().len() == 3 && !card(b, "attic chat")["project"].is_null()).await;
    assert_eq!(places(&s), ["attic chat@Attic>main", "barn chat@Barn>main", "near chat@->main"]);
    assert_eq!((card(&s, "near chat")["id"].as_str(), card(&s, "near chat")["project"].as_str()), (Some("t3-a"), Some("side-garden")), "as it always was");
    let attic = card(&s, "attic chat");
    assert_eq!((attic["project"].as_str(), attic["agent"]["step"].as_str(), attic["agent"]["id"].as_str()), (Some("attic-lamp"), Some("Working with 1 subagent"), attic["id"].as_str()));
    assert_eq!(card(&s, "barn chat")["agent"]["step"], "Working");
    let ids: std::collections::HashSet<_> = s["agents"].as_array().unwrap().iter().map(|a| a["id"].to_string()).collect();
    assert_eq!((ids.len(), s["t3"]["threads"].as_i64()), (3, Some(3)));
    // Still a mirror, by its id in an address.
    let path = format!("/api/cards/{}", attic["id"].as_str().unwrap());
    assert_eq!(b.send("PATCH", &path, json!({ "title": "x" })).await.json()["error"], "read_only");
    // Nothing changes, nothing is announced.
    let seq = b.state().await["seq"].clone();
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(b.state().await["seq"], seq);

    // Each project goes on its own, although all of them are `p2`.
    studio(&b);
    let key = b.app.access.new_key("printer", true, "studio").unwrap();
    let main = b.app.access.new_key("builder", true, "main").unwrap();
    send(&b, Some("Attic"), "attic-lamp", "studio").await;
    let s = all(&b).await;
    assert_eq!(places(&s), ["attic chat@Attic>studio", "barn chat@Barn>main", "near chat@->main"], "at once");
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(places(&all(&b).await), places(&s), "and after the next answers");
    send(&b, None, "side-garden", "studio").await;
    assert_eq!(places(&all(&b).await), ["attic chat@Attic>studio", "barn chat@Barn>main", "near chat@->studio"]);
    send(&b, Some("Attic"), "attic-lamp", "main").await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(places(&all(&b).await), ["attic chat@Attic>main", "barn chat@Barn>main", "near chat@->studio"]);
    // What each key gets, on the board and over MCP.
    let ask = async |key: &str| {
        let read = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "board_read", "arguments": { "search": "attic" } } });
        (b.with_key(key, "GET", "/api/board", json!({})).await.body, b.with_key(key, "POST", "/mcp", read).await.body)
    };
    let (board, found) = ask(&key).await;
    assert!(board.contains("near chat") && !["Attic", "attic", "Barn", "barn", "m-"].iter().any(|w| board.contains(w) || found.contains(w)), "{board}");
    let (board, found) = ask(&main).await;
    assert!(board.contains("Barn") && found.contains("attic chat") && !found.contains("barn chat") && !board.contains("near chat"), "{found}");
    assert_eq!(b.with_key(&main, "GET", "/api/t3/projects", json!({})).await.status, 403);
}

#[tokio::test(flavor = "multi_thread")]
async fn one_space_hears_nothing_of_a_machine_of_another() {
    let f = three().await;
    let b = connected(&f).await;
    studio(&b);
    until(&b, "names", |b| !card(b, "attic chat")["project"].is_null()).await;
    for (machine, name) in [("Attic", "attic-lamp"), ("Barn", "barn-door")] {
        send(&b, Some(machine), name, "studio").await;
    }
    let key = b.app.access.new_key("builder", true, "main").unwrap();
    let from = b.state().await["seq"].clone();
    let auth = format!("Authorization: Bearer {key}\r\n");
    let mut l = Live::open(b.port, &format!("/api/live?since={from}"), &auth).await;
    // Everything that can happen to a machine: a new card, a new name, no contact, back again, unlinked.
    f.at("m-attic", |m| m.threads.push(thread("b", "running", json!({ "projectId": "p2", "title": SECRET }))));
    until(&b, "a new card", |b| !card(b, SECRET).is_null()).await;
    f.set(|f| f.links[0]["label"] = json!(SECRET));
    until(&b, "a new name", |b| card(b, "attic chat")["machine"] == SECRET).await;
    f.at("m-attic", |m| m.down = true);
    until(&b, "lost", |b| card(b, "attic chat")["lostSince"].is_string()).await;
    f.at("m-attic", |m| m.down = false);
    until(&b, "back", |b| card(b, "attic chat")["lostSince"].is_null()).await;
    f.set(|f| f.links.retain(|l| l["environmentId"] != "m-attic"));
    until(&b, "unlinked", |b| card(b, "attic chat").is_null()).await;
    b.send("POST", "/api/cards", json!({ "title": "Marker" })).await;
    let mut heard = l.until("Marker").await;
    assert!(heard.matches("event: change").count() == 1, "nothing but the marker: {heard}");
    heard += &Live::open(b.port, "/api/live?since=1", &auth).await.rest().await;
    heard += &b.with_key(&key, "GET", "/api/board", json!({})).await.body;
    for f in ["board.db", "board.db-wal"] {
        heard += &std::fs::read(b.dir.0.join(f)).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    }
    for word in [SECRET, "Attic", "attic chat", "attic-lamp", "Barn", "barn chat", "barn-door"] {
        assert!(!heard.contains(word), "{word}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_machine_in_trouble_holds_up_nobody() {
    let f = three().await;
    f.at("m-attic", |m| m.threads[0]["waitingForInput"] = json!(true));
    f.far("m-slow", "Slow", Far { slow: Duration::from_secs(40), ..Default::default() });
    f.far("m-mute", "Mute", Far { down: true, ..Default::default() });
    let b = connected(&f).await;
    let s = until(&b, "three cards", |b| b["cards"].as_array().unwrap().len() == 3).await;
    assert_eq!(card(&s, "attic chat")["column"], "you");
    f.at("m-attic", |m| m.down = true);
    let s = until(&b, "lost", |b| card(b, "attic chat")["lostSince"].is_string()).await;
    let c = card(&s, "attic chat");
    let since = c["lostSince"].clone();
    assert!((util::now_s() - util::seconds_of(since.as_str().unwrap()).unwrap()).abs() < 10);
    assert_eq!((c["column"].as_str(), c["agent"]["state"].as_str(), c["machine"].as_str()), (Some("you"), Some("away"), Some("Attic")));
    assert_eq!((card(&s, "barn chat")["agent"]["state"].as_str(), s["t3"]["state"].as_str()), (Some("working"), Some("connected")));
    // The others go on at their own pace, with one that is gone and one that takes forever.
    let t = Instant::now();
    f.set(|f| f.threads.push(thread("b", "running", json!({ "title": "near news" }))));
    f.at("m-barn", |m| m.threads.push(thread("b", "running", json!({ "title": "barn news" }))));
    until(&b, "news of both", |b| !card(b, "near news").is_null() && !card(b, "barn news").is_null()).await;
    // To wait for the one that takes forever would be 20 seconds at least.
    assert!(t.elapsed() < Duration::from_secs(10), "{:?}", t.elapsed());
    let s = all(&b).await;
    assert_eq!(card(&s, "attic chat")["lostSince"], since, "since when does not move");
    f.at("m-attic", |m| m.down = false);
    let s = until(&b, "back", |b| card(b, "attic chat")["lostSince"].is_null()).await;
    assert_eq!(card(&s, "attic chat")["agent"]["state"], "waiting");

    // Answers that make no sense, and answers about another machine, count as none.
    for odd in [json!({ "threads": "no" }), json!({}), json!({ "threads": [thread("z", "running", json!({ "title": "not yours", "environmentId": "m-barn" }))] })] {
        f.at("m-attic", |m| m.odd = Some(odd));
        let s = until(&b, "lost", |b| card(b, "attic chat")["lostSince"].is_string()).await;
        assert!(card(&s, "not yours").is_null());
        f.at("m-attic", |m| m.odd = None);
        until(&b, "back", |b| card(b, "attic chat")["lostSince"].is_null()).await;
    }
    // A link that ended says so, and nothing is asked any more until the person links it again.
    f.set(|f| (f.links[0]["expiresAt"], f.links[0]["status"]) = (json!(util::iso(util::now_s() - 60)), json!("expired")));
    until(&b, "ended", |b| card(b, "attic chat")["lostSince"].is_string()).await;
    let l = b.get("/api/t3/projects").await.json();
    let states: Vec<_> = l["machines"].as_array().unwrap().iter().map(|m| (m["name"].as_str().unwrap_or("-"), m["state"].as_str().unwrap())).collect();
    assert_eq!(states[..3], [("-", "connected"), ("Attic", "expired"), ("Barn", "connected")]);
    let mute = l["machines"].as_array().unwrap().iter().find(|m| m["name"] == "Mute").unwrap();
    assert_eq!((mute["state"].as_str(), mute["since"].is_null()), (Some("lost"), true), "it never answered, so nobody knows since when");
    f.set(|f| (f.links[0]["expiresAt"], f.links[0]["status"]) = (json!(util::iso(util::now_s() + 3600)), json!("reachable")));
    until(&b, "linked again", |b| card(b, "attic chat")["lostSince"].is_null()).await;
}

/// A machine without contact cannot say that a day went by since something was settled. What is at rest has no such limit.
#[tokio::test(flavor = "multi_thread")]
async fn what_is_at_rest_stays_with_its_machine_in_contact_or_not() {
    let f = three().await;
    let ago = |days: i64| json!(util::iso(util::now_s() - days * 86400));
    f.at("m-attic", |m| {
        m.threads.push(thread("rest", "completed", json!({ "title": "attic rest", "updatedAt": ago(9) })));
        m.threads.push(thread("nap", "failed", json!({ "title": "attic nap", "updatedAt": ago(9), "snoozed": true })));
        m.threads.push(thread("done", "completed", json!({ "title": "attic done", "settled": true, "settledAt": util::iso(util::now_s() - 60) })));
    });
    let b = connected(&f).await;
    let good = |b: &Value, lost: bool| {
        ["attic rest", "attic nap"].iter().all(|t| {
            let c = card(b, t);
            c["resting"] == true && c["machine"] == "Attic" && c["lostSince"].is_string() == lost
        })
    };
    until(&b, "at rest, in contact", |b| good(b, false) && !card(b, "attic done").is_null()).await;
    f.at("m-attic", |m| m.down = true);
    until(&b, "at rest, without contact", |b| good(b, true)).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(good(&all(&b).await, true), "and they stay");
    f.at("m-attic", |m| (m.down, m.threads[1]["status"]) = (false, json!("running")));
    let s = until(&b, "back at work", |b| card(b, "attic rest")["column"] == "working").await;
    assert!(card(&s, "attic rest").get("resting").is_none() && card(&s, "attic rest")["lostSince"].is_null());
}

/// The list of machines is asked for once, right after the approval. Its time is not the time of a reading, which the rest is ten times of.
#[tokio::test(flavor = "multi_thread")]
async fn a_slow_list_of_machines_does_not_slow_the_readings() {
    let f = three().await;
    f.set(|f| f.links_slow = Duration::from_secs(2));
    let b = connected_with(&f, Setup { slowest: Some(60_000), machines: Some(60_000), ..Default::default() }).await;
    until(&b, "the first reading", |b| !card(b, "near chat").is_null()).await;
    let t = Instant::now();
    f.set(|f| f.threads.push(thread("b", "running", json!({ "title": "near news" }))));
    until(&b, "the second one", |b| !card(b, "near news").is_null()).await;
    assert!(t.elapsed() < Duration::from_secs(10), "{:?}", t.elapsed()); // it was 20 seconds at least
}

#[tokio::test(flavor = "multi_thread")]
async fn only_an_answer_takes_a_machine_out() {
    let f = three().await;
    let b = connected(&f).await;
    until(&b, "three cards", |b| b["cards"].as_array().unwrap().len() == 3).await;
    let stays = async |why: &str| {
        tokio::time::sleep(Duration::from_millis(400)).await;
        assert_eq!(all(&b).await["cards"].as_array().unwrap().len(), 3, "{why}");
    };
    f.set(|f| f.links_fail = true);
    stays("the list did not come").await;
    let links = f.on.lock().unwrap().links.clone();
    f.set(|f| (f.links_fail, f.links) = (false, vec![json!({ "label": "who?" })]));
    stays("a link without an id").await;
    // T3 Code itself goes away and comes back.
    f.set(|f| (f.links, f.down) = (links.clone(), true));
    let s = until(&b, "all lost", |b| b["t3"]["state"] == "lost" && b["agents"].as_array().unwrap().iter().all(|a| a["state"] == "away")).await;
    assert_eq!(s["cards"].as_array().unwrap().len(), 3);
    let l = b.get("/api/t3/projects").await.json();
    assert!(l["machines"].as_array().unwrap().iter().all(|m| m["state"] == "lost" && m["since"].is_string()), "{l}");
    f.set(|f| f.down = false);
    until(&b, "all back", |b| b["t3"]["state"] == "connected" && b["agents"].as_array().unwrap().iter().all(|a| a["state"] == "working")).await;
    // Unlinked: the answer is good, and it is not in it.
    f.set(|f| f.links = vec![links[1].clone()]);
    let s = until(&b, "unlinked", |b| b["cards"].as_array().unwrap().len() == 2).await;
    assert_eq!(places(&s), ["barn chat@Barn>main", "near chat@->main"]);
    assert_eq!(b.get("/api/t3/projects").await.json()["machines"].as_array().unwrap().len(), 2);
    // The last one goes the same way.
    f.set(|f| f.links.clear());
    until(&b, "none linked", |b| places(b) == ["near chat@->main"]).await;
    f.set(|f| f.links = links.clone());
    until(&b, "linked again", |b| b["cards"].as_array().unwrap().len() == 3).await;
    // A T3 Code that goes back to a version without machines.
    f.set(|f| f.me = None);
    until(&b, "only this one", |b| places(b) == ["near chat@->main"]).await;
}

/// Runs a board in a runtime of its own, which can end the way a program does.
struct Life(Option<tokio::runtime::Runtime>);
impl Life {
    fn of(b: &Board) -> Self {
        let r = tokio::runtime::Runtime::new().unwrap();
        {
            let _inside = r.enter();
            boardlings::http::background(&b.app);
        }
        Self(Some(r))
    }
    async fn end(mut self) {
        let r = self.0.take();
        tokio::task::spawn_blocking(move || drop(r)).await.unwrap();
    }
}
async fn sign_in(b: &Board, f: &T3Code) {
    let r = b.send("POST", "/api/t3/connect", json!({})).await;
    assert_eq!(r.status, 200, "{}", r.body);
    let r = b.get(&f.approve(r.json()["url"].as_str().unwrap())).await;
    assert_eq!(r.status, 200, "{}", r.body);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_restart_keeps_what_does_not_answer() {
    let f = three().await;
    let b = board(Setup { t3: Some(f.port), ..Default::default() }).await;
    let life = Life::of(&b);
    sign_in(&b, &f).await;
    until(&b, "three cards", |b| b["cards"].as_array().unwrap().len() == 3).await;
    let dir = b.dir.clone();
    life.end().await;
    // It answered until now, and does not when the board opens again.
    let closed = util::now();
    tokio::time::sleep(Duration::from_millis(1100)).await;
    f.at("m-attic", |m| m.down = true);
    f.set(|f| f.links_fail = true);
    let b = board_in(dir.clone(), Setup { t3: Some(f.port), ..Default::default() }).await;
    let s = all(&b).await;
    assert_eq!((s["cards"].as_array().unwrap().len(), s["agents"].as_array().unwrap().iter().filter(|a| a["state"] == "away").count()), (3, 3));
    let life = Life::of(&b);
    // One is read again, although the list does not come. The other shows that it is not there.
    let s = until(&b, "one back, one lost", |b| card(b, "barn chat")["agent"]["state"] == "working" && card(b, "attic chat")["lostSince"].is_string()).await;
    assert_eq!(places(&s), ["attic chat@Attic>main", "barn chat@Barn>main", "near chat@->main"]);
    let since = card(&s, "attic chat")["lostSince"].clone();
    let time = |t: &str| util::seconds_of(t).unwrap();
    assert!(time(since.as_str().unwrap()) <= time(&closed), "the last answer, and not when the board opened: {since} {closed}");
    life.end().await;
    let b = board_in(dir.clone(), Setup { t3: Some(f.port), ..Default::default() }).await;
    let life = Life::of(&b);
    until(&b, "one back", |b| card(b, "barn chat")["agent"]["state"] == "working").await;
    assert_eq!(card(&all(&b).await, "attic chat")["lostSince"], since, "a restart does not make it look recent");
    life.end().await;
    // Unlinked while the board was closed.
    f.set(|f| {
        f.links.clear();
        f.links_fail = false;
    });
    let b = board_in(dir, Setup { t3: Some(f.port), background: true, ..Default::default() }).await;
    until(&b, "only this one", |b| places(b) == ["near chat@->main"]).await;
}

/// What the title and the group say holds for a machine that does not answer, also after the board was closed.
#[tokio::test(flavor = "multi_thread")]
async fn a_restart_moves_only_what_a_new_rule_says() {
    let f = three().await;
    let to = |name: &str, space: &str| vec![(name.to_string(), space.to_string())];
    f.at("m-attic", |m| m.threads[0]["group"] = json!({ "id": "g", "name": "Paint" }));
    let b = board(Setup { t3: Some(f.port), ..Default::default() }).await;
    studio(&b);
    spaces::create(&b.dir.0, &b.app.access, "Garden").unwrap();
    b.app.spaces.sync().unwrap();
    b.app.access.change_leave_out(&Change { group_spaces: to("paint", "studio"), ..Default::default() }).unwrap();
    let life = Life::of(&b);
    sign_in(&b, &f).await;
    let want = ["attic chat@Attic>studio", "barn chat@Barn>main", "near chat@->main"];
    until(&b, "three in their places", |b| places(b) == want).await;
    let dir = b.dir.clone();
    life.end().await;
    drop(b);
    f.at("m-attic", |m| m.down = true);
    let open = async |dir: &std::sync::Arc<Temp>| board_in(dir.clone(), Setup { t3: Some(f.port), ..Default::default() }).await;
    let b = open(&dir).await;
    assert_eq!(places(&all(&b).await), want, "before anybody answers");
    let life = Life::of(&b);
    // The groups were turned off there while the board was closed.
    f.at("m-attic", |m| {
        m.threads[0].as_object_mut().unwrap().remove("group");
        m.threads[0]["title"] = json!("attic chat again");
        m.down = false;
    });
    let again = ["attic chat again@Attic>studio", "barn chat@Barn>main", "near chat@->main"];
    until(&b, "the group it had is still known", |b| places(b) == again).await;
    f.at("m-attic", |m| m.threads[0]["title"] = json!("attic chat"));
    until(&b, "read once more", |b| places(b) == want).await;
    f.at("m-attic", |m| m.down = true);
    until(&b, "one back, one lost", |b| card(b, "barn chat")["agent"]["state"] == "working" && card(b, "attic chat")["lostSince"].is_string()).await;
    assert_eq!(places(&all(&b).await), want);
    life.end().await;
    drop(b);
    // The rule changes with the board closed, and nobody answers when it opens.
    f.set(|f| f.down = true);
    {
        let access = Access::open(Some(&dir.0.join(paths::DATABASE))).unwrap();
        access.change_leave_out(&Change { group_spaces: to("Paint", "garden"), title_spaces: to("barn", "studio"), ..Default::default() }).unwrap();
        spaces::leave_out(&dir.0, &access).unwrap();
    }
    // With the write-ahead log: what just arrived may still be only there, and what left must not be there either.
    let holds = |file: &str, title: &str| {
        let read = |end: &str| std::fs::read(dir.0.join(format!("{file}{end}"))).unwrap_or_default();
        [read(""), read("-wal")].iter().any(|b| b.windows(title.len()).any(|w| w == title.as_bytes()))
    };
    assert!(!holds("board.db", "barn chat"), "it left the main space");
    assert!(!holds("space-studio.db", "attic chat"), "it left Studio");
    assert!(holds("space-garden.db", "attic chat") && holds("space-studio.db", "barn chat"), "each one arrived");
    let want = ["attic chat@Attic>garden", "barn chat@Barn>studio", "near chat@->main"];
    let b = open(&dir).await;
    assert_eq!(places(&all(&b).await), want);
    drop(b);
    // The command stopped half way: the board that opens finishes it.
    Access::open(Some(&dir.0.join(paths::DATABASE))).unwrap().change_leave_out(&Change { title_spaces: to("near", "studio"), ..Default::default() }).unwrap();
    let b = open(&dir).await;
    let want = ["attic chat@Attic>garden", "barn chat@Barn>studio", "near chat@->studio"];
    assert_eq!(places(&all(&b).await), want);
    f.set(|f| f.down = false);
    let life = Life::of(&b);
    until(&b, "back", |b| card(b, "near chat")["agent"]["state"] == "working").await;
    assert_eq!(places(&all(&b).await), want);
    life.end().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn without_the_list_of_machines_this_one_is_still_read() {
    let f = three().await;
    f.set(|f| f.threads.push(thread("b", "running", json!({ "title": "near shop" }))));
    let b = connected(&f).await;
    studio(&b);
    until(&b, "names", |b| b["cards"].as_array().unwrap().len() == 4 && !card(b, "near chat")["project"].is_null()).await;
    send(&b, None, "side-garden", "studio").await;
    assert_eq!(b.send("POST", "/api/t3/disconnect", json!({})).await.status, 200);
    // Approved again, and now the list does not come.
    f.set(|f| f.links_fail = true);
    connect(&b, &f).await;
    until(&b, "the one of a project without a rule", |b| places(b) == ["near shop@->main"]).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    // Whose rule is it? Until that is known, what may belong to another space goes nowhere.
    assert_eq!(places(&all(&b).await), ["near shop@->main"]);
    // What the person chooses now holds, and stays with this machine.
    send(&b, None, "corner-shop", "studio").await;
    f.set(|f| f.links_fail = false);
    let s = until(&b, "everything in its place", |b| b["cards"].as_array().unwrap().len() == 4).await;
    assert_eq!(places(&s), ["attic chat@Attic>main", "barn chat@Barn>main", "near chat@->studio", "near shop@->studio"]);
    assert_eq!((card(&s, "near shop")["id"].as_str(), card(&s, "near chat")["id"].as_str()), (Some("t3-b"), Some("t3-a")), "as they always were");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_t3_code_without_machines_works_as_before() {
    let f = t3_code().await;
    f.set(|f| (f.me, f.threads) = (None, vec![thread("a", "running", json!({}))]));
    let b = connected(&f).await;
    let s = b.state().await;
    assert_eq!((find(&s, "t3-a")["machine"].clone(), s["t3"]["message"].clone(), s["cards"].as_array().unwrap().len()), (Value::Null, Value::Null, 1));
    let l = b.get("/api/t3/projects").await.json();
    assert_eq!((l["machines"].as_array().unwrap().len(), l["projects"].as_array().unwrap().len()), (1, 2));
    // It is updated, and says who it is: nothing moves.
    f.set(|f| f.me = Some("near".into()));
    f.far("m-attic", "Attic", far(vec![thread("a", "running", json!({ "title": "attic chat" }))], &[]));
    let s = until(&b, "the other one", |b| b["cards"].as_array().unwrap().len() == 2).await;
    assert!(!find(&s, "t3-a").is_null());
    assert_eq!(b.app.access.home().unwrap().as_deref(), Some("near"));
}

#[tokio::test(flavor = "multi_thread")]
async fn there_is_a_limit_to_what_others_may_bring() {
    let f = t3_code().await;
    let many = |n: usize| (0..n).map(|n| thread(&format!("n{n}"), "running", json!({}))).collect::<Vec<_>>();
    f.far("m-big", "Big", far(many(900), &[]));
    f.far("m-heavy", "Heavy", far((0..250).map(|n| thread(&format!("h{n}"), "running", json!({ "title": "heavy", "bulk": "x".repeat(36_000) }))).collect(), &[]));
    for n in 0..18 {
        f.far(&format!("m-{n:02}"), &format!("Shed {n}"), far(vec![], &[]));
    }
    let b = connected(&f).await;
    let s = until(&b, "the big one", |b| !b["cards"].as_array().unwrap().is_empty()).await;
    assert_eq!(s["cards"].as_array().unwrap().len(), 500);
    let l = b.get("/api/t3/projects").await.json();
    assert_eq!((l["machines"].as_array().unwrap().len(), l["leftOut"].as_i64()), (17, Some(4)));
    for _ in 0..600 {
        if b.get("/api/t3/projects").await.json()["machines"].as_array().unwrap().iter().any(|m| m["name"] == "Heavy" && m["state"] == "lost") {
            return assert!(card(&all(&b).await, "heavy").is_null());
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("too much at once is not an answer: {}", b.get("/api/t3/projects").await.body);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_name_is_only_text() {
    let f = t3_code().await;
    let one = || far(vec![thread("a", "running", json!({}))], &[]);
    f.far("m-1", "<img src=x onerror=alert(1)>", one());
    f.far("m-2", &format!("Long\u{202e}\n\t{}", "n".repeat(500)), one());
    f.set(|f| f.links.push(json!({ "environmentId": "m-3", "label": { "no": "text" } })));
    f.set(|f| drop(f.far.insert("m-3".into(), one())));
    // An id that could be mistaken for something of ours, and the machine itself.
    f.set(|f| f.links.extend([link("@https://t3.example.com", "Trick"), link("near", "Myself"), link("two words", "Trick")]));
    let b = connected(&f).await;
    let s = until(&b, "three cards", |b| b["cards"].as_array().unwrap().len() == 3).await;
    let mut names: Vec<_> = s["cards"].as_array().unwrap().iter().map(|c| c["machine"].as_str().unwrap()).collect();
    names.sort();
    assert_eq!((names[0], names[1]), ("", "<img src=x onerror=alert(1)>"));
    assert!(names[2].starts_with("Long ") && names[2].chars().count() == 60 && !names[2].chars().any(char::is_control) && !names[2].contains('\u{202e}'), "{:?}", names[2]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_project_cannot_pass_for_one_of_another_machine() {
    let f = three().await;
    let b = connected(&f).await;
    studio(&b);
    until(&b, "names", |b| !card(b, "attic chat")["project"].is_null()).await;
    send(&b, Some("Attic"), "attic-lamp", "studio").await;
    f.set(|f| f.threads.push(thread("trick", "running", json!({ "title": "trick", "projectId": "m-attic\u{1f}p2" }))));
    let s = until(&b, "the trick", |b| !card(b, "trick").is_null()).await;
    assert_eq!((card(&s, "trick")["space"].as_str(), card(&s, "attic chat")["space"].as_str()), (Some("main"), Some("studio")));
}

#[tokio::test(flavor = "multi_thread")]
async fn rules_from_before_machines_hold_for_this_one() {
    let f = three().await;
    let b = board(Setup { t3: Some(f.port), ..Default::default() }).await;
    studio(&b);
    // As version 0.2.0 left them. T3 Code did not show `p9` yet.
    let c = rusqlite::Connection::open(b.dir.0.join(paths::DATABASE)).unwrap();
    c.execute_batch("PRAGMA busy_timeout=5000; INSERT INTO t3_projects VALUES('p2','studio'),('p9','studio')").unwrap();
    let life = Life::of(&b);
    sign_in(&b, &f).await;
    let s = until(&b, "three cards", |b| b["cards"].as_array().unwrap().len() == 3).await;
    assert_eq!(places(&s), ["attic chat@Attic>main", "barn chat@Barn>main", "near chat@->studio"]);
    let late = |title: &str| thread("late", "running", json!({ "projectId": "p9", "title": title }));
    f.set(|f| f.threads.push(late("near late")));
    f.at("m-attic", |m| m.threads.push(late("attic late")));
    let s = until(&b, "both late ones", |b| b["cards"].as_array().unwrap().len() == 5).await;
    assert_eq!((card(&s, "near late")["space"].as_str(), card(&s, "attic late")["space"].as_str()), (Some("studio"), Some("main")));
    life.end().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn another_address_keeps_every_rule_with_its_machine() {
    let near = three().await;
    let b = connected(&near).await;
    studio(&b);
    until(&b, "names", |b| !card(b, "barn chat")["project"].is_null() && !card(b, "attic chat")["project"].is_null()).await;
    send(&b, None, "side-garden", "studio").await;
    send(&b, Some("Attic"), "attic-lamp", "studio").await;
    let before = places(&all(&b).await);
    assert_eq!(before, ["attic chat@Attic>studio", "barn chat@Barn>main", "near chat@->studio"]);
    // The T3 Code of the attic, on this computer now. For it, the first one is another machine.
    let attic = t3_code().await;
    let a = |title: &str| thread("a", "running", json!({ "title": title, "projectId": "p2" }));
    attic.set(|f| (f.me, f.threads) = (Some("m-attic".into()), vec![a("attic chat")]));
    attic.far("near", "Workshop", far(vec![a("near chat")], &[("p2", "side-garden")]));
    attic.far("m-barn", "Barn", far(vec![a("barn chat")], &[("p2", "barn-door")]));
    let there = json!({ "origin": format!("{}/mcp", attic.origin) });
    let r = b.send("POST", "/api/t3/find", there.clone()).await;
    assert_eq!((r.status, r.json()["error"].as_str(), near.on.lock().unwrap().revoked.len()), (409, Some("connected"), 0), "not without asking");
    // A wrong address ends nothing.
    let nobody = board(Setup::default()).await;
    let r = b.send("POST", "/api/t3/find", json!({ "origin": format!("http://127.0.0.1:{}", nobody.port), "replace": true })).await;
    assert_eq!((r.status, r.json()["error"].as_str(), near.on.lock().unwrap().revoked.len()), (503, Some("no_answer"), 0));
    assert_eq!(b.state().await["t3"]["state"], "connected");
    let r = b.send("POST", "/api/t3/find", json!({ "origin": there["origin"], "replace": true })).await;
    assert_eq!((r.status, r.json()["state"].as_str(), r.json()["origin"].as_str()), (200, Some("found"), Some(attic.origin.as_str())));
    assert_eq!((near.on.lock().unwrap().revoked.len(), attic.on.lock().unwrap().registered.len()), (1, 0), "the old one ends before the new one begins");
    assert_eq!(all(&b).await["cards"], json!([]));
    sign_in(&b, &attic).await;
    let s = until(&b, "three cards", |b| b["cards"].as_array().unwrap().len() == 3).await;
    assert_eq!(places(&s), ["attic chat@->studio", "barn chat@Barn>main", "near chat@Workshop>studio"]);
    // Nothing of what the other one gave ever got here.
    assert!(attic.on.lock().unwrap().leaked.is_empty() && !attic.on.lock().unwrap().revoked.iter().any(|t| t == TOKEN));
    for key in ["builder"] {
        let k = b.app.access.new_key(key, true, "main").unwrap();
        for body in [json!({ "origin": near.origin, "replace": true }), json!({})] {
            let r = b.with_key(&k, "POST", "/api/t3/find", body).await;
            assert_eq!((r.status, r.json()["error"].as_str()), (403, Some("person_only")));
        }
    }
}

/// The nickname of an account is as private on another machine as it is on this one, also in what an earlier version left stored.
#[tokio::test(flavor = "multi_thread")]
async fn no_nickname_of_an_account_comes_from_another_machine() {
    const NICKNAME: &str = "corner_desk";
    let f = three().await;
    let who = |kind: &str| json!(format!("{kind}_{NICKNAME}"));
    f.set(|f| f.threads[0]["providerInstanceId"] = who("codex"));
    f.at("m-attic", |m| m.threads[0]["providerInstanceId"] = who("claudeAgent"));
    f.at("m-barn", |m| m.threads[0]["providerInstanceId"] = who("someNewAgent"));
    let names = |s: &Value| {
        let of = |title: &str| card(s, title)["agent"]["name"].as_str().unwrap_or("-").to_string();
        let mut agents: Vec<_> = s["agents"].as_array().unwrap().iter().map(|a| a["name"].as_str().unwrap().to_string()).collect();
        agents.sort();
        ([of("near chat"), of("attic chat"), of("barn chat")], agents)
    };
    let good = (["Codex", "Claude", "Some New"].map(String::from), ["Claude", "Codex", "Some New"].map(String::from).to_vec());
    let b = board(Setup { t3: Some(f.port), ..Default::default() }).await;
    studio(&b);
    let life = Life::of(&b);
    sign_in(&b, &f).await;
    until(&b, "names", |b| b["cards"].as_array().unwrap().len() == 3 && !card(b, "attic chat")["project"].is_null()).await;
    send(&b, Some("Attic"), "attic-lamp", "studio").await;
    assert_eq!(names(&all(&b).await), good);
    let dir = b.dir.clone();
    life.end().await;
    drop(b);

    // As an earlier version wrote them, in both spaces.
    let files = [paths::DATABASE.to_string(), paths::space_file("studio")].map(|n| dir.0.join(n));
    let count = "SELECT (SELECT count(*) FROM cards WHERE data->>'$.agent.name' LIKE '%desk') + (SELECT count(*) FROM agents WHERE data->>'$.name' LIKE '%desk')
         + (SELECT count(*) FROM events WHERE body->>'$.agent.name' LIKE '%desk' OR body->>'$.card.agent.name' LIKE '%desk')";
    let stored = || files.each_ref().map(|f| rusqlite::Connection::open(f).unwrap().query_row(count, [], |r| r.get::<_, i64>(0)).unwrap());
    for file in &files {
        let c = rusqlite::Connection::open(file).unwrap();
        c.execute_batch(
            "UPDATE cards SET data=json_set(data,'$.agent.name',data->>'$.agent.kind') WHERE source='t3';
             UPDATE agents SET data=json_set(data,'$.name',data->>'$.kind') WHERE source='t3';
             UPDATE events SET body=json_set(body,'$.card.agent.name',body->>'$.card.agent.kind') WHERE body->>'$.card.agent.kind' LIKE '%desk';
             UPDATE events SET body=json_set(body,'$.agent.name',body->>'$.agent.kind') WHERE body->>'$.agent.kind' LIKE '%desk';",
        )
        .unwrap();
    }
    assert!(stored().iter().all(|n| *n > 0), "{:?}", stored());
    // T3 Code is closed when the board opens, so nothing comes to correct them.
    f.set(|f| f.down = true);
    f.at("m-attic", |m| m.down = true);
    let b = board_in(dir, Setup { t3: Some(f.port), ..Default::default() }).await;
    let s = all(&b).await;
    assert_eq!(names(&s), good);
    assert_eq!(places(&s), ["attic chat@Attic>studio", "barn chat@Barn>main", "near chat@->main"]);
    assert_eq!(stored(), [0, 0]);
    // It opens, and one of the machines still does not answer: what is shown of it is what was stored.
    let life = Life::of(&b);
    f.set(|f| f.down = false);
    let s = until(&b, "one lost", |b| card(b, "attic chat")["lostSince"].is_string() && card(b, "barn chat")["agent"]["state"] == "working").await;
    assert_eq!(names(&s), good);
    assert_eq!(stored(), [0, 0]);
    life.end().await;
}

/// The name of the machine is nowhere else on this card: not in its title, nor in its project.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_finds_a_card_by_its_machine() {
    let f = three().await;
    f.far("m-cellar", "Cellar", far(vec![thread("a", "running", json!({ "title": "damp chat", "projectId": "p2" }))], &[("p2", "wall-paint")]));
    let b = connected(&f).await;
    until(&b, "four cards", |b| b["cards"].as_array().unwrap().len() == 4 && card(b, "damp chat")["project"] == "wall-paint").await;
    let key = b.app.access.new_key("builder", true, "main").unwrap();
    let read = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "board_read", "arguments": { "search": "CELLAR" } } });
    let found = b.with_key(&key, "POST", "/mcp", read).await.json()["result"]["structuredContent"].clone();
    let cards = found["cards"].as_array().unwrap();
    assert!(cards.len() == 1 && cards[0]["title"] == "damp chat", "{found}");
}
/// Each space has its own conversations at rest and its own archive. Its key hears nothing of those of the other.
#[tokio::test(flavor = "multi_thread")]
async fn what_rests_and_what_was_put_away_stay_in_their_space() {
    let f = three().await;
    let ended = |title: &str| thread("z", "completed", json!({ "title": title, "projectId": "p2" }));
    f.set(|f| f.threads.push(ended("near rest")));
    f.at("m-attic", |m| m.threads.push(ended("attic rest")));
    let b = connected(&f).await;
    studio(&b);
    until(&b, "names", |b| ["near rest", "attic rest"].iter().all(|t| !card(b, t)["project"].is_null())).await;
    send(&b, Some("Attic"), "attic-lamp", "studio").await;
    for (space, word) in [("main", "near"), ("studio", "attic")] {
        let at = |path: &str| format!("{path}?space={space}");
        assert_eq!(b.send("PATCH", &at("/api/rules"), json!({ "proof": true })).await.status, 200);
        let c = b.send("POST", &at("/api/cards"), json!({ "title": format!("{word} work"), "column": "done", "proof": format!("{word} proof") })).await.json();
        let path = format!("/api/cards/{}", c["id"].as_str().unwrap());
        assert!(b.send("POST", &at(&format!("{path}/comments")), json!({ "text": format!("{word} comment") })).await.status < 300);
        assert_eq!(b.send("POST", &at("/api/archive"), json!({})).await.json()["archived"], 1, "not what is at rest");
    }
    let s = until(&b, "both at rest", |b| ["near rest", "attic rest"].iter().all(|t| card(b, t)["resting"] == true)).await;
    assert_eq!((card(&s, "near rest")["space"].as_str(), card(&s, "attic rest")["space"].as_str()), (Some("main"), Some("studio")));
    for (space, own, other) in [("main", "near", "attic"), ("studio", "attic", "near")] {
        let key = b.app.access.new_key(&format!("{space}-builder"), true, space).unwrap();
        let tool = async |name: &str, args: Value| {
            let call = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": name, "arguments": args } });
            b.with_key(&key, "POST", "/mcp", call).await.json()["result"].clone()
        };
        let mut heard = String::new();
        for path in ["/api/board", "/api/archive", "/api/queue"] {
            heard += &b.with_key(&key, "GET", path, json!({})).await.body;
        }
        for (name, args) in [("board_read", json!({ "column": "done" })), ("board_read", json!({})), ("archive_read", json!({}))] {
            heard += &tool(name, args).await.to_string();
        }
        for word in ["rest", "work", "proof"] {
            assert!(heard.contains(&format!("{own} {word}")) && !heard.contains(&format!("{other} {word}")), "{space}, {word}: {heard}");
        }
        assert_eq!(tool("archive_read", json!({ "search": other })).await["structuredContent"], json!({ "total": 0, "cards": [] }));
        // One of the other space is answered as one that never was.
        let far = b.get(&format!("/api/archive?space={}", if space == "main" { "studio" } else { "main" })).await.json()["cards"][0]["id"].clone();
        for id in [&card(&s, &format!("{other} rest"))["id"], &far] {
            assert_eq!(tool("card_read", json!({ "id": id })).await, tool("card_read", json!({ "id": "nobody" })).await);
            let path = |id: &str| format!("/api/cards/{id}/comments");
            let (a, b) = (b.with_key(&key, "GET", &path(id.as_str().unwrap()), json!({})).await, b.with_key(&key, "GET", &path("nobody"), json!({})).await);
            assert_eq!((a.status, a.body), (404, b.body));
        }
    }
}
/// A conversation is only for reading, whichever machine it comes from: also with the rules of the space on, once it is done, and while
/// its machine does not answer. The person, a key and a tool all hear the same.
#[tokio::test(flavor = "multi_thread")]
async fn a_card_of_another_machine_follows_the_rules_of_one_of_this() {
    let f = three().await;
    let done = |title: &str| thread("z", "completed", json!({ "title": title, "projectId": "p2" }));
    f.set(|f| f.threads.push(done("near end")));
    f.at("m-attic", |m| m.threads.push(done("attic end")));
    let b = connected(&f).await;
    let key = b.app.access.new_key("builder", true, "main").unwrap();
    let rules = json!({ "owner": "Ana", "personTag": "needs-ana", "asks": ["deliver"], "proof": true });
    assert_eq!(b.send("PATCH", "/api/rules", rules).await.status, 200);
    let all_there = |b: &Value| b["cards"].as_array().unwrap().len() == 5 && !card(b, "attic end")["project"].is_null() && !card(b, "near end")["project"].is_null();
    until(&b, "five cards", all_there).await;
    let tool = async |name: &str, args: Value| {
        let call = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": name, "arguments": args } });
        b.with_key(&key, "POST", "/mcp", call).await.json()["result"].clone()
    };
    let said = |s: &Value| {
        let of = |title: &str| ["id", "column", "resting", "title", "version", "why", "missing", "for", "proof", "comments"].map(|k| card(s, title)[k].clone());
        ["near chat", "attic chat", "near end", "attic end"].map(of)
    };
    for lost in [false, true] {
        if lost {
            f.at("m-attic", |m| m.down = true);
            until(&b, "lost", |b| card(b, "attic chat")["lostSince"].is_string() && card(b, "attic end")["lostSince"].is_string()).await;
        }
        let before = all(&b).await;
        for title in ["near chat", "attic chat", "near end", "attic end"] {
            let c = card(&before, title);
            assert_eq!(c["resting"] == true, title.ends_with("end"), "what ended is only at rest: {c}");
            let path = format!("/api/cards/{}", c["id"].as_str().unwrap());
            let at = format!("{title}, lost {lost}");
            assert!(["why", "missing", "for", "proof", "comments"].iter().all(|k| c.get(*k).is_none()), "{at}: {c}");
            let changes = [
                json!({ "title": "x" }),
                json!({ "column": "next" }),
                json!({ "column": "done", "proof": "Seen" }),
                json!({ "column": "done" }),
                json!({ "tags": ["needs-ana"], "assignee": "Ana" }),
                json!({ "for": "agent", "brief": { "deliver": "x" } }),
            ];
            let mut asks: Vec<(&str, String, Value)> = changes.iter().map(|c| ("PATCH", path.clone(), c.clone())).collect();
            asks.push(("DELETE", path.clone(), json!({})));
            asks.push(("POST", format!("{path}/comments"), json!({ "text": "x" })));
            for (method, path, body) in &asks {
                for r in [b.send(method, path, body.clone()).await, b.with_key(&key, method, path, body.clone()).await] {
                    assert_eq!((r.status, r.json()["error"].as_str()), (409, Some("read_only")), "{at}: {method} {body}: {}", r.body);
                }
            }
            for (who, status, code) in [(None, 409, "read_only"), (Some(&key), 403, "person_only")] {
                let path = format!("{path}/archive");
                let r = match who {
                    None => b.send("POST", &path, json!({})).await,
                    Some(key) => b.with_key(key, "POST", &path, json!({})).await,
                };
                assert_eq!((r.status, r.json()["error"].as_str()), (status, Some(code)), "{at}");
            }
            let read = tool("card_read", json!({ "id": c["id"] })).await["structuredContent"].clone();
            assert_eq!((&read["comments"], &read["history"]), (&json!([]), &json!([])), "{at}: it stopping is no change of the card");
            for (method, path, body) in [("POST", format!("{path}/work"), json!({ "step": "x" })), ("DELETE", format!("{path}/work"), json!({})), ("POST", "/api/queue/take".into(), json!({ "id": c["id"] }))] {
                let r = b.with_key(&key, method, &path, body).await;
                assert_eq!((r.status, r.json()["error"].as_str()), (409, Some("read_only")), "{at}: {method} {path}: {}", r.body);
            }
            for (name, more) in [
                ("work_start", json!({ "step": "x" })),
                ("work_stop", json!({})),
                ("card_done", json!({ "proof": "Seen" })),
                ("card_done", json!({})),
                ("card_update", json!({ "tags": ["needs-ana"], "assignee": "Ana" })),
                ("comment_add", json!({ "text": "x" })),
                ("queue_take", json!({})),
            ] {
                let mut args = more.clone();
                args["id"] = c["id"].clone();
                let r = tool(name, args).await;
                assert!(r["isError"] == true && r["content"][0]["text"].as_str().unwrap().ends_with("(read_only)"), "{at}: {name} {more}: {r}");
            }
        }
        // Not in the queue, and not in what goes away with "all that is done".
        assert_eq!(b.with_key(&key, "GET", "/api/queue", json!({})).await.json()["cards"], json!([]));
        assert!(tool("queue_take", json!({})).await["structuredContent"]["card"].is_null());
        assert_eq!(b.send("POST", "/api/archive", json!({})).await.status, 200);
        assert_eq!(b.get("/api/archive").await.json()["total"], 0);
        assert_eq!(said(&all(&b).await), said(&before), "lost {lost}");
    }
}
