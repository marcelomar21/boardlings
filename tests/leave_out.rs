//! What the owner leaves out never gets to the board, nor to any byte of its folder. What was there before leaves the same way.
mod common;
use boardlings::access::{project_key, Access};
use boardlings::leave_out::Change;
use boardlings::people::By;
use boardlings::store::{Card, Column, Source, Store};
use boardlings::{backup, paths, spaces, t3, util};
use common::provider::{provider, signed};
use common::*;
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// In the titles that never should get anywhere.
const MARK: &str = "SENTINEL";
/// In the titles that were on the board, until the person changed the rule.
const WAS: &str = "HEIRLOOM";

fn row(id: &str, status: &str, title: &str, more: Value) -> Value {
    let mut t = thread(id, status, json!({ "title": title }));
    t.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    t
}
fn kid(id: &str, status: &str, mother: &str, relation: Value) -> Value {
    row(id, status, &format!("{MARK} {id}"), json!({ "parentThreadId": mother, "relationshipToParent": relation }))
}
/// The files of a folder that have this word somewhere, in any page of theirs.
fn holding(dir: &Path, word: &str) -> Vec<String> {
    let mut all = vec![];
    for f in std::fs::read_dir(dir).unwrap().flatten() {
        // Windows does not let anybody read some files of an open database. The last look is with the board closed.
        let bytes = std::fs::read(f.path()).unwrap_or_default();
        if bytes.windows(word.len()).any(|w| w == word.as_bytes()) {
            all.push(f.file_name().into_string().unwrap());
        }
    }
    all
}
/// Waits for the file to be written again, which comes right after the card left.
async fn gone(dir: &Path, word: &str) {
    let t = Instant::now();
    while !holding(dir, word).is_empty() {
        assert!(t.elapsed() < Duration::from_secs(10), "{word} is still in {:?}", holding(dir, word));
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}
/// Looks at the folder all the time, so that a title that was there for a moment is found too.
struct Watch(Arc<AtomicBool>, Arc<Mutex<BTreeSet<String>>>, Option<std::thread::JoinHandle<()>>);
impl Watch {
    fn over(dir: &Path, word: &'static str) -> Self {
        let (over, found, dir) = (Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(BTreeSet::new())), dir.to_path_buf());
        let (o, f) = (over.clone(), found.clone());
        let t = std::thread::spawn(move || {
            while !o.load(Ordering::Relaxed) {
                f.lock().unwrap().extend(holding(&dir, word));
                std::thread::sleep(Duration::from_millis(10));
            }
        });
        Self(over, found, Some(t))
    }
    fn found(mut self) -> BTreeSet<String> {
        self.0.store(true, Ordering::Relaxed);
        self.2.take().unwrap().join().unwrap();
        self.1.lock().unwrap().clone()
    }
}
/// As `boardlings t3 leave-out` does it: another program, with files of its own.
fn terminal(dir: &Path, change: Change) {
    let access = Access::open(Some(&dir.join(paths::DATABASE))).unwrap();
    access.change_leave_out(&change).unwrap();
    spaces::leave_out(dir, &access).unwrap();
}
fn titles(b: &Value) -> Vec<String> {
    let mut l: Vec<String> = b["cards"].as_array().unwrap().iter().map(|c| c["title"].as_str().unwrap().into()).collect();
    l.sort();
    l
}
async fn all(b: &Board) -> Value {
    b.get("/api/board?space=all").await.json()
}
async fn until(b: &Board, want: &[&str]) {
    let t = Instant::now();
    loop {
        let now = titles(&all(b).await);
        if now == want {
            return;
        }
        assert!(t.elapsed() < Duration::from_secs(20), "wanted {want:?}, got {now:?}");
        tokio::time::sleep(Duration::from_millis(15)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_of_what_is_left_out_goes_anywhere() {
    let f = t3_code().await;
    let marked = |id: &str, status: &str, more: Value| row(id, status, &format!("{MARK} {id}"), more);
    f.set(|f| {
        f.threads = vec![
            row("open", "running", "Water the ferns", json!({})),
            kid("kid", "running", "open", json!("subagent")),
            kid("kid-old", "completed", "open", Value::Null),
            marked("mother", "completed", json!({ "archivedAt": util::iso(util::now_s()) })),
            kid("orphan", "running", "mother", json!("subagent")),
            kid("orphan-old", "completed", "nowhere", json!("subagent")),
            row("title", "running", &format!("[PRIVÁTE]  {MARK} one"), json!({})),
            marked("project", "running", json!({ "projectId": "p2" })),
            marked("ended", "completed", json!({})),
            marked("closed", "completed", json!({ "settled": true, "settledAt": util::iso(util::now_s() - 60) })),
            marked("put-off", "failed", json!({ "snoozed": true })),
        ]
    });
    let attic = vec![
        row("open", "running", "Fix the lamp", json!({})),
        row("roof", "waiting", "Mend the roof", json!({ "projectId": "p2" })),
        row("title", "running", &format!("[private] {MARK} two"), json!({})),
        kid("kid", "running", "gone", json!("subagent")),
    ];
    let projects = vec![json!({ "id": "p1", "title": "attic-lamp" }), json!({ "id": "p2", "title": "attic-roof" })];
    f.far("m-attic", "Attic", Far { threads: attic, projects, ..Default::default() });

    // Chosen before T3 Code is connected, and it holds from the first reading.
    let b = board(Setup { t3: Some(f.port), background: true, ..Default::default() }).await;
    let dir = b.dir.0.clone();
    let watch = Watch::over(&dir, MARK);
    terminal(&dir, Change { titles: vec!["[private]".into()], projects: vec!["p2".into()], only_live: Some(true), ..Default::default() });
    assert_eq!(spaces::create(&dir, &b.app.access, "Studio").unwrap(), "studio");
    b.app.spaces.sync().unwrap();
    let key = b.app.access.new_key("watcher", true, "main").unwrap();
    let auth = format!("Authorization: Bearer {key}\r\n");
    let from = all(&b).await["seq"].clone();
    let (one, both) = (format!("/api/live?since={}", from["main"]), format!("/api/live?space=all&since=main:{},studio:{}", from["main"], from["studio"]));
    let mut lines = [Live::open(b.port, &both, "").await, Live::open(b.port, &one, "").await, Live::open(b.port, &one, &auth).await];
    connect(&b, &f).await;
    until(&b, &["Fix the lamp", "Mend the roof", "Water the ferns"]).await;
    let hidden = async || b.get("/api/t3/projects").await.json()["leaveOut"].clone();
    assert_eq!(hidden().await, json!({ "titles": ["[private]"], "onlyLive": true, "conversations": 6 }), "how many, and nothing else");
    let s = all(&b).await;
    assert_eq!((find(&s, "t3-open")["agent"]["step"].as_str(), s["t3"]["threads"].as_i64()), (Some("Working with 1 subagent"), Some(3)), "a subagent still counts");
    // Everything that anybody can ask for.
    let quiet = async |when: &str| {
        let search = |tool: &str| json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": tool, "arguments": { "search": MARK } } });
        let mut said = String::new();
        for path in ["/api/board", "/api/board?space=all", "/api/board?space=studio", "/api/t3/projects", "/api/archive", "/api/queue", "/api/cards/t3-title/history", "/api/cards/t3-kid/comments"] {
            said += &b.get(path).await.body;
            said += &b.with_key(&key, "GET", path, json!({})).await.body;
        }
        said += &b.with_key(&key, "POST", "/mcp", search("board_read")).await.body;
        said += &b.with_key(&key, "POST", "/mcp", json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "board_read", "arguments": {} } })).await.body;
        assert!(!said.replace(&format!("\"{MARK}\""), "").contains(MARK), "{when}: {said}");
        for id in ["t3-kid", "t3-orphan", "t3-title", "t3-project", "t3-ended", "t3-closed", "t3-put-off", "t3-mother"] {
            assert!(!said.contains(&format!("{id}\"")), "{when}: {id}");
        }
        assert_eq!(holding(&dir, MARK), Vec::<String>::new(), "{when}");
    };
    quiet("the first readings").await;

    // One that is left out starts to work under another name, and is on the board by right. Then it gets a name that keeps it out.
    f.set(|f| f.threads[8] = row("ended", "running", &format!("Paint the {WAS} fence"), json!({})));
    let fence = format!("Paint the {WAS} fence");
    until(&b, &["Fix the lamp", "Mend the roof", &fence, "Water the ferns"]).await;
    assert!(!holding(&dir, WAS).is_empty() || cfg!(windows), "the way to look finds what is there");
    f.set(|f| f.threads[8]["title"] = json!(format!("[Private] {MARK} fence")));
    until(&b, &["Fix the lamp", "Mend the roof", "Water the ferns"]).await;
    gone(&dir, WAS).await;
    quiet("another title").await;
    // It ends, while only what is going on has a place.
    f.set(|f| f.threads[8]["title"] = json!(fence.clone()));
    until(&b, &["Fix the lamp", "Mend the roof", &fence, "Water the ferns"]).await;
    f.set(|f| f.threads[8]["status"] = json!("completed"));
    until(&b, &["Fix the lamp", "Mend the roof", "Water the ferns"]).await;
    gone(&dir, WAS).await;
    // One that is archived over there takes along what was said of it.
    f.set(|f| f.threads[8]["status"] = json!("running"));
    until(&b, &["Fix the lamp", "Mend the roof", &fence, "Water the ferns"]).await;
    f.set(|f| f.threads[8]["archivedAt"] = json!(util::iso(util::now_s())));
    until(&b, &["Fix the lamp", "Mend the roof", "Water the ferns"]).await;
    gone(&dir, WAS).await;

    // The rule changes in a terminal, with the board running. The open pages read it again.
    f.set(|f| f.threads[8] = row("ended", "running", &fence, json!({})));
    until(&b, &["Fix the lamp", "Mend the roof", &fence, "Water the ferns"]).await;
    let from = b.state().await["seq"].clone();
    let mut l = Live::open(b.port, &format!("/api/live?since={from}"), "").await;
    terminal(&dir, Change { titles: vec!["paint THE".into()], ..Default::default() });
    l.until("\"reset\"").await;
    until(&b, &["Fix the lamp", "Mend the roof", "Water the ferns"]).await;
    gone(&dir, WAS).await;
    // A reading that was on its way may still have had it. Whoever asks for what they missed does not get it.
    let missed = Live::open(b.port, &format!("/api/live?since={from}"), "").await.until("reload").await;
    assert!(!missed.contains(WAS) && !missed.contains("t3-ended"), "{missed}");
    quiet("another rule").await;

    // On the page: a project of another machine, whose ids repeat, and back.
    let lamp = project_key("m-attic", "p1");
    let place = async |body: Value| {
        let r = b.send("POST", "/api/t3/projects", body).await;
        assert_eq!(r.status, 200, "{}", r.body);
        let r = r.json();
        r["projects"].as_array().unwrap().iter().find(|p| p["id"] == lamp.as_str()).map(|p| json!([p["name"], p["space"], p["left"]])).unwrap()
    };
    assert_eq!(place(json!({ "id": lamp, "space": "studio" })).await, json!(["attic-lamp", "studio", false]));
    until(&b, &["Fix the lamp", "Mend the roof", "Water the ferns"]).await;
    assert_eq!(place(json!({ "id": lamp, "left": true })).await, json!(["attic-lamp", "studio", true]));
    assert_eq!(titles(&all(&b).await), ["Mend the roof", "Water the ferns"], "at once");
    gone(&dir, "Fix the lamp").await;
    assert_eq!(place(json!({ "id": lamp, "space": "studio" })).await, json!(["attic-lamp", "studio", false]));
    until(&b, &["Fix the lamp", "Mend the roof", "Water the ferns"]).await;
    assert_eq!(titles(&b.get("/api/board?space=studio").await.json()), ["Fix the lamp"]);
    assert_eq!(b.send("POST", "/api/t3/projects", json!({ "id": "nobody", "left": true })).await.status, 404);

    // Titles and the rest of the rule, on the page.
    for (body, error) in [
        (json!({}), "bad_field"),
        (json!({ "titles": "x" }), "bad_field"),
        (json!({ "titles": [1] }), "bad_field"),
        (json!({ "onlyLive": "yes" }), "bad_field"),
        (json!({ "titles": [" "] }), "bad_title"),
        (json!({ "titles": ["x".repeat(101)] }), "too_long"),
    ] {
        let r = b.send("POST", "/api/t3/leave-out", body.clone()).await;
        assert_eq!((r.status, r.json()["error"].as_str()), (422, Some(error)), "{body}");
    }
    let r = b.send("POST", "/api/t3/leave-out", json!({ "titles": ["[private]", "water"] })).await.json();
    assert_eq!((&r["leaveOut"]["titles"], &r["leaveOut"]["onlyLive"]), (&json!(["[private]", "water"]), &json!(true)), "what was not sent stays");
    until(&b, &["Fix the lamp", "Mend the roof", &fence]).await;
    let r = b.send("POST", "/api/t3/leave-out", json!({ "titles": ["[private]", "paint the"] })).await;
    assert_eq!(r.status, 200);
    until(&b, &["Fix the lamp", "Mend the roof", "Water the ferns"]).await;
    gone(&dir, WAS).await;

    // T3 Code says nonsense, goes away and comes back.
    f.set(|f| f.garbage = true);
    b.until("lost", |b| b["t3"]["state"] == "lost").await;
    quiet("nonsense").await;
    f.set(|f| (f.garbage, f.down) = (false, true));
    tokio::time::sleep(Duration::from_millis(300)).await;
    // The rule also holds while it does not answer.
    terminal(&dir, Change { titles: vec!["mend".into()], ..Default::default() });
    until(&b, &["Fix the lamp", "Water the ferns"]).await;
    gone(&dir, "Mend the roof").await;
    f.set(|f| f.down = false);
    b.until("back", |b| b["t3"]["state"] == "connected").await;
    until(&b, &["Fix the lamp", "Water the ferns"]).await;
    quiet("back again").await;

    // A copy has the rule, and nothing of what it leaves out.
    let (safe, new) = (Temp::new(), Temp::new());
    let copy = backup::backup(&dir, &safe.0).unwrap_or_else(|e| panic!("{e}")).folder;
    backup::restore(&copy, &new.0).unwrap_or_else(|e| panic!("{e}"));
    let rule = b.app.access.leave_out().unwrap();
    for d in [&copy, &new.0] {
        assert!(holding(d, "Fix the lamp") == ["space-studio.db"] && holding(d, MARK).is_empty() && holding(d, WAS).is_empty(), "{d:?}");
        assert!(Access::open(Some(&d.join(paths::DATABASE))).unwrap().leave_out().unwrap().same(&rule));
    }

    // Disconnected and connected again, it still holds.
    assert_eq!(b.send("POST", "/api/t3/disconnect", json!({})).await.status, 200);
    assert!(titles(&all(&b).await).is_empty() && b.app.access.leave_out().unwrap().same(&rule));
    connect(&b, &f).await;
    until(&b, &["Fix the lamp", "Water the ferns"]).await;
    quiet("connected again").await;

    // What each open line heard since before the connection.
    b.send("POST", "/api/cards", json!({ "title": "Marker" })).await;
    for l in &mut lines {
        let heard = l.until("Marker").await;
        assert!(heard.contains("Water the ferns") && !heard.contains(MARK), "{heard}");
    }
    assert_eq!(watch.found(), BTreeSet::new(), "not even for a moment");
}

