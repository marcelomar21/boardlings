//! What matters most about spaces: a key gets nothing from any space but its own, by any way in, not even that the others exist.
mod common;
use boardlings::{spaces, util};
use common::*;
use serde_json::{json, Value};

/// In every text of the studio. Whoever is somewhere else never sees it.
const SECRET: &str = "ULTRAMARINE";

struct Two {
    b: Board,
    /// Keys of the main space and of the studio.
    main: String,
    studio: String,
    /// A card in each one.
    here: String,
    there: String,
}
fn add_space(b: &Board, name: &str) -> String {
    let id = spaces::create(&b.dir.0, &b.app.access, name).unwrap();
    b.app.spaces.sync().unwrap();
    id
}
async fn two(s: Setup) -> Two {
    furnish(board(Setup { background: true, ..s }).await).await
}
async fn furnish(b: Board) -> Two {
    assert_eq!(add_space(&b, "Studio"), "studio");
    let (main, studio) = (b.app.access.new_key("builder", true, "main").unwrap(), b.app.access.new_key("printer", true, "studio").unwrap());
    let here = b.send("POST", "/api/cards", json!({ "title": "Water the plants" })).await.json()["id"].as_str().unwrap().to_string();
    let there = b.send("POST", "/api/cards?space=studio", json!({ "title": format!("{SECRET} poster"), "note": SECRET, "project": SECRET })).await.json()["id"].as_str().unwrap().to_string();
    assert_eq!(b.with_key(&studio, "POST", &format!("/api/cards/{there}/work"), json!({ "step": SECRET })).await.status, 200);
    Two { b, main, studio, here, there }
}
fn titles(b: &Value) -> Vec<&str> {
    b["cards"].as_array().unwrap().iter().map(|c| c["title"].as_str().unwrap()).collect()
}
fn tool(name: &str, args: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": name, "arguments": args } })
}
async fn line(b: &Board, key: &str, query: &str, more: &str) -> Live {
    Live::open(b.port, &format!("/api/live?{query}"), &format!("Authorization: Bearer {key}\r\n{more}")).await
}
async fn seq(b: &Board, space: &str) -> i64 {
    b.get(&format!("/api/board?space={space}")).await.json()["seq"].as_i64().unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn another_space_answers_like_one_that_does_not_exist() {
    let t = two(Setup::default()).await;
    let there = &t.there;
    let card = format!("/api/cards/{there}");
    let work = format!("{card}/work");
    let (comments, one, history, archive) = (format!("{card}/comments"), format!("{card}/comments/1"), format!("{card}/history"), format!("{card}/archive"));
    let routes = [
        ("GET", "/api/board"),
        ("GET", "/api/live"),
        ("POST", "/api/cards"),
        ("PATCH", card.as_str()),
        ("DELETE", card.as_str()),
        ("POST", work.as_str()),
        ("DELETE", work.as_str()),
        ("POST", "/api/demo"),
        ("POST", "/api/leave"),
        ("GET", "/api/t3/projects"),
        ("POST", "/api/t3/projects"),
        ("POST", "/api/t3/find"),
        ("POST", "/api/t3/connect"),
        ("POST", "/api/t3/disconnect"),
        ("GET", "/api/queue"),
        ("POST", "/api/queue/take"),
        ("GET", comments.as_str()),
        ("POST", comments.as_str()),
        ("DELETE", one.as_str()),
        ("GET", history.as_str()),
        ("POST", archive.as_str()),
        ("DELETE", archive.as_str()),
        ("GET", "/api/archive"),
        ("POST", "/api/archive"),
        ("GET", "/api/rules"),
        ("PATCH", "/api/rules"),
        ("GET", "/api/areas"),
        ("POST", "/api/areas"),
        ("PUT", "/api/areas"),
        ("PATCH", "/api/areas/print"),
        ("GET", "/api/agents"),
        ("POST", "/api/agents"),
        ("PATCH", "/api/agents/me"),
        ("PATCH", "/api/agents/ana"),
        ("DELETE", "/api/agents/ana"),
        ("POST", "/api/t3/area"),
        ("GET", "/api/nothing"),
        ("POST", "/mcp"),
    ];
    for (method, path) in routes {
        let ask = async |space: &str| {
            let r = t.b.with_key(&t.main, method, &format!("{path}?space={space}"), json!({ "title": "x", "step": "x", "on": true, "id": "p1", "space": "studio" })).await;
            (r.status, r.body)
        };
        let nowhere = ask("nowhere").await;
        assert_eq!(nowhere, (404, json!({ "error": "no_space", "message": "This space does not exist." }).to_string()), "{method} {path}");
        for space in ["studio", "all", "Studio", "STUDIO", "main,studio", "../studio", "main&space=studio", "studio%00", "%ff"] {
            assert_eq!(ask(space).await, nowhere, "{method} {path} {space}");
        }
    }
    // Without naming a space, the card of another one is as unknown as one that never was.
    let never = util::new_id();
    for (key, id) in [(&t.main, &t.there), (&t.studio, &t.here)] {
        for (method, end) in [("PATCH", ""), ("DELETE", ""), ("POST", "/work"), ("DELETE", "/work"), ("GET", "/comments"), ("POST", "/comments"), ("GET", "/history")] {
            let ask = async |id: &str| {
                let r = t.b.with_key(key, method, &format!("/api/cards/{id}{end}"), json!({ "title": "x", "step": "x", "text": "x" })).await;
                (r.status, r.body)
            };
            let r = ask(id).await;
            assert_eq!((r.0, &r), (404, &ask(&never).await), "{method} {end}");
        }
    }
    // A key may name its own space. The person may name any, and for them too a missing one is a 404.
    assert_eq!(titles(&t.b.with_key(&t.studio, "GET", "/api/board?space=studio", json!({})).await.json()), [format!("{SECRET} poster")]);
    assert_eq!((t.b.get("/api/board?space=nowhere").await.status, t.b.send("POST", "/api/cards?space=all", json!({ "title": "x" })).await.status), (404, 404));
    // Nothing of what was tried left a mark.
    let studio = t.b.get("/api/board?space=studio").await.json();
    assert_eq!((studio["cards"].as_array().unwrap().len(), find(&studio, there)["title"].as_str().unwrap().to_string()), (1, format!("{SECRET} poster")));
}

#[tokio::test(flavor = "multi_thread")]
async fn boards_and_mcp_show_one_space() {
    let t = two(Setup::default()).await;
    for path in ["/api/board", "/api/board?space=", "/api/board?space=main"] {
        let r = t.b.with_key(&t.main, "GET", path, json!({})).await;
        assert_eq!(titles(&r.json()), ["Water the plants"], "{path}");
        for word in [SECRET, "studio", "Studio", "printer", "spaces"] {
            assert!(!r.body.contains(word), "{path}: {word}");
        }
        assert_eq!(t.b.get(path).await.json()["cards"], r.json()["cards"], "without a space, the person gets the main one");
    }
    let mcp = async |key: &str, m: Value| t.b.with_key(key, "POST", "/mcp", m).await.body;
    let all = mcp(&t.main, tool("board_read", json!({ "search": "" }))).await;
    assert!(all.contains("Water the plants") && !all.contains(SECRET) && !all.contains("printer"), "{all}");
    let never = util::new_id();
    for (name, more) in [("card_update", json!({ "title": "x" })), ("card_done", json!({})), ("work_start", json!({ "step": "x" })), ("work_stop", json!({})), ("card_read", json!({})), ("comment_add", json!({ "text": "x" }))] {
        let ask = async |id: &str| {
            let mut a = more.clone();
            a["id"] = json!(id);
            mcp(&t.main, tool(name, a)).await
        };
        let r = ask(&t.there).await;
        assert!(r.contains("not_found") && r == ask(&never).await, "{name}: {r}");
    }
    assert!(mcp(&t.main, tool("board_read", json!({ "space": "studio" }))).await.contains("Unknown argument"));
    // What an agent makes lands in its own space.
    assert!(mcp(&t.studio, tool("card_add", json!({ "title": "Second poster" }))).await.contains("Second poster"));
    assert_eq!(titles(&t.b.state().await), ["Water the plants"]);
    // A name used again in another space opens nothing in the first one.
    assert!(t.b.app.access.revoke("printer").unwrap());
    let again = t.b.app.access.new_key("printer", true, "main").unwrap();
    assert_eq!(titles(&t.b.with_key(&again, "GET", "/api/board", json!({})).await.json()), ["Water the plants"]);
    assert_eq!(t.b.with_key(&t.studio, "GET", "/api/board", json!({})).await.status, 401);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_rules_the_queue_and_the_fields_of_a_card_stay_in_one_space() {
    let t = two(Setup::default()).await;
    let r = t.b.send("PATCH", "/api/rules?space=studio", json!({ "owner": SECRET, "personTag": SECRET, "asks": [{ "name": SECRET, "example": SECRET }] })).await;
    assert_eq!(r.status, 200, "{}", r.body);
    let ask = r.json()["asks"][0]["id"].as_str().unwrap().to_string();
    let full = json!({ "title": SECRET, "for": "agent", "brief": { ask: SECRET }, "tags": [SECRET], "assignee": "Rui", "nextStep": SECRET, "due": "2027-02-03" });
    let ready = t.b.send("POST", "/api/cards?space=studio", full).await.json();
    assert_eq!(ready["column"], "next", "{ready}");
    t.b.send("POST", "/api/cards?space=studio", json!({ "title": SECRET, "for": "agent", "waitingFor": SECRET })).await;
    t.b.send("POST", "/api/cards?space=studio", json!({ "title": SECRET, "for": "agent" })).await;

    let clean = |what: &str, body: &str| assert!(!body.to_lowercase().contains(&SECRET.to_lowercase()) && !body.contains("studio"), "{what}: {body}");
    // One of them went to the archive, with a comment.
    let old = t.b.send("POST", "/api/cards?space=studio", json!({ "title": SECRET, "column": "done" })).await.json()["id"].as_str().unwrap().to_string();
    for (end, body) in [("comments", json!({ "text": SECRET })), ("archive", json!({}))] {
        assert!(t.b.send("POST", &format!("/api/cards/{old}/{end}?space=studio"), body).await.status < 300);
    }
    clean("archive_read", &t.b.with_key(&t.main, "POST", "/mcp", tool("archive_read", json!({ "search": SECRET }))).await.body);
    for path in ["/api/board", "/api/queue", "/api/rules", "/api/archive"] {
        clean(path, &t.b.with_key(&t.main, "GET", path, json!({})).await.body);
        clean(path, &t.b.get(path).await.body);
    }
    clean("tools", &t.b.with_key(&t.main, "POST", "/mcp", json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" })).await.body);
    clean("queue_read", &t.b.with_key(&t.main, "POST", "/mcp", tool("queue_read", json!({}))).await.body);
    // The card at the head of the other queue is as unknown as one that never was, and an empty queue says nothing about it.
    let never = util::new_id();
    let take = async |id: &str| t.b.with_key(&t.main, "POST", "/api/queue/take", json!({ "id": id })).await;
    let r = take(ready["id"].as_str().unwrap()).await;
    assert_eq!((r.status, &r.body), (404, &take(&never).await.body));
    let call = async |id: &str| t.b.with_key(&t.main, "POST", "/mcp", tool("queue_take", json!({ "id": id }))).await.body;
    assert_eq!(call(ready["id"].as_str().unwrap()).await, call(&never).await);
    assert_eq!(t.b.with_key(&t.main, "POST", "/api/queue/take", json!({})).await.json(), json!({ "card": null }));
    // A question of the other space is as unknown as any other.
    let wrong = async |id: &str| t.b.with_key(&t.main, "POST", "/api/cards", json!({ "title": "x", "brief": { id: "x" } })).await;
    assert_eq!(wrong("ultramarine").await.status, 422);
    assert_eq!(wrong("ultramarine").await.body.replace("ultramarine", "?"), wrong("whatever").await.body.replace("whatever", "?"));
    assert_eq!(t.b.get(&format!("/api/archive?search={SECRET}")).await.json()["total"], 0);
    assert_eq!(t.b.with_key(&t.studio, "GET", "/api/archive", json!({})).await.json()["total"], 1);
    // Its own key gets all of it, and the person sees each rule with its space.
    assert!(t.b.with_key(&t.studio, "GET", "/api/queue", json!({})).await.body.contains(SECRET));
    let all = t.b.get("/api/board?space=all").await.json();
    assert_eq!((all["rules"]["main"]["owner"].as_str(), all["rules"]["studio"]["owner"].as_str()), (None, Some(SECRET)));
}

#[tokio::test(flavor = "multi_thread")]
async fn live_lines_and_replays_stay_in_one_space() {
    let t = two(Setup::default()).await;
    let (main, studio) = (seq(&t.b, "main").await, seq(&t.b, "studio").await);
    assert!(studio > main + 1000, "a new space does not count from 1");
    let mut l = line(&t.b, &t.main, &format!("since={main}"), "").await;
    let mut s = line(&t.b, &t.studio, &format!("since={studio}"), "").await;
    t.b.send("POST", "/api/cards?space=studio", json!({ "title": format!("{SECRET} live") })).await;
    t.b.send("POST", "/api/cards", json!({ "title": "Marker" })).await;
    let heard = l.until("Marker").await;
    assert!(!heard.contains(SECRET) && !heard.contains("studio") && heard.contains(&format!("id: {}\n", main + 1)), "{heard}");
    assert!(!s.until(&format!("{SECRET} live")).await.contains("Marker"));
    // The numbers of another space, or of all of them, only bring the order to read the board again: its own.
    for (query, header) in [
        (format!("since={}", studio - 1), String::new()),
        ("since=0".into(), format!("Last-Event-ID: {}\r\n", studio - 1)),
        ("since=0".into(), format!("Last-Event-ID: main:0,studio:{}\r\n", studio - 1)),
        (format!("since=main:0,studio:{}", studio - 1), String::new()),
        ("since=studio:0".into(), String::new()),
    ] {
        let all = line(&t.b, &t.main, &query, &header).await.rest().await;
        assert!(all.contains("event: reload") && !all.contains("event: change"), "{query} {header}: {all}");
    }
    let replay = line(&t.b, &t.main, "since=0", "Last-Event-ID: 0\r\n").await.until("Marker").await;
    assert!(replay.contains("Water the plants") && !replay.contains(SECRET), "{replay}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_person_sees_everything_together() {
    let t = two(Setup::default()).await;
    let b = t.b.get("/api/board?space=all").await.json();
    assert_eq!(b["spaces"], json!([{ "id": "main", "name": null, "demo": false, "broken": false }, { "id": "studio", "name": "Studio", "demo": false, "broken": false }]));
    let places: Vec<_> = b["cards"].as_array().unwrap().iter().map(|c| (c["title"].as_str().unwrap(), c["space"].as_str().unwrap())).collect();
    assert_eq!(places, [("Water the plants", "main"), ("ULTRAMARINE poster", "studio")]);
    assert_eq!((b["agents"][0]["name"].as_str(), b["agents"][0]["space"].as_str()), (Some("printer"), Some("studio")));
    let (main, studio) = (b["seq"]["main"].as_i64().unwrap(), b["seq"]["studio"].as_i64().unwrap());
    let mut l = Live::open(t.b.port, &format!("/api/live?space=all&since=main:{main},studio:{studio}"), "").await;
    t.b.send("POST", "/api/cards?space=studio", json!({ "title": "One" })).await;
    let heard = l.until("One").await;
    assert!(heard.contains("\"space\":\"studio\"") && heard.contains(&format!("id: main:{main},studio:{}\n", studio + 1)), "{heard}");
    t.b.send("POST", "/api/cards", json!({ "title": "Two" })).await;
    assert!(l.until("Two").await.contains("\"space\":\"main\""));
    // What was missed, in both.
    let mut l = Live::open(t.b.port, "/api/live?space=all", &format!("Last-Event-ID: main:{main},studio:{studio}\r\n")).await;
    let missed = l.until("One").await;
    assert!(missed.contains("Two") && !missed.contains("poster"), "{missed}");
    // A space that came later is not in what the page knows, so it reads the board again. So does an open page, by itself.
    add_space(&t.b, "Garden");
    assert!(l.rest().await.contains("event: reload"));
    assert!(Live::open(t.b.port, &format!("/api/live?space=all&since=main:{main},studio:{studio}"), "").await.rest().await.contains("event: reload"));
    // A new name while the page was between two lines: the numbers are the same, but not the list.
    let b = t.b.get("/api/board?space=all").await.json();
    let path = format!("/api/live?space=all&since=main:{},studio:{},garden:{}&list={}", b["seq"]["main"], b["seq"]["studio"], b["seq"]["garden"], b["list"].as_str().unwrap());
    let mut same = Live::open(t.b.port, &path, "").await;
    t.b.send("POST", "/api/cards", json!({ "title": "Three" })).await;
    assert!(!same.until("Three").await.contains("reload"));
    t.b.app.access.rename_space("garden", "Balcony").unwrap();
    t.b.app.spaces.sync().unwrap();
    let missed = Live::open(t.b.port, &path, "").await.rest().await;
    assert!(missed.contains("event: reload") && !missed.contains("Three"), "{missed}");
    // The example of one space leaves the others alone.
    assert_eq!(t.b.send("POST", "/api/demo?space=garden", json!({ "on": true })).await.status, 200);
    let b = t.b.get("/api/board?space=all").await.json();
    assert_eq!(b["spaces"].as_array().unwrap().iter().map(|s| s["demo"].as_bool().unwrap()).collect::<Vec<_>>(), [false, false, true]);
    assert!(b["cards"].as_array().unwrap().iter().all(|c| (c["source"] == "demo") == (c["space"] == "garden")));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_deleted_space_closes_under_an_open_page() {
    let t = two(Setup::default()).await;
    let old = seq(&t.b, "studio").await;
    let agent = line(&t.b, &t.studio, &format!("since={old}"), "").await;
    let person = Live::open(t.b.port, &format!("/api/live?space=studio&since={old}"), "").await;
    let all = Live::open(t.b.port, &format!("/api/live?space=all&since=main:{},studio:{old}", seq(&t.b, "main").await), "").await;
    // As the command does, from another program.
    let access = boardlings::access::Access::open(Some(&t.b.dir.0.join(boardlings::paths::DATABASE))).unwrap();
    access.delete_space("studio").unwrap();
    assert_eq!((t.b.with_key(&t.studio, "GET", "/api/board", json!({})).await.status, t.b.get("/api/board?space=studio").await.status), (401, 404), "at once");
    assert_eq!(t.b.send("PATCH", &format!("/api/cards/{}?space=studio", t.there), json!({ "title": "x" })).await.status, 404);
    assert!(!agent.rest().await.contains("event:") && !person.rest().await.contains("event:"), "the lines close, saying nothing");
    assert!(all.rest().await.contains("event: reload"));
    let left = || std::fs::read_dir(&t.b.dir.0).unwrap().any(|e| e.unwrap().file_name().to_str().unwrap().starts_with("space-"));
    for _ in 0..100 {
        if !left() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert!(!left(), "the board deletes the files");
    // The same name again: a page left open on the old one does not reach the new one.
    assert_eq!(add_space(&t.b, "Studio"), "studio-2");
    assert_eq!(t.b.with_key(&t.studio, "GET", "/api/board", json!({})).await.status, 401, "old keys stay dead");
    t.b.send("POST", "/api/cards?space=studio-2", json!({ "title": "Fresh" })).await;
    assert_eq!(titles(&t.b.get("/api/board?space=studio-2").await.json()), ["Fresh"]);
    assert_eq!((t.b.get("/api/board?space=studio").await.status, t.b.get(&format!("/api/live?space=studio&since={old}")).await.status), (404, 404));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_space_gets_nothing_of_the_one_just_deleted() {
    let t = two(Setup::default()).await;
    assert_eq!(add_space(&t.b, "Studio 1"), "studio-1");
    t.b.send("POST", "/api/cards?space=studio-1", json!({ "title": SECRET })).await;
    // The commands, from another program and one right after the other: the board is asked nothing in between.
    let dir = &t.b.dir.0;
    let access = boardlings::access::Access::open(Some(&dir.join(boardlings::paths::DATABASE))).unwrap();
    for (old, name) in [("studio", "Studio"), ("studio-1", "Studio 1!")] {
        access.delete_space(old).unwrap();
        spaces::clean(dir, &access).unwrap();
        let id = spaces::create(dir, &access, name).unwrap();
        let key = access.new_key(&format!("new-{old}"), true, &id).unwrap();
        let b = t.b.with_key(&key, "GET", "/api/board", json!({})).await;
        assert!(b.status == 200 && titles(&b.json()).is_empty() && !b.body.contains(SECRET), "{}", b.body);
        assert_eq!(t.b.with_key(&key, "POST", "/api/cards", json!({ "title": "Kept" })).await.status, 201);
        let file = boardlings::store::Store::open_existing(&dir.join(boardlings::paths::space_file(&id))).unwrap();
        assert_eq!(titles(&file.board().unwrap()), ["Kept"], "the card is in the file, for the next start");
        assert_ne!(id, old);
    }
}

#[test]
fn a_name_goes_to_only_one_of_many_commands() {
    let d = Temp::new();
    let file = d.0.join(boardlings::paths::DATABASE);
    let access = || boardlings::access::Access::open(Some(&file)).unwrap();
    let first = access();
    for round in 0..8 {
        let name = format!("Studio {round}");
        let together = std::sync::Barrier::new(5);
        let made = std::thread::scope(|s| {
            let all: Vec<_> = (0..5)
                .map(|_| {
                    s.spawn(|| {
                        let a = access();
                        together.wait();
                        spaces::create(&d.0, &a, &name)
                    })
                })
                .collect();
            all.into_iter().map(|t| t.join().unwrap()).collect::<Vec<_>>()
        });
        assert_eq!(made.iter().filter(|r| r.is_ok()).count(), 1, "{made:?}");
        assert!(made.iter().flat_map(|r| r.as_ref().err()).all(|e| e.1 == "name_taken"), "{made:?}");
        assert_eq!(first.spaces().unwrap().len(), round + 2);
        let files = std::fs::read_dir(&d.0).unwrap().filter(|e| e.as_ref().unwrap().file_name().to_str().unwrap().starts_with("space-")).count();
        assert_eq!(files, round + 1, "the others leave no file");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_space_that_breaks_leaves_the_others_alone() {
    let t = two(Setup::default()).await;
    rusqlite::Connection::open(t.b.dir.0.join("space-studio.db")).unwrap().execute("UPDATE cards SET data='{'", []).unwrap();
    let b = t.b.get("/api/board?space=all").await.json();
    assert_eq!((titles(&b), b["spaces"][1]["broken"].as_bool(), b["spaces"][0]["broken"].as_bool()), (vec!["Water the plants"], Some(true), Some(false)));
    assert_eq!((t.b.get("/api/board?space=studio").await.status, t.b.get("/api/board").await.status), (503, 200));
}

/// The bytes of the files of a space.
fn on_disk(b: &Board, file: &str) -> String {
    [file.to_string(), format!("{file}-wal")].iter().filter_map(|f| std::fs::read(b.dir.0.join(f)).ok()).map(|b| String::from_utf8_lossy(&b).into_owned()).collect()
}
fn conversations(f: &T3Code, more: Vec<Value>) {
    f.set(|f| f.threads = [vec![thread("plants", "running", json!({})), thread("poster", "running", json!({ "projectId": "p2", "title": format!("{SECRET} chat") }))], more].concat());
}

#[tokio::test(flavor = "multi_thread")]
async fn conversations_follow_their_project_and_leave_no_trace() {
    let f = t3_code().await;
    // One that ended a while ago: its card will be gone when the project moves, but not what was said about it.
    let ended = |ago: i64| thread("gone", "completed", json!({ "projectId": "p2", "title": format!("{SECRET} ended"), "updatedAt": util::iso(util::now_s() - ago) }));
    conversations(&f, vec![ended(60)]);
    let b = connected(&f).await;
    b.until("all three", |b| b["cards"].as_array().unwrap().len() == 3).await;
    conversations(&f, vec![ended(90_000)]);
    b.until("it left", |b| b["cards"].as_array().unwrap().len() == 2).await;
    let t = furnish(b).await;
    let b = &t.b;
    assert!(on_disk(b, "board.db").contains(&format!("{SECRET} ended")));
    let list = b.get("/api/t3/projects").await.json();
    assert_eq!(list["projects"], json!([{ "id": "p1", "name": "corner-shop", "space": "main", "machine": "" }, { "id": "p2", "name": "side-garden", "space": "main", "machine": "" }]));

    let from = seq(b, "main").await;
    let mut l = line(b, &t.main, &format!("since={from}"), "").await;
    for (bad, status) in [(json!({ "id": "p2", "space": "nowhere" }), 404), (json!({ "id": "p9", "space": "studio" }), 404), (json!({ "id": "p2", "space": "all" }), 404), (json!({ "id": "p2" }), 422)] {
        assert_eq!(b.send("POST", "/api/t3/projects", bad.clone()).await.status, status, "{bad}");
    }
    let r = b.send("POST", "/api/t3/projects", json!({ "id": "p2", "space": "studio" })).await;
    assert_eq!((r.status, r.json()["projects"][1]["space"].as_str()), (200, Some("studio")), "{}", r.body);
    // At once, without waiting for T3 Code.
    let (main, studio) = (b.state().await, b.get("/api/board?space=studio").await.json());
    assert!(find(&main, "t3-poster").is_null() && find(&studio, "t3-poster")["title"].as_str().unwrap().contains(SECRET));
    assert!(main["agents"].as_array().unwrap().iter().all(|a| a["id"] != "t3-poster"));
    assert!(!on_disk(b, "board.db").contains(SECRET) && !on_disk(b, "board.db").contains("t3-poster") && !on_disk(b, "board.db").contains("t3-gone"), "not in the file either");
    let heard = l.until("event: change").await + &line(b, &t.main, &format!("since={from}"), "").await.rest().await + &line(b, &t.main, "since=1", "").await.rest().await;
    assert!(heard.contains("reset") && !heard.contains(SECRET) && !heard.contains("poster"), "{heard}");

    // Each key counts only what is in its space, on the board and in the events.
    for (key, space, n) in [(&t.main, "main", 1), (&t.studio, "studio", 1)] {
        let s = b.with_key(key, "GET", "/api/board", json!({})).await.json();
        assert_eq!(s["t3"]["threads"], n, "{space}");
    }
    assert_eq!(b.get("/api/board?space=all").await.json()["t3"]["threads"], 2);
    let from = seq(b, "main").await;
    let mut l = line(b, &t.main, &format!("since={from}"), "").await;
    conversations(&f, vec![thread("second", "running", json!({ "projectId": "p2", "title": SECRET }))]);
    for _ in 0..200 {
        if b.get("/api/board?space=studio").await.json()["t3"]["threads"] == 2 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert_eq!(b.get("/api/board?space=studio").await.json()["t3"]["threads"], 2);
    b.send("POST", "/api/cards", json!({ "title": "Marker" })).await;
    let heard = l.until("Marker").await;
    assert!(!heard.contains("threads") && !heard.contains(SECRET), "news of the studio is not news here: {heard}");

    // A key without T3 Code gets none of it, in its own space too.
    let plain = b.app.access.new_key("plain", false, "studio").unwrap();
    let s = b.with_key(&plain, "GET", "/api/board", json!({})).await;
    assert!(s.json()["t3"].is_null() && !s.body.contains("t3-poster"));

    // The conversation itself moves to a project that goes elsewhere.
    conversations(&f, vec![thread("wander", "running", json!({ "title": "wandering" }))]);
    b.until("it is in the main space", |b| !find(b, "t3-wander").is_null()).await;
    conversations(&f, vec![thread("wander", "running", json!({ "projectId": "p2", "title": "wandering" }))]);
    b.until("it left", |b| find(b, "t3-wander").is_null()).await;
    for _ in 0..200 {
        if !find(&b.get("/api/board?space=studio").await.json(), "t3-wander").is_null() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert!(!find(&b.get("/api/board?space=studio").await.json(), "t3-wander").is_null() && !on_disk(b, "board.db").contains("wander"));

    // With the studio gone, its projects are in the main space again.
    b.app.access.delete_space("studio").unwrap();
    b.until("back", |b| !find(b, "t3-poster").is_null()).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn what_an_earlier_version_left_in_the_main_space_waits_for_the_first_answer() {
    let f = t3_code().await;
    let moves = |project: &str, title: &str| thread("moves", "running", json!({ "projectId": project, "title": title }));
    conversations(&f, vec![moves("p1", "Sort the seeds")]);
    let b = board(Setup { t3: Some(f.port), ..Default::default() }).await;
    // It ends the way a program does.
    let life = tokio::runtime::Runtime::new().unwrap();
    {
        let _inside = life.enter();
        boardlings::http::background(&b.app);
    }
    let r = b.send("POST", "/api/t3/connect", json!({})).await;
    b.get(&f.approve(r.json()["url"].as_str().unwrap())).await;
    b.until("connected", |b| b["cards"].as_array().unwrap().len() == 3).await;
    let t = furnish(b).await;
    assert_eq!(t.b.send("POST", "/api/t3/projects", json!({ "id": "p2", "space": "studio" })).await.status, 200);
    let (dir, main) = (t.b.dir.clone(), t.main);
    drop(t.b);
    tokio::task::spawn_blocking(move || drop(life)).await.unwrap();
    // Version 0.1.0 writes whole records, without the project: a new one, and one that went to the project of the studio.
    let c = rusqlite::Connection::open(dir.0.join("board.db")).unwrap();
    c.execute("INSERT INTO cards(id,source,data) SELECT 't3-poster','t3',json_remove(json_set(data,'$.id','t3-poster','$.title',?1,'$.agent.id','t3-poster'),'$.t3Project') FROM cards WHERE id='t3-plants'", [SECRET]).unwrap();
    c.execute("INSERT INTO agents(id,source,data) SELECT 't3-poster','t3',json_set(data,'$.id','t3-poster','$.step',?1) FROM agents WHERE id='t3-plants'", [SECRET]).unwrap();
    c.execute("UPDATE cards SET data=json_remove(json_set(data,'$.title',?1),'$.t3Project') WHERE id='t3-moves'", [SECRET]).unwrap();
    c.execute("INSERT INTO events(source,body) SELECT 't3',json_object('type','created','card',json(data)) FROM cards WHERE id='t3-poster'", []).unwrap();
    drop(c);
    conversations(&f, vec![moves("p2", SECRET)]);
    f.set(|f| f.down = true);
    let b = board_in(dir, Setup { t3: Some(f.port), background: true, ..Default::default() }).await;
    let s = b.until("lost", |b| b["t3"]["state"] == "lost").await;
    assert!(!find(&s, "t3-plants").is_null(), "what is known to belong here stays");
    let seen = b.with_key(&main, "GET", "/api/board", json!({})).await.body + &line(&b, &main, "since=1", "").await.rest().await + &on_disk(&b, "board.db");
    assert!(!seen.contains(SECRET) && !seen.contains("t3-poster") && !seen.contains("t3-moves"));
    f.set(|f| f.down = false);
    b.send("POST", "/api/t3/find", json!({})).await;
    b.until("back", |b| b["t3"]["state"] == "connected").await;
    let studio = b.get("/api/board?space=studio").await.json();
    assert!(!find(&studio, "t3-poster").is_null() && !find(&studio, "t3-moves").is_null());
    assert!(!b.state().await.to_string().contains(SECRET));
}

#[tokio::test(flavor = "multi_thread")]
async fn disconnecting_forgets_every_space_and_keeps_the_choice() {
    let f = t3_code().await;
    conversations(&f, vec![]);
    let t = furnish(connected(&f).await).await;
    let b = &t.b;
    assert_eq!(b.send("POST", "/api/t3/projects", json!({ "id": "p2", "space": "studio" })).await.status, 200);
    assert_eq!(b.send("POST", "/api/t3/disconnect", json!({})).await.json()["revoked"], true);
    for (space, file) in [("main", "board.db"), ("studio", "space-studio.db")] {
        assert!(!b.get(&format!("/api/board?space={space}")).await.body.contains("t3-") && !on_disk(b, file).contains("t3-p"), "{space}");
    }
    assert_eq!(b.get("/api/t3/projects").await.json()["projects"], json!([]));
    // Connected again, what was private stays where the person put it.
    let from = seq(b, "main").await;
    let r = b.send("POST", "/api/t3/connect", json!({})).await;
    assert_eq!(b.get(&f.approve(r.json()["url"].as_str().unwrap())).await.status, 200);
    b.until("connected", |b| b["t3"]["state"] == "connected").await;
    assert!(!find(&b.get("/api/board?space=studio").await.json(), "t3-poster").is_null());
    let mut l = line(b, &t.main, &format!("since={from}"), "").await;
    assert!(!l.until("t3-plants").await.contains("poster"));
}