/// Where each conversation is: `title>space`.
fn places(b: &Value) -> Vec<String> {
    let mut l: Vec<String> = b["cards"].as_array().unwrap().iter().map(|c| format!("{}>{}", c["title"].as_str().unwrap(), c["space"].as_str().unwrap())).collect();
    l.sort();
    l
}
async fn placed(b: &Board, want: &[&str]) {
    let t = Instant::now();
    loop {
        let now = places(&all(b).await);
        if now == want {
            return;
        }
        assert!(t.elapsed() < Duration::from_secs(20), "wanted {want:?}, got {now:?}");
        tokio::time::sleep(Duration::from_millis(15)).await;
    }
}
fn to(l: &[(&str, &str)]) -> Vec<(String, String)> {
    l.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

/// A title is never in the file of a space that is not its own, not even for a moment.
#[tokio::test(flavor = "multi_thread")]
async fn a_conversation_goes_where_its_title_its_group_or_its_project_says() {
    let f = t3_code().await;
    let group = json!({ "group": { "id": "g1", "name": format!("{WAS} group") }, "projectId": "p2" });
    f.set(|f| {
        f.threads = vec![
            row("roses", "running", &format!("[plants] {MARK} roses"), group.clone()),
            row("ferns", "running", "[Plants]  Indoor ferns", json!({})),
            row("frames", "running", "Frames", group.clone()),
            row("lamp", "running", "Lamp", json!({ "projectId": "p2", "group": null })),
            row("door", "running", "Door", json!({})),
            row("secret", "running", "[private] [plants] seeds", group.clone()),
        ]
    });
    let b = board(Setup { t3: Some(f.port), background: true, ..Default::default() }).await;
    let dir = b.dir.0.clone();
    for name in ["Studio", "Garden", "Attic"] {
        spaces::create(&dir, &b.app.access, name).unwrap();
    }
    b.app.spaces.sync().unwrap();
    let watch = Watch::over(&dir, MARK);
    let from = b.state().await["seq"].clone();
    let mut line = Live::open(b.port, &format!("/api/live?since={from}"), "").await;
    let groups = to(&[(&format!("{} GROUP", WAS.to_lowercase()), "attic")]);
    terminal(&dir, Change { titles: vec!["[private]".into()], title_spaces: to(&[("[plants]", "garden"), ("[plants] indoor", "studio")]), group_spaces: groups, ..Default::default() });
    connect(&b, &f).await;
    let roses = format!("[plants] {MARK} roses>garden");
    placed(&b, &["Door>main", "Frames>attic", "Lamp>main", "[Plants]  Indoor ferns>studio", &roses]).await;

    // Only those that no other rule sends somewhere go with their project, there and back.
    let project = async |id: &str, space: &str| assert_eq!(b.send("POST", "/api/t3/projects", json!({ "id": id, "space": space })).await.status, 200);
    project("p2", "studio").await;
    let want = ["Door>main", "Frames>attic", "Lamp>studio", "[Plants]  Indoor ferns>studio", &roses];
    assert_eq!(places(&all(&b).await), want, "at once");
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(places(&all(&b).await), want, "and after more readings");

    // Another title.
    let title = |n: usize, title: String| f.set(|f| f.threads[n]["title"] = json!(title));
    title(3, format!("[plants] {MARK} lamp"));
    let lamp = format!("[plants] {MARK} lamp>garden");
    placed(&b, &["Door>main", "Frames>attic", "[Plants]  Indoor ferns>studio", &lamp, &roses]).await;
    gone_from(&dir, "space-studio.db", "Lamp").await;
    title(3, "Lamp".into());
    placed(&b, &want).await;
    // Another group, and none.
    f.set(|f| f.threads[4]["group"] = group["group"].clone());
    placed(&b, &["Door>attic", "Frames>attic", "Lamp>studio", "[Plants]  Indoor ferns>studio", &roses]).await;
    gone_from(&dir, "board.db", "Door").await;
    f.set(|f| f.threads[4]["group"] = json!(null));
    placed(&b, &want).await;
    gone_from(&dir, "space-attic.db", "Door").await;

    // T3 Code stops telling the groups, of all conversations at once: they were turned off there. Each one keeps the group it had.
    let told: Vec<Value> = f.on.lock().unwrap().threads.iter().map(|t| t["group"].clone()).collect();
    f.set(|f| {
        f.threads.iter_mut().for_each(|t| drop(t.as_object_mut().unwrap().remove("group")));
        f.threads.push(row("late", "running", "Late", json!({})));
    });
    let late = ["Door>main", "Frames>attic", "Lamp>studio", "Late>main", "[Plants]  Indoor ferns>studio", &roses];
    placed(&b, &late).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(places(&all(&b).await), late, "and after more readings");
    f.set(|f| {
        f.threads.pop();
        f.threads.iter_mut().zip(told).for_each(|(t, g)| t["group"] = g);
    });
    placed(&b, &want).await;

    // The rule changes in a terminal, while T3 Code does not answer.
    f.set(|f| f.down = true);
    b.until("lost", |b| b["t3"]["state"] == "lost").await;
    terminal(&dir, Change { title_spaces: to(&[("door", "studio")]), ..Default::default() });
    placed(&b, &["Door>studio", "Frames>attic", "Lamp>studio", "[Plants]  Indoor ferns>studio", &roses]).await;
    gone_from(&dir, "board.db", "Door").await;
    terminal(&dir, Change { forget_group_spaces: true, ..Default::default() });
    placed(&b, &["Door>studio", "Frames>studio", "Lamp>studio", "[Plants]  Indoor ferns>studio", &roses]).await;
    f.set(|f| f.down = false);
    b.until("back", |b| b["t3"]["state"] == "connected").await;
    let want = ["Door>studio", "Frames>studio", "Lamp>studio", "[Plants]  Indoor ferns>studio", &roses];
    placed(&b, &want).await;

    // Nobody hears of a group, nor of what went to another space.
    let mut said = String::new();
    for path in ["/api/board?space=all", "/api/t3/projects", "/api/cards/t3-frames/history?space=studio"] {
        said += &b.get(path).await.body;
    }
    b.send("POST", "/api/cards", json!({ "title": "Marker" })).await;
    let heard = line.until("Marker").await;
    assert!(!said.contains(WAS) && !said.contains("t3Group") && !heard.contains(WAS) && !heard.contains(MARK), "{said}\n{heard}");
    let found = watch.found();
    assert!(found.iter().all(|f| f.starts_with("space-garden.db")), "{found:?}");

    // Without its space a rule is gone, and the next one in order decides.
    b.app.access.delete_space("studio").unwrap();
    placed(&b, &["Door>main", "Frames>main", "Lamp>main", "Marker>main", "[Plants]  Indoor ferns>garden", &roses]).await;
}
/// The command and the board follow a new rule at the same time. Whoever read the board between the two steps of the command hears again.
#[tokio::test(flavor = "multi_thread")]
async fn the_pages_hear_twice_of_a_new_rule() {
    let f = t3_code().await;
    let b = board(Setup { t3: Some(f.port), background: true, ..Default::default() }).await;
    connect(&b, &f).await;
    let from = b.state().await["seq"].clone();
    let mut line = Live::open(b.port, &format!("/api/live?since={from}"), "").await;
    terminal(&b.dir.0, Change { titles: vec!["[private]".into()], ..Default::default() });
    line.until("\"reset\"").await;
    // Time for the reading that follows, which tells too.
    tokio::time::sleep(Duration::from_millis(1500)).await;
    b.send("POST", "/api/cards", json!({ "title": "Marker" })).await;
    line.until("Marker").await;
    line.until("\"reset\"").await;
}
/// Waits until a file and the log beside it do not have this word.
async fn gone_from(dir: &Path, file: &str, word: &str) {
    let t = Instant::now();
    while holding(dir, word).iter().any(|f| f.starts_with(file)) {
        assert!(t.elapsed() < Duration::from_secs(10), "{word} is still in {file}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// When SQLite moves rows inside a page it may leave a copy of one where no row is, and `secure_delete` does not know of it. That is rare, so
/// here a row goes without `secure_delete`, which leaves the same. Then any conversation that leaves has to take it along.
type Way = (&'static str, fn(&Store));
#[test]
fn the_file_keeps_no_piece_of_what_left() {
    let t3 = |id: &str| Card { t3_project: Some(format!("of-{id}")), ..Card::new(format!("t3-{id}"), Source::T3, format!("Conversation {id}"), Column::Working) };
    let ways: [Way; 3] = [
        ("another rule", |s| assert_eq!(s.take_out(|c| c.id == "t3-b", false).unwrap().len(), 1)),
        ("not in the reading", |s| s.mirror(Source::T3, s.mirrored().unwrap().into_iter().filter(|c| c.id != "t3-b").collect()).unwrap()),
        ("left out of the reading", |s| s.let_go(&["t3-b".to_string()].into()).unwrap()),
    ];
    for (way, leave) in ways {
        let t = Temp::new();
        let file = t.0.join(paths::DATABASE);
        let s = Store::open(Some(&file)).unwrap();
        s.mirror(Source::T3, vec![t3("a"), t3("b")]).unwrap();
        let c = rusqlite::Connection::open(&file).unwrap();
        c.execute_batch(&format!("PRAGMA secure_delete=OFF; INSERT INTO cards(id,source,data) VALUES('x','t3','{}'); DELETE FROM cards WHERE id='x';", WAS.repeat(200))).unwrap();
        drop(c);
        assert!(!holding(&t.0, WAS).is_empty() || cfg!(windows), "{way}: the way to look finds what is there");
        leave(&s);
        assert_eq!(s.mirrored().unwrap().len(), 1, "{way}");
        // On Windows an open file can be read only in part.
        drop(s);
        assert_eq!(holding(&t.0, WAS), Vec::<String>::new(), "{way}");
        assert_eq!(holding(&t.0, "Conversation b"), Vec::<String>::new(), "{way}");
        assert!(!holding(&t.0, "Conversation a").is_empty(), "{way}");
    }
}

/// The first one that leaves takes every event of T3 Code along. An open page hears of the next ones too.
#[test]
fn each_one_that_leaves_is_told() {
    let t3 = |id: &str| Card { t3_project: Some(format!("of-{id}")), ..Card::new(format!("t3-{id}"), Source::T3, format!("Conversation {id}"), Column::Working) };
    let t = Temp::new();
    let s = Store::open(Some(&t.0.join(paths::DATABASE))).unwrap();
    s.mirror(Source::T3, ["a", "b", "c", "d", "e"].map(t3).into()).unwrap();
    let last = || s.board().unwrap()["seq"].as_i64().unwrap();
    let ways: [Way; 3] =
        [("the first", |s| s.let_go(&["t3-a".to_string()].into()).unwrap()), ("the second", |s| s.let_go(&["t3-b".to_string()].into()).unwrap()), ("another rule", |s| assert_eq!(s.take_out(|c| c.id == "t3-d", false).unwrap().len(), 1))];
    for (way, leave) in ways {
        let before = last();
        leave(&s);
        assert!(last() > before, "{way}: nobody was told");
    }
    let before = last();
    s.let_go(&["t3-a".to_string()].into()).unwrap();
    assert_eq!(last(), before, "it was not here any more");
}

/// Disconnecting leaves no piece either.
#[test]
fn the_file_keeps_no_piece_after_disconnecting() {
    let t = Temp::new();
    let file = t.0.join(paths::DATABASE);
    let s = Store::open(Some(&file)).unwrap();
    s.mirror(Source::T3, vec![Card::new("t3-a".into(), Source::T3, format!("{WAS} a"), Column::Working)]).unwrap();
    let c = rusqlite::Connection::open(&file).unwrap();
    c.execute_batch(&format!("PRAGMA secure_delete=OFF; INSERT INTO cards(id,source,data) VALUES('x','t3','{}'); DELETE FROM cards WHERE id='x';", WAS.repeat(200))).unwrap();
    drop(c);
    s.purge(Source::T3).unwrap();
    drop(s);
    assert_eq!(holding(&t.0, WAS), Vec::<String>::new());
}

#[test]
fn a_subagent_never_gets_a_card() {
    let cards = |rows: &[Value]| t3::to_cards(rows, &HashMap::new(), util::now_s());
    let mother = |more: Value| row("mother", "running", "Mother", more);
    let away = json!({ "archivedAt": util::iso(util::now_s()) });
    for relation in [json!("subagent"), Value::Null, json!("")] {
        for status in ["running", "completed", "failed", "waiting"] {
            let one = kid("kid", status, "mother", relation.clone());
            for (rows, left) in [(vec![mother(json!({})), one.clone()], 1), (vec![mother(away.clone()), one.clone()], 0), (vec![one.clone()], 0), (vec![one.clone(), kid("grandkid", "running", "kid", json!("subagent"))], 0)] {
                let c = cards(&rows);
                assert!(c.len() == left && c.iter().all(|c| c.title == "Mother"), "{relation} {status}: {:?}", c.iter().map(|c| &c.title).collect::<Vec<_>>());
            }
        }
    }
    // A person goes on with a fork, whatever became of the first conversation.
    for rows in [vec![row("fork", "running", "Fork", json!({ "parentThreadId": "mother", "relationshipToParent": "fork" }))], vec![row("own", "running", "Own", json!({ "parentThreadId": "" }))]] {
        assert_eq!(cards(&rows).len(), 1);
    }
}

/// A guest does not learn that something was left out, nor how much.
#[tokio::test(flavor = "multi_thread")]
async fn only_an_owner_knows_what_is_left_out() {
    let f = t3_code().await;
    f.set(|f| f.threads = vec![row("open", "running", "Water the ferns", json!({})), row("title", "running", &format!("[private] {MARK}"), json!({}))]);
    let p = provider().await;
    let b = signed(&p, Setup { t3: Some(f.port), background: true, ..Default::default() }).await;
    b.app.access.set_person("bo@example.com", false, true, &["main".into()], By::Board(None)).unwrap();
    let who = |email: &str| format!("{}={}", common::provider::SESSION, open_session(&b.app.access, email));
    let (ana, bo) = (who("ana@example.com"), who("bo@example.com"));
    assert_eq!(b.at(&ana, "POST", "/api/t3/leave-out", Some(json!({ "titles": ["[private]"] }))).await.status, 200);
    let from = b.at(&bo, "GET", "/api/board", None).await.json()["seq"].clone();
    let mut line = Live::open_as(b.port, &format!("/api/live?since={from}"), &format!("Host: {}\r\nCookie: {bo}\r\n", common::provider::NAME)).await;
    let r = b.at(&ana, "POST", "/api/t3/connect", Some(json!({}))).await;
    assert_eq!(b.at(&ana, "GET", &f.approve(r.json()["url"].as_str().unwrap()), None).await.status, 200);
    let mut said = line.until("Water the ferns").await;
    for path in ["/api/board", "/api/board?space=all", "/api/archive"] {
        said += &b.at(&bo, "GET", path, None).await.body;
    }
    assert!(said.contains("Water the ferns") && !["private", "leaveOut", "onlyLive", MARK].iter().any(|w| said.contains(w)), "{said}");
    for (method, path, body) in [("GET", "/api/t3/projects", None), ("POST", "/api/t3/leave-out", Some(json!({ "titles": [] }))), ("POST", "/api/t3/projects", Some(json!({ "id": "p1", "left": true })))] {
        let r = b.at(&bo, method, path, body).await;
        assert_eq!((r.status, r.json()["error"].as_str()), (403, Some("owner_only")), "{method} {path}");
    }
    assert_eq!(b.at(&ana, "GET", "/api/t3/projects", None).await.json()["leaveOut"]["conversations"], 1);
}
