//! The program itself, as a person runs it.
mod common;
use boardlings::{paths, util};
use common::*;
use serde_json::json;
use std::io::{BufRead, BufReader, ErrorKind, Read};
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};

fn program(exe: &Path, data: &Path, args: &[&str]) -> Command {
    let mut c = Command::new(exe);
    // Port 9 answers nobody, so a real T3 Code on this computer is never touched.
    // Nor are the shell files of whoever runs the tests: `uninstall` cleans them.
    c.env("HOME", data.with_extension("home")).env_remove("ZDOTDIR").env_remove("XDG_CONFIG_HOME");
    c.args(args).env("BOARDLINGS_DATA", data).env("BOARDLINGS_T3_ORIGIN", "http://127.0.0.1:9").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    c
}
fn exe() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_boardlings"))
}
fn run(data: &Path, args: &[&str]) -> (bool, String) {
    run_with(exe(), data, args)
}
fn run_with(exe: &Path, data: &Path, args: &[&str]) -> (bool, String) {
    let Output { status, stdout, stderr } = program(exe, data, args).output().unwrap();
    (status.success(), String::from_utf8(stdout).unwrap() + &String::from_utf8(stderr).unwrap())
}
/// Runs a program that was just copied. On Linux, a test that starts another program at that moment
/// can hold the copy open for writing a little longer.
fn output_of_copy(c: &mut Command) -> Output {
    for _ in 0..50 {
        match c.output() {
            Err(e) if e.kind() == ErrorKind::ExecutableFileBusy => std::thread::sleep(std::time::Duration::from_millis(20)),
            o => return o.unwrap(),
        }
    }
    panic!("the copy of the program stayed busy");
}
struct Running(Child, u16, Vec<String>);
impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
/// Starts a board and reads what it prints until it is ready.
fn start(data: &Path, args: &[&str]) -> Running {
    start_with(exe(), data, args)
}
fn start_with(exe: &Path, data: &Path, args: &[&str]) -> Running {
    launch(&mut program(exe, data, &[args, &["--no-open"]].concat()))
}
fn launch(c: &mut Command) -> Running {
    let mut c = c.spawn().unwrap();
    let mut lines = vec![];
    for l in BufReader::new(c.stdout.take().unwrap()).lines() {
        lines.push(l.unwrap());
        if lines.last().unwrap().contains("Ctrl+C") {
            break;
        }
    }
    let port = lines.first().and_then(|l| l.rsplit(':').next()).and_then(|p| p.parse().ok());
    let Some(port) = port else {
        let mut e = String::new();
        let _ = c.stderr.take().unwrap().read_to_string(&mut e);
        panic!("did not start: {lines:?} {e}");
    };
    Running(c, port, lines)
}

/// Whoever reads left before the first line, as in `boardlings status | head -1`.
fn unread() -> Stdio {
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    writer.into()
}
#[test]
fn a_reader_that_leaves_early_is_no_problem() {
    let d = Temp::new();
    assert!(run(&d.0, &["key", "new", "builder"]).0);
    for (args, works) in [
        (&["status"][..], true),
        (&["--help"], true),
        (&["--version"], true),
        (&["key", "list"], true),
        (&["key", "new", "painter"], true),
        (&["key", "revoke", "painter"], true),
        (&["space", "new", "Studio"], true),
        (&["space", "list"], true),
        (&["space", "rename", "studio", "Workshop"], true),
        (&["space", "set", "main", "--owner", "Ana", "--proof", "on"], true),
        (&["space", "show", "main"], true),
        (&["disconnect"], true),
        (&["dance"], false),
    ] {
        let o = program(exe(), &d.0, args).stdout(unread()).output().unwrap();
        let said = String::from_utf8(o.stderr).unwrap();
        assert!(o.status.success() == works && !said.contains("panicked") && !said.contains("pipe"), "{args:?}: {said}");
        // The work was done all the same, and with nobody to hear an error either.
        let s = program(exe(), &d.0, args).stdout(unread()).stderr(unread()).status().unwrap();
        assert!(s.code().is_some_and(|c| c < 2), "{args:?}: {s}");
    }
    assert!(run(&d.0, &["space", "list"]).1.contains("Workshop"));
    assert!(run(&d.0, &["space", "show", "main"]).1.contains("Ana"));
}
/// Takes nothing more, as a full disk would: writing there is an error, and not because the reader left.
#[cfg(unix)]
fn full() -> (Stdio, std::os::unix::net::UnixStream) {
    use std::io::Write;
    let (mut writer, reader) = std::os::unix::net::UnixStream::pair().unwrap();
    writer.set_nonblocking(true).unwrap();
    while writer.write(&[b'.'; 1]).is_ok() || writer.write(&[b'.'; 4096]).is_ok() {}
    (std::os::fd::OwnedFd::from(writer).into(), reader)
}
#[cfg(unix)]
#[test]
fn an_answer_that_was_not_written_is_a_failure() {
    let d = Temp::new();
    let (to, _reader) = full();
    let o = program(exe(), &d.0, &["--version"]).stdout(to).output().unwrap();
    let said = String::from_utf8(o.stderr).unwrap();
    assert!(o.status.code() == Some(1) && said.contains("Could not write") && !said.contains("panicked"), "{}: {said}", o.status);
    let (to, _reader) = full();
    let o = program(exe(), &d.0, &["key", "new", "builder"]).stderr(to).output().unwrap();
    assert!(o.status.code() == Some(1) && !o.stdout.is_empty(), "{}", o.status);
    assert!(run(&d.0, &["key", "list"]).1.contains("builder"), "the work was done");
}
#[tokio::test]
async fn a_board_nobody_reads_keeps_running() {
    keeps_running(unread(), unread()).await;
    #[cfg(unix)]
    {
        let ((out, _a), (err, _b)) = (full(), full());
        keeps_running(out, err).await;
    }
}
async fn keeps_running(out: Stdio, err: Stdio) {
    let d = Temp::new();
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let mut c = program(exe(), &d.0, &["--no-open", "--port", &port.to_string()]).stdout(out).stderr(err).spawn().unwrap();
    let mut answered = false;
    for _ in 0..100 {
        answered = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.is_ok();
        if answered {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    // Everything it prints when it starts was printed by now.
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    let gone = c.try_wait().unwrap();
    let _ = (c.kill(), c.wait());
    assert!(answered && gone.is_none(), "{gone:?}");
}

#[test]
fn says_who_it_is_and_refuses_nonsense() {
    let d = Temp::new();
    assert_eq!(run(&d.0, &["--version"]), (true, format!("boardlings {}\n", env!("CARGO_PKG_VERSION"))));
    let (ok, help) = run(&d.0, &["--help"]);
    assert!(ok && help.contains("Not affiliated with or endorsed by T3 Code"));
    for bad in [
        &["dance"][..],
        &["--nope"],
        &["status", "--port", "5"],
        &["--purge"],
        &["key"],
        &["key", "new", "two words"],
        &["key", "revoke", "nobody"],
        &["key", "list", "--with-t3"],
        &["--with-t3"],
        &["key", "new", "a", "--space", "nowhere"],
        &["--space", "main"],
        &["space"],
        &["space", "new", " "],
        &["space", "delete", "nowhere"],
        &["space", "delete", "main"],
        &["space", "rename", "nowhere", "Name"],
        &["t3"],
        &["t3", "leave-out", "--only-live", "maybe"],
        &["t3", "leave-out", "--machine", "m-attic"],
        &["t3", "leave-out", "--project", "two\nlines"],
        &["t3", "leave-out", "--project", "The name of a project"],
        &["key", "list", "--title", "x"],
        &["t3", "route", "--title", "x"],
        &["t3", "route", "--space", "main"],
        &["t3", "route", "--title", "none", "--space", "main"],
        &["t3", "route", "--group", "x", "--space", "nowhere"],
        &["t3", "route", "--project", "p1", "--space", "main"],
        &["t3", "leave-out", "--group", "x"],
    ] {
        assert!(!run(&d.0, bad).0, "{bad:?}");
    }
}

#[test]
fn a_title_or_a_group_gets_a_space() {
    let t = Temp::new();
    let said = |args: &[&str]| {
        let (ok, text) = run(&t.0, args);
        assert!(ok, "{args:?}: {text}");
        text
    };
    said(&["space", "new", "Garden"]);
    assert_eq!(said(&["t3", "route"]), "Space by how the title begins: none\nSpace by group: none\n");
    said(&["t3", "route", "--title", "[plants]", "--title", "[trees]", "--space", "garden"]);
    let both = "Space by how the title begins:\n  [plants] -> garden\n  [trees] -> garden\nSpace by group:\n  Seeds -> main\n";
    assert_eq!(said(&["t3", "route", "--group", "Seeds", "--space", "main"]), both);
    // Each command leaves the rule of the other alone.
    said(&["t3", "leave-out", "--title", "[private]"]);
    assert_eq!(said(&["t3", "route"]), both);
    assert_eq!(said(&["t3", "route", "--title", "none", "--title", "[roots]", "--group", "none", "--space", "garden"]), "Space by how the title begins:\n  [roots] -> garden\nSpace by group: none\n");
    assert_eq!(said(&["t3", "route", "--title", "none"]), "Space by how the title begins: none\nSpace by group: none\n");
    assert!(said(&["t3", "leave-out"]).starts_with("Left out, by how the title begins: [private]\n"));
}

#[tokio::test(flavor = "multi_thread")]
async fn runs_once_per_folder_and_manages_keys() {
    let t = Temp::new();
    let d = t.0.join("data");
    // Asking does not create anything.
    assert!(run(&d, &["status"]).1.contains("Board: not running") && !d.exists());
    let r = start(&d, &[]);
    assert_eq!(raw(r.1, "GET", "/health", &[], None).await.json(), json!({ "ok": true, "version": env!("CARGO_PKG_VERSION") }));
    let b = raw(r.1, "GET", "/api/board", &[], None).await.json();
    assert_eq!((b["demo"].as_bool(), b["t3"]["state"].as_str()), (Some(true), Some("not_found")));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&d), mode(&d.join(paths::DATABASE)), mode(&d.join("board.db-wal"))), (0o700, 0o600, 0o600));
    }
    let (ok, out) = run(&d, &["--no-open"]);
    assert!(ok && out.contains(&format!("already running at http://127.0.0.1:{}", r.1)), "{out}");
    // Whoever asks for a key, or replaces a leaked one, has to know that it did not happen.
    for option in [&["--require-key"][..], &["--host", "0.0.0.0"], &["--public-url", "https://board.example"], &["--port", "1"], &["--new-access-key"], &["--require-key", "--new-access-key"]] {
        let (ok, out) = run(&d, &[option, &["--no-open"]].concat());
        assert!(!ok && out.contains("Stop it first") && out.contains(&option.join(" ")), "{option:?} {out}");
        assert_eq!(out.contains("was not replaced"), option.contains(&"--new-access-key"), "{out}");
    }
    assert!(run(&d, &["--no-open", "--port", &r.1.to_string()]).0, "it is on that port already");
    let s = run(&d, &["status"]).1;
    assert!(s.contains("Board: running at http://127.0.0.1:") && s.contains("not connected") && s.contains("Agent keys: none"), "{s}");
    // A key made in the terminal works at once on the running board, and stops at once.
    let out = program(exe(), &d, &["key", "new", "builder"]).output().unwrap();
    let key = String::from_utf8(out.stdout).unwrap().trim().to_string();
    let auth = format!("Bearer {key}");
    let ping = async || raw(r.1, "POST", "/mcp", &[("Authorization", &auth), ("Content-Type", "application/json")], Some("{\"id\":1,\"method\":\"ping\"}")).await;
    assert_eq!(ping().await.status, 200);
    let list = run(&d, &["key", "list"]).1;
    assert!(list.starts_with("builder") && !list.contains(&key) && !list.contains("T3 Code"));
    assert!(run(&d, &["key", "new", "watcher", "--with-t3"]).1.contains("T3 Code conversations"));
    assert!(run(&d, &["key", "list"]).1.contains("sees T3 Code") && run(&d, &["status"]).1.contains("watcher (sees T3 Code)"));
    assert!(run(&d, &["key", "revoke", "builder"]).0);
    assert_eq!(ping().await.status, 401);
    assert!(run(&d, &["disconnect"]).1.contains("was not connected"));
    assert!(!run(&d, &["uninstall"]).0, "it is running");
    for e in std::fs::read_dir(&d).unwrap() {
        let name = e.unwrap().file_name().into_string().unwrap();
        assert!(paths::ours(&name), "uninstall --purge does not know {name}");
    }
}

/// `boardlings space delete`, with what the person types.
fn delete_space(data: &Path, id: &str, answer: &str) -> (bool, String) {
    use std::io::Write;
    let mut c = program(exe(), data, &["space", "delete", id]).stdin(Stdio::piped()).spawn().unwrap();
    c.stdin.take().unwrap().write_all(answer.as_bytes()).unwrap();
    let o = c.wait_with_output().unwrap();
    (o.status.success(), String::from_utf8(o.stdout).unwrap() + &String::from_utf8(o.stderr).unwrap())
}

#[tokio::test(flavor = "multi_thread")]
async fn spaces_are_made_renamed_and_deleted_under_a_running_board() {
    let t = Temp::new();
    let d = t.0.join("data");
    let r = start(&d, &[]);
    assert!(!run(&d, &["status"]).1.contains("Spaces:"), "whoever has one space reads nothing new");
    assert_eq!(run(&d, &["space", "list"]).1, "main  Main\n");
    assert!(run(&d, &["space", "new", "Studio"]).1.contains("Its id is studio."));
    for taken in ["studio", "Main"] {
        assert!(!run(&d, &["space", "new", taken]).0, "{taken}");
    }
    assert!(run(&d, &["space", "new", "Estúdio!"]).1.contains("Its id is estudio."));
    assert!(run(&d, &["space", "rename", "studio", "Print shop"]).0 && run(&d, &["space", "rename", "main", "Home"]).0);
    assert_eq!(run(&d, &["space", "list"]).1, "main  Home\nstudio  Print shop\nestudio  Estúdio!\n");
    assert!(run(&d, &["status"]).1.contains("Spaces: Home (main), Print shop (studio), Estúdio! (estudio)"));
    let key = String::from_utf8(program(exe(), &d, &["key", "new", "printer", "--space", "studio"]).output().unwrap().stdout).unwrap().trim().to_string();
    assert!(run(&d, &["key", "list"]).1.contains("space studio"));
    // The running board takes all of it at once.
    let auth = format!("Bearer {key}");
    let head = [("Authorization", auth.as_str()), ("Content-Type", "application/json")];
    assert_eq!(raw(r.1, "POST", "/api/cards", &head, Some("{\"title\":\"Cut the paper\"}")).await.status, 201);
    let own = raw(r.1, "GET", "/api/board", &head, None).await.json();
    assert_eq!((own["cards"].as_array().unwrap().len(), own["demo"].as_bool()), (1, Some(false)), "a new space starts empty");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(d.join("space-studio.db")).unwrap().permissions().mode() & 0o777, 0o600);
    }
    for no in ["", "yes\n", "Print shop\n"] {
        let (ok, out) = delete_space(&d, "studio", no);
        assert!(!ok && out.contains("1 cards and its 1 agent keys") && out.contains("Nothing was deleted"), "{no:?} {out}");
    }
    assert!(!delete_space(&d, "main", "main\n").0 && d.join("space-studio.db").exists());
    let (ok, out) = delete_space(&d, "studio", "studio\n");
    assert!(ok && !out.contains("still in use"), "{out}");
    assert!(!std::fs::read_dir(&d).unwrap().any(|e| e.unwrap().file_name().to_str().unwrap().starts_with("space-studio")));
    assert_eq!(raw(r.1, "GET", "/api/board", &head, None).await.status, 401);
    assert_eq!(raw(r.1, "GET", "/api/board?space=studio", &[], None).await.status, 404);
    assert!(!run(&d, &["key", "list"]).1.contains("printer"));
    drop(r);
    // Everything goes with the rest of the data.
    let copy = t.0.join(exe().file_name().unwrap());
    std::fs::copy(exe(), &copy).unwrap();
    assert!(d.join("space-estudio.db").exists() && output_of_copy(&mut program(&copy, &d, &["uninstall", "--purge"])).status.success() && !d.exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_rules_of_a_space_change_under_a_running_board() {
    let t = Temp::new();
    let r = start(&t.0, &[]);
    let page = [("X-Boardlings", "1"), ("Content-Type", "application/json")];
    assert_eq!(run(&t.0, &["space", "show", "main"]).1, "Owner: none\nTag for a person: none\nA card for an agent has to say: What to deliver\nProof when a card is done: off\nTags that do not show on a closed card: none\n");
    let c = raw(r.1, "POST", "/api/cards", &page, Some(&json!({ "title": "Sign", "tags": ["needs-ana"], "assignee": "Ana" }).to_string())).await.json();
    assert_eq!(c["column"], "next");
    let (ok, said) = run(&t.0, &["space", "set", "main", "--owner", "Ana", "--person-tag", "needs-ana", "--ask", "context", "--ask", "Budget: Up to 200", "--proof", "on"]);
    assert_eq!((ok, said.as_str()), (true, "Owner: Ana\nTag for a person: needs-ana\nA card for an agent has to say: Context, Budget\nProof when a card is done: on\nTags that do not show on a closed card: none\n"));
    let b = raw(r.1, "GET", "/api/board", &[], None).await.json();
    let c = b["cards"].as_array().unwrap().iter().find(|x| x["id"] == c["id"]).unwrap();
    assert_eq!((c["why"].as_str(), b["rules"]["asks"][1]["example"].as_str()), (Some("only_you"), Some("Up to 200")));
    // What is not named stays.
    assert!(run(&t.0, &["space", "set", "main", "--ask", "none"])
        .1
        .ends_with("Owner: Ana\nTag for a person: needs-ana\nA card for an agent has to say: only its title\nProof when a card is done: on\nTags that do not show on a closed card: none\n"));
    let hidden = async |tags: serde_json::Value| assert_eq!(raw(r.1, "GET", "/api/rules", &[], None).await.json()["hiddenTags"], tags);
    assert!(run(&t.0, &["space", "set", "main", "--hide-tag", "size-*", "--hide-tag=paper"]).1.ends_with("done: on\nTags that do not show on a closed card: size-*, paper\n"));
    hidden(json!(["size-*", "paper"])).await;
    assert!(run(&t.0, &["space", "set", "main", "--proof", "on"]).1.ends_with("size-*, paper\n"));
    assert!(run(&t.0, &["space", "set", "main", "--hide-tag", "none"]).1.ends_with("closed card: none\n"));
    hidden(json!([])).await;
    assert!(run(&t.0, &["space", "set", "main", "--owner", "none"]).1.contains("Owner: none\nTag for a person: needs-ana"));
    for (args, why) in [
        (&["space", "set", "main"][..], ""),
        (&["space", "set", "nowhere", "--owner", "Ana"], "no space"),
        (&["space", "show", "nowhere"], "no space"),
        (&["space", "set", "main", "--person-tag", "a,b"], ""),
        (&["space", "set", "main", "--owner"], "--owner needs a name"),
        (&["space", "set", "main", "--proof", "maybe"], "on or off"),
        (&["space", "set", "main", "--hide-tag"], "--hide-tag needs a tag"),
        (&["space", "set", "main", "--hide-tag", "a-tag-with-more-than-thirty-letters"], "each of up to 30"),
        (&["space", "show", "main", "--hide-tag", "paper"], "does not go with"),
        (&["status", "--owner", "Ana"], "does not go with"),
    ] {
        let (ok, said) = run(&t.0, args);
        assert!(!ok && said.contains(why), "{args:?}: {said}");
    }
}
/// The rules set on the command line, and an agent with a key made there, against the program itself.
#[tokio::test(flavor = "multi_thread")]
async fn a_key_from_the_command_line_does_not_get_around_the_rules_set_there() {
    let t = Temp::new();
    let r = start(&t.0, &[]);
    assert!(run(&t.0, &["space", "set", "main", "--owner", "Ana", "--person-tag", "needs-ana", "--proof", "on"]).0);
    let key = program(exe(), &t.0, &["key", "new", "builder"]).output().unwrap();
    let auth = format!("Bearer {}", String::from_utf8(key.stdout).unwrap().trim());
    let agent = [("Authorization", auth.as_str()), ("Content-Type", "application/json")];
    let page = [("X-Boardlings", "1"), ("Content-Type", "application/json")];
    let ask = async |who: &[(&str, &str)], method: &str, path: &str, body: serde_json::Value| raw(r.1, method, path, who, Some(&body.to_string())).await.json();
    let call = async |tool: &str, args: serde_json::Value| {
        let r = ask(&agent, "POST", "/mcp", json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": tool, "arguments": args } })).await;
        r["result"]["content"][0]["text"].as_str().unwrap().to_string()
    };
    let theirs = ask(&page, "POST", "/api/cards", json!({ "title": "Sign", "tags": ["needs-ana"], "assignee": "Ana" })).await;
    let draft = ask(&page, "POST", "/api/cards", json!({ "title": "Draw", "for": "agent" })).await;
    for (c, code) in [(&theirs, "only_you"), (&draft, "draft")] {
        let path = format!("/api/cards/{}", c["id"].as_str().unwrap());
        assert_eq!(ask(&agent, "POST", &format!("{path}/work"), json!({ "step": "x" })).await["error"], code);
        assert_eq!(ask(&agent, "PATCH", &path, json!({ "column": "done", "proof": "x" })).await["error"], code);
        assert!(call("work_start", json!({ "id": c["id"], "step": "x" })).await.ends_with(&format!("({code})")));
        assert!(call("card_done", json!({ "id": c["id"], "proof": "x" })).await.ends_with(&format!("({code})")));
    }
    let c = ask(&agent, "POST", "/api/cards", json!({ "title": "Mine" })).await;
    let path = format!("/api/cards/{}", c["id"].as_str().unwrap());
    for proof in [json!({}), json!({ "proof": null }), json!({ "proof": "" }), json!({ "proof": "  " })] {
        let mut body = proof.clone();
        body["column"] = json!("done");
        assert_eq!(ask(&agent, "PATCH", &path, body.clone()).await["error"], "needs_proof", "{proof}");
        body["id"] = c["id"].clone();
        assert!(call("card_update", body).await.ends_with("(needs_proof)"), "{proof}");
    }
    assert_eq!(ask(&agent, "PATCH", &path, json!({ "column": "done", "proof": "Seen" })).await["column"], "done");
    assert_eq!(ask(&agent, "PATCH", &path, json!({ "proof": null })).await["error"], "needs_proof");
}

#[tokio::test(flavor = "multi_thread")]
async fn disconnecting_leaves_the_example_as_the_person_left_it() {
    let t = Temp::new();
    let r = start(&t.0, &[]);
    assert!(run(&t.0, &["space", "new", "Studio"]).0);
    let page = [("X-Boardlings", "1"), ("Content-Type", "application/json")];
    assert_eq!(raw(r.1, "POST", "/api/demo?space=studio", &page, Some("{\"on\":true}")).await.status, 200);
    for space in ["main", "studio"] {
        assert_eq!(raw(r.1, "PATCH", &format!("/api/cards/demo-2?space={space}"), &page, Some("{\"title\":\"Changed by hand\"}")).await.status, 200);
    }
    assert!(run(&t.0, &["disconnect"]).0);
    for space in ["main", "studio"] {
        let b = raw(r.1, "GET", &format!("/api/board?space={space}"), &[], None).await.json();
        assert!(titles(&b).contains(&"Changed by hand".into()) && b["cards"].as_array().unwrap().len() == 10, "{space}: {b}");
    }
}
#[tokio::test(flavor = "multi_thread")]
async fn a_space_without_its_file_is_logged_once() {
    let t = Temp::new();
    assert!(run(&t.0, &["space", "new", "Studio"]).0);
    std::fs::remove_file(t.0.join("space-studio.db")).unwrap();
    let mut r = start(&t.0, &[]);
    for _ in 0..3 {
        assert_eq!(raw(r.1, "GET", "/api/board?space=studio", &[], None).await.status, 503);
        assert_eq!(raw(r.1, "GET", "/api/board?space=all", &[], None).await.json()["spaces"][1]["broken"], true);
    }
    r.0.kill().unwrap();
    let mut log = String::new();
    r.0.stderr.take().unwrap().read_to_string(&mut log).unwrap();
    assert_eq!(log.matches("could not open the space studio").count(), 1, "{log}");
}

const OLD_KEY: &str = "made-up-key";
fn titles(b: &serde_json::Value) -> Vec<String> {
    b["cards"].as_array().unwrap().iter().map(|c| c["title"].as_str().unwrap().into()).collect()
}
#[tokio::test(flavor = "multi_thread")]
async fn a_folder_of_the_first_version_becomes_the_main_space() {
    let t = Temp::new();
    let c = rusqlite::Connection::open(t.0.join(paths::DATABASE)).unwrap();
    c.execute_batch(include_str!("fixtures/board-0.1.0.sql")).unwrap();
    c.execute("UPDATE keys SET hash=?1", [boardlings::util::sha(OLD_KEY)]).unwrap();
    drop(c);
    let r = start(&t.0, &[]);
    let b = raw(r.1, "GET", "/api/board", &[], None).await.json();
    assert_eq!(titles(&b), ["Water the plants", "Pick the paper", "Sort the seeds"]);
    assert_eq!((b["seq"].as_i64(), b["demo"].as_bool()), (Some(18), Some(false)), "the numbers of the events go on, so an open page misses nothing");
    let all = raw(r.1, "GET", "/api/board?space=all", &[], None).await.json();
    assert_eq!(all["spaces"], json!([{ "id": "main", "name": null, "demo": false, "broken": false }]));
    let auth = format!("Bearer {OLD_KEY}");
    let head = [("Authorization", auth.as_str()), ("Content-Type", "application/json")];
    let mine = b["cards"][2]["id"].as_str().unwrap();
    assert_eq!(raw(r.1, "DELETE", &format!("/api/cards/{mine}"), &head, None).await.status, 200, "the key works, and still owns its card");
    assert_eq!(std::fs::read_dir(&t.0).unwrap().filter(|e| e.as_ref().unwrap().file_name().to_str().unwrap().ends_with(".db")).count(), 1, "no other file for whoever has one space");
}
/// Needs the published program: `BOARDLINGS_OLD=<file> cargo test`. CI downloads it.
#[tokio::test(flavor = "multi_thread")]
async fn a_folder_goes_to_the_new_version_and_back() {
    let Some(old) = std::env::var_os("BOARDLINGS_OLD").map(std::path::PathBuf::from) else { return eprintln!("skipped: BOARDLINGS_OLD is not set") };
    let t = Temp::new();
    let board = async |r: &Running, auth: &str| raw(r.1, "GET", "/api/board", &[("Authorization", auth)], None).await;
    let add = async |r: &Running, path: &str, title: &str| assert_eq!(raw(r.1, "POST", path, &[("X-Boardlings", "1"), ("Content-Type", "application/json")], Some(&json!({ "title": title }).to_string())).await.status, 201);
    let key = |exe: &Path, args: &[&str]| format!("Bearer {}", String::from_utf8(program(exe, &t.0, args).output().unwrap().stdout).unwrap().trim());
    let r = start_with(&old, &t.0, &[]);
    assert_eq!(raw(r.1, "GET", "/health", &[], None).await.json()["version"], "0.1.0");
    assert_eq!(raw(r.1, "POST", "/api/demo", &[("X-Boardlings", "1"), ("Content-Type", "application/json")], Some("{\"on\":false}")).await.status, 200);
    add(&r, "/api/cards", "From the old one").await;
    let builder = key(&old, &["key", "new", "builder"]);
    let before = board(&r, "").await.json()["cards"].clone();
    drop(r);

    let r = start(&t.0, &[]);
    let same = async |auth: &str| {
        let mut l = board(&r, auth).await.json()["cards"].clone();
        for c in l.as_array_mut().unwrap() {
            // What the first version did not have yet, and says nothing about these cards.
            for new in ["machine", "lostSince"] {
                assert_eq!(c.as_object_mut().unwrap().remove(new), Some(serde_json::Value::Null));
            }
        }
        l
    };
    assert_eq!(same("").await, before);
    assert_eq!(same(&builder).await, before);
    assert!(run(&t.0, &["space", "new", "Studio"]).0);
    let printer = key(exe(), &["key", "new", "printer", "--space", "studio"]);
    add(&r, "/api/cards?space=studio", "Only in the studio").await;
    drop(r);

    let r = start_with(&old, &t.0, &[]);
    assert_eq!(board(&r, "").await.json()["cards"], before, "the previous version still opens the folder");
    assert_eq!((board(&r, &builder).await.status, board(&r, &printer).await.status), (200, 401), "there, the key of the studio would open the main space");
    add(&r, "/api/cards", "Added meanwhile").await;
    drop(r);

    let r = start(&t.0, &[]);
    assert_eq!(titles(&board(&r, &builder).await.json()), ["From the old one", "Added meanwhile"]);
    assert_eq!(titles(&board(&r, &printer).await.json()), ["Only in the studio"]);
}

/// A version as it was published: `BOARDLINGS_030=<file> cargo test`. CI downloads them.
fn published(version: &str) -> Option<std::path::PathBuf> {
    let name = format!("BOARDLINGS_{}", version.replace('.', ""));
    let file = std::env::var_os(&name).map(std::path::PathBuf::from);
    if file.is_none() {
        eprintln!("skipped: {name} is not set");
    }
    file
}
#[tokio::test(flavor = "multi_thread")]
async fn the_fields_of_a_card_survive_the_previous_version() {
    fields_survive("0.3.0").await;
}
#[tokio::test(flavor = "multi_thread")]
async fn the_fields_of_a_card_survive_version_0_2_1() {
    fields_survive("0.2.1").await;
}
#[tokio::test(flavor = "multi_thread")]
async fn the_fields_of_a_card_survive_version_0_2_0() {
    fields_survive("0.2.0").await;
}
/// From that version to this one, back to it, and here again.
async fn fields_survive(version: &str) {
    let Some(old) = published(version) else { return };
    let t = Temp::new();
    let page = [("X-Boardlings", "1"), ("Content-Type", "application/json")];
    let ask = async |r: &Running, method: &str, path: &str, body: serde_json::Value| {
        let a = raw(r.1, method, path, &page, Some(&body.to_string())).await;
        assert!((200..300).contains(&a.status), "{method} {path}: {}", a.body);
        a.json()
    };
    let cards = async |r: &Running, space: &str| raw(r.1, "GET", &format!("/api/board?space={space}"), &[], None).await.json()["cards"].clone();
    let by = |all: &serde_json::Value, title: &str| all.as_array().unwrap().iter().find(|c| c["title"] == title).unwrap_or_else(|| panic!("{title}: {all}")).clone();

    let r = start_with(&old, &t.0, &[]);
    assert_eq!(raw(r.1, "GET", "/health", &[], None).await.json()["version"], version);
    assert!(program(&old, &t.0, &["space", "new", "Studio"]).output().unwrap().status.success());
    let key = format!("Bearer {}", String::from_utf8(program(&old, &t.0, &["key", "new", "builder"]).output().unwrap().stdout).unwrap().trim());
    for space in ["main", "studio"] {
        ask(&r, "POST", &format!("/api/demo?space={space}"), json!({ "on": false })).await;
        for column in ["you", "next", "waiting", "done"] {
            ask(&r, "POST", &format!("/api/cards?space={space}"), json!({ "title": format!("{space} {column}"), "note": "Kept", "column": column })).await;
        }
    }
    let agent = [("Authorization", key.as_str()), ("Content-Type", "application/json")];
    let mine = raw(r.1, "POST", "/api/cards", &agent, Some("{\"title\":\"By an agent\"}")).await.json();
    assert_eq!(raw(r.1, "POST", &format!("/api/cards/{}/work", mine["id"].as_str().unwrap()), &agent, Some("{\"step\":\"Reading\"}")).await.status, 200);
    let mut before = [cards(&r, "main").await, cards(&r, "studio").await];
    drop(r);
    if version.starts_with("0.2.") {
        // What came with 0.3.0, and says nothing about these cards.
        for c in before.iter_mut().flat_map(|l| l.as_array_mut().unwrap()) {
            (c["machine"], c["lostSince"]) = (json!(null), json!(null));
        }
    }

    // Here, the cards of before are the same, to the letter.
    let r = start(&t.0, &[]);
    assert_eq!([cards(&r, "main").await, cards(&r, "studio").await], before);
    ask(&r, "PATCH", "/api/rules", json!({ "owner": "Ana", "personTag": "needs-ana", "asks": ["deliver", { "name": "Budget" }] })).await;
    let all = json!({ "due": "2027-03-04", "nextStep": "Ask the printer", "assignee": "Rui", "tags": ["paper"], "brief": { "deliver": "A sign", "budget": "200" } });
    let full = |title: &str, more: serde_json::Value| {
        let mut c = all.clone();
        c.as_object_mut().unwrap().extend(more.as_object().cloned().unwrap());
        c["title"] = json!(title);
        c["for"] = json!("agent");
        c
    };
    ask(&r, "POST", "/api/cards", full("Full", json!({}))).await;
    ask(&r, "POST", "/api/cards", full("Waits", json!({ "waitingFor": "Bia" }))).await;
    ask(&r, "POST", "/api/cards", full("Only Ana", json!({ "assignee": "Ana", "tags": ["needs-ana"] }))).await;
    ask(&r, "POST", "/api/cards", json!({ "title": "Draft", "for": "agent" })).await;
    let mut ids = std::collections::HashMap::new();
    for title in ["Put away", "Put away and reopened", "Commented", "Deleted there", "Finished twice"] {
        let c = ask(&r, "POST", "/api/cards", json!({ "title": title, "column": "done", "proof": "Seen on the wall" })).await;
        let id = c["id"].as_str().unwrap().to_string();
        ask(&r, "POST", &format!("/api/cards/{id}/comments"), json!({ "text": format!("About {title}") })).await;
        if title.starts_with("Put") {
            ask(&r, "POST", &format!("/api/cards/{id}/archive"), json!({})).await;
        }
        ids.insert(title, id);
    }
    let new = cards(&r, "main").await;
    assert_eq!((by(&new, "Only Ana")["why"].as_str(), by(&new, "Draft")["missing"][0].as_str()), (Some("only_you"), Some("deliver")));
    drop(r);

    // There, the board opens and works. It does not know the new fields, so a draft looks like any other card.
    let r = start_with(&old, &t.0, &[]);
    let there = cards(&r, "main").await;
    assert_eq!(there.as_array().unwrap().len(), new.as_array().unwrap().len() + 2, "what was in the archive shows in Done");
    ask(&r, "PATCH", &format!("/api/cards/{}", ids["Put away and reopened"]), json!({ "column": "next" })).await;
    ask(&r, "PATCH", &format!("/api/cards/{}", ids["Commented"]), json!({ "note": "Edited there" })).await;
    for column in ["next", "done"] {
        ask(&r, "PATCH", &format!("/api/cards/{}", ids["Finished twice"]), json!({ "column": column })).await;
    }
    ask(&r, "DELETE", &format!("/api/cards/{}", ids["Deleted there"]), json!({})).await;
    for (title, column) in [("Full", "next"), ("Waits", "waiting"), ("Only Ana", "next"), ("Draft", "next")] {
        let c = by(&there, title);
        assert!(c["column"] == column && c.get("due").is_none() && c.get("brief").is_none(), "{c}");
    }
    let path = |title: &str| format!("/api/cards/{}", by(&there, title)["id"].as_str().unwrap());
    ask(&r, "PATCH", &path("Full"), json!({ "title": "Full, edited there", "column": "you" })).await;
    ask(&r, "PATCH", &path("Waits"), json!({ "column": "next" })).await;
    ask(&r, "POST", "/api/cards", json!({ "title": "Added there" })).await;
    drop(r);

    // And back: nothing was lost on the way.
    let r = start(&t.0, &[]);
    let now = cards(&r, "main").await;
    let c = by(&now, "Full, edited there");
    for (field, value) in all.as_object().unwrap() {
        assert_eq!((&c[field], &by(&now, "Waits")[field]), (value, value), "{field}");
    }
    assert_eq!((c["column"].as_str(), c["for"].as_str()), (Some("you"), Some("agent")));
    let c = by(&now, "Waits");
    assert!(c["column"] == "next" && c.get("waitingFor").is_none(), "it does not wait any more: {c}");
    for title in ["Only Ana", "Draft"] {
        assert_eq!(by(&now, title), by(&new, title));
    }
    assert_eq!(by(&now, "Added there")["column"], "next");
    let c = by(&now, "Commented");
    assert_eq!((c["comments"].as_i64(), c["proof"].as_str()), (Some(1), Some("Seen on the wall")));
    let said = raw(r.1, "GET", &format!("/api/cards/{}/comments", ids["Commented"]), &[], None).await.json();
    assert_eq!(said["comments"][0]["text"], "About Commented");
    let c = by(&now, "Finished twice");
    assert!(c["column"] == "done" && c.get("proof").is_none(), "the proof was of the first time: {c}");
    let c = by(&now, "Put away and reopened");
    assert!(c["column"] == "next" && c.get("proof").is_none() && c.get("archived").is_none(), "{c}");
    let kept = raw(r.1, "GET", "/api/archive", &[], None).await.json();
    assert_eq!((kept["total"].as_i64(), kept["cards"][0]["title"].as_str()), (Some(1), Some("Put away")));
    drop(r);
    // What was deleted there left nothing behind.
    let c = rusqlite::Connection::open(t.0.join(paths::DATABASE)).unwrap();
    for table in ["comments", "history"] {
        assert_eq!(c.query_row(&format!("SELECT count(*) FROM {table} WHERE card=?1"), [&ids["Deleted there"]], |r| r.get::<_, i64>(0)).unwrap(), 0, "{table}");
    }
    assert_eq!(c.query_row("SELECT count(*) FROM events WHERE instr(body,'About Deleted there')>0", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
    drop(c);
    let r = start(&t.0, &[]);
    assert_eq!(cards(&r, "studio").await, before[1]);
}

/// What a program answers to one same day of work, without a sign-in: every route of a card, the page, a key and MCP. What is new each time,
/// such as an id or an hour, becomes the place where it first showed. `since_0_5_0`: also what came with the doors and the tags left out.
async fn a_day_of_work(exe: &Path, since_0_5_0: bool) -> Vec<String> {
    let t = Temp::new();
    let r = start_with(exe, &t.0, &[]);
    assert!(program(exe, &t.0, &["space", "new", "Studio"]).output().unwrap().status.success());
    let key = |name: &str, space: &str| format!("Bearer {}", String::from_utf8(program(exe, &t.0, &["key", "new", name, "--space", space]).output().unwrap().stdout).unwrap().trim());
    let keys = [key("builder", "main"), key("printer", "studio")];
    let (page, builder, printer) = ("", keys[0].as_str(), keys[1].as_str());
    let mut told: Vec<String> = vec![];
    let mut ids: Vec<String> = vec![];
    let mut since = 0;
    let call = |name: &str, args: serde_json::Value| json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": name, "arguments": args } });
    // `{0}`: the first card that was made, and so on.
    let mut day = vec![
        (page, "POST", "/api/demo", json!({ "on": false })),
        (page, "POST", "/api/demo?space=studio", json!({ "on": false })),
        (page, "PATCH", "/api/rules", json!({ "owner": "Ana", "personTag": "needs-ana", "asks": ["deliver"], "proof": true })),
        (page, "GET", "/api/rules", json!(null)),
        (page, "POST", "/api/cards", json!({ "title": "Sign", "for": "agent", "brief": { "deliver": "A sign" }, "due": "2027-01-02" })),
        (page, "POST", "/api/cards", json!({ "title": "Lease", "assignee": "Ana", "tags": ["needs-ana"] })),
        (page, "POST", "/api/cards", json!({ "title": "Draft", "for": "agent" })),
        (page, "GET", "/api/queue", json!(null)),
        (builder, "GET", "/api/queue", json!(null)),
        (page, "POST", "/api/queue/take", json!({ "step": "x" })),
        (builder, "POST", "/api/queue/take", json!({ "step": "Reading" })),
        (page, "POST", "/api/cards/{0}/work", json!({ "step": "x" })),
        (page, "POST", "/api/cards/{0}/comments", json!({ "text": "Which size?" })),
        (builder, "POST", "/api/cards/{0}/comments", json!({ "text": "A3" })),
        (page, "GET", "/api/cards/{0}/comments", json!(null)),
        (builder, "DELETE", "/api/cards/{0}/comments/1", json!({})),
        (page, "DELETE", "/api/cards/{0}/comments/2", json!({})),
        (page, "DELETE", "/api/cards/{0}/comments/2", json!({})),
        (builder, "PATCH", "/api/cards/{1}", json!({ "column": "done", "proof": "x" })),
        (page, "PATCH", "/api/cards/{1}", json!({ "column": "done" })),
        (page, "PATCH", "/api/cards/{1}", json!({ "column": "done", "proof": "Signed" })),
        (page, "PATCH", "/api/cards/{2}", json!({ "note": "Later", "version": 99 })),
        (builder, "POST", "/mcp", call("card_read", json!({ "id": "{0}" }))),
        (builder, "POST", "/mcp", call("card_done", json!({ "id": "{0}", "proof": "https://example.com/sign" }))),
        (builder, "POST", "/mcp", json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" })),
        (page, "GET", "/api/cards/{0}/history", json!(null)),
        (builder, "GET", "/api/cards/{1}/history", json!(null)),
        (builder, "POST", "/api/cards/{0}/archive", json!({})),
        (page, "POST", "/api/cards/{2}/archive", json!({})),
        (page, "POST", "/api/cards/{0}/archive", json!({})),
        (page, "GET", "/api/archive?search=sign", json!(null)),
        (page, "DELETE", "/api/cards/{0}/archive", json!({})),
        (page, "POST", "/api/archive", json!({})),
        (builder, "POST", "/api/archive", json!({})),
        (builder, "GET", "/api/archive", json!(null)),
        (builder, "PATCH", "/api/rules", json!({ "proof": false })),
        (printer, "GET", "/api/board", json!(null)),
        (printer, "GET", "/api/cards/{0}/comments", json!(null)),
        (printer, "GET", "/api/archive?space=main", json!(null)),
        (page, "DELETE", "/api/cards/{1}", json!({})),
        (page, "GET", "/api/board", json!(null)),
        (page, "GET", "/api/board?space=all", json!(null)),
        (builder, "GET", "/api/board", json!(null)),
        (page, "GET", "/api/nothing", json!(null)),
    ];
    if since_0_5_0 {
        let more = [
            (page, "PATCH", "/api/rules", json!({ "hiddenTags": ["size-*", " Draft "] })),
            (page, "PATCH", "/api/rules", json!({ "hiddenTags": "x" })),
            (builder, "PATCH", "/api/rules", json!({ "hiddenTags": [] })),
            (page, "GET", "/api/doors", json!(null)),
            (page, "POST", "/api/doors", json!({ "name": "a b" })),
            (builder, "GET", "/api/doors", json!(null)),
            (page, "POST", "/door/errors", json!({ "title": "x" })),
        ];
        drop(day.splice(4..4, more));
    }
    for (who, method, path, body) in day {
        let fill = |text: String| ids.iter().enumerate().fold(text, |t, (n, id)| t.replace(&format!("{{{n}}}"), id));
        let (path, body) = (fill(path.into()), fill(body.to_string()));
        let mut head = vec![];
        if !who.is_empty() {
            head.push(("Authorization", who));
        }
        if method != "GET" {
            head.extend([("X-Boardlings", "1"), ("Content-Type", "application/json")]);
        }
        let a = raw(r.1, method, &path, &head, (method != "GET").then_some(body.as_str())).await;
        if (method, path.as_str(), a.status) == ("POST", "/api/cards", 201) {
            ids.push(a.json()["id"].as_str().unwrap().into());
        }
        told.push(format!("{method} {path} {}\n{}", a.status, a.body));
        // Whatever comes after new rules is news. What was before them is not told again.
        if (method, path.as_str(), a.status) == ("PATCH", "/api/rules", 200) {
            since = raw(r.1, "GET", "/api/board", &[], None).await.json()["seq"].as_i64().unwrap();
        }
    }
    // These came after 0.4.0: nothing was left out by any door, and no tag is out of the cards.
    if !since_0_5_0 {
        for told in &mut told {
            *told = told.replace(",\"leftOut\":[]", "").replace("\"leftOut\":[],", "").replace("\"leftOut\":{\"main\":[],\"studio\":[]},", "");
            *told = told.replace(",\"hiddenTags\":[]", "").replace("\"hiddenTags\":[],", "");
        }
    }
    // And what an open page heard of all that.
    let mut l = Live::open(r.1, &format!("/api/live?since={since}"), "").await;
    told.extend(l.until("\"removed\"").await.lines().filter(|l| l.starts_with("data:")).map(String::from));
    let all = told.join("\n--\n");
    let hours: std::collections::BTreeSet<String> = all.split('"').filter(|w| boardlings::util::seconds_of(w).is_some() && w.len() > 10).map(String::from).collect();
    let all = ids.iter().enumerate().fold(all, |t, (n, id)| t.replace(id.as_str(), &format!("<card {n}>")));
    // One event may come in the same instant as another in one of the runs, so an hour is only an hour.
    let all = hours.iter().fold(all, |t, h| t.replace(h.as_str(), "<hour>"));
    // The numbers of a space where nothing has happened yet start at the clock.
    let clocks: std::collections::BTreeSet<String> = all.split(|c: char| !c.is_ascii_digit()).filter(|n| n.len() == 13).map(String::from).collect();
    let all = clocks.iter().fold(all, |t, n| t.replace(n.as_str(), "<clock>"));
    all.lines().map(String::from).collect()
}
/// Whoever does not set up a sign-in gets the same answers as from the version before, to the letter.
#[tokio::test(flavor = "multi_thread")]
async fn without_a_sign_in_the_answers_are_those_of_the_published_versions() {
    for (version, since_0_5_0) in [("0.4.0", false), ("0.5.0", true)] {
        same_answers(version, since_0_5_0).await;
    }
}
async fn same_answers(version: &str, since_0_5_0: bool) {
    let Some(old) = published(version) else { return };
    let (before, now) = (a_day_of_work(&old, since_0_5_0).await, a_day_of_work(exe(), since_0_5_0).await);
    let other: Vec<_> = before.iter().zip(&now).filter(|(a, b)| a != b).map(|(a, b)| format!("- {a}\n+ {b}")).collect();
    assert!(other.is_empty() && before.len() == now.len(), "{}", other.join("\n"));
    assert!(before.len() > 80 && before.iter().any(|l| l.contains("Which size?")) && before.iter().any(|l| l.contains("size-*")) == since_0_5_0, "{before:#?}");
    eprintln!("the answers are those of {version}");
}

/// A folder of a published version comes here, people work on it with accounts, it goes back there, and comes here again.
#[tokio::test(flavor = "multi_thread")]
async fn a_folder_of_the_published_versions_with_people_goes_there_and_back() {
    for version in ["0.4.0", "0.5.0"] {
        people_go_and_come_back(version).await;
    }
}
async fn people_go_and_come_back(version: &str) {
    let Some(old) = published(version) else { return };
    // Version 0.4.0 does not know the list of the tags left out, so there it is as if it were empty.
    let knows_tags = version != "0.4.0";
    let t = Temp::new();
    let page = [("X-Boardlings", "1"), ("Content-Type", "application/json")];
    let ask = async |r: &Running, method: &str, path: &str, body: serde_json::Value| {
        let a = raw(r.1, method, path, &page, Some(&body.to_string())).await;
        assert!((200..300).contains(&a.status), "{method} {path}: {}", a.body);
        a.json()
    };
    let read = async |r: &Running, path: &str| raw(r.1, "GET", path, &[], None).await.json();
    // Everything that there is about the cards of both spaces.
    let everything = async |r: &Running| {
        let mut all = vec![];
        for space in ["main", "studio"] {
            let (b, a) = (read(r, &format!("/api/board?space={space}")).await, read(r, &format!("/api/archive?space={space}")).await);
            for c in b["cards"].as_array().unwrap().iter().chain(a["cards"].as_array().unwrap()) {
                let id = c["id"].as_str().unwrap();
                all.push(json!([space, c, read(r, &format!("/api/cards/{id}/comments?space={space}")).await, read(r, &format!("/api/cards/{id}/history?space={space}")).await]));
            }
            let mut rules = b["rules"].clone();
            if rules.get("hiddenTags").is_none() {
                rules["hiddenTags"] = json!([]);
            }
            all.push(json!([space, rules, a["total"]]));
        }
        all
    };
    let r = start_with(&old, &t.0, &[]);
    assert_eq!(raw(r.1, "GET", "/health", &[], None).await.json()["version"], version);
    assert!(run_with(&old, &t.0, &["space", "new", "Studio"]).0);
    if knows_tags {
        ask(&r, "PATCH", "/api/rules", json!({ "hiddenTags": ["paper"] })).await;
    }
    for space in ["main", "studio"] {
        ask(&r, "POST", &format!("/api/demo?space={space}"), json!({ "on": false })).await;
        ask(&r, "PATCH", &format!("/api/rules?space={space}"), json!({ "owner": "Bo", "personTag": "needs-bo", "proof": true })).await;
        for (title, column) in [("Kept", "next"), ("Put away", "done")] {
            let c = ask(
                &r,
                "POST",
                &format!("/api/cards?space={space}"),
                json!({ "title": format!("{title} in {space}"), "column": column, "proof": if column == "done" { json!("Seen") } else { json!(null) }, "assignee": "Bo", "tags": ["needs-bo"] }),
            )
            .await;
            let path = format!("/api/cards/{}", c["id"].as_str().unwrap());
            ask(&r, "POST", &format!("{path}/comments?space={space}"), json!({ "text": format!("About {space}") })).await;
            if column == "done" {
                ask(&r, "POST", &format!("{path}/archive?space={space}"), json!({})).await;
            }
        }
    }
    let before = everything(&r).await;
    assert_eq!(before.len(), 6);
    // The lists of tags of the two spaces.
    let left_out = |all: &[serde_json::Value]| all.iter().filter(|x| x[1]["hiddenTags"].is_array()).map(|x| x[1]["hiddenTags"].clone()).collect::<Vec<_>>();
    let mains = if knows_tags { json!(["paper"]) } else { json!([]) };
    assert_eq!(left_out(&before), [mains.clone(), json!([])]);
    drop(r);

    // Here without a sign-in, and there again: the same, to the letter.
    let r = start(&t.0, &[]);
    assert_eq!(everything(&r).await, before);
    drop(r);
    // Now two people work on it, each with an account.
    assert!(run(&t.0, &["people", "owner", "ana@example.com"]).0 && run(&t.0, &["people", "add", "bo@example.com", "--space", "studio"]).0);
    let access = boardlings::access::Access::open(Some(&t.0.join(paths::DATABASE))).unwrap();
    let (ana, bo) = (open_session(&access, "ana@example.com"), open_session(&access, "bo@example.com"));
    let with_accounts = || launch(program(exe(), &t.0, &["--public-url", "https://board.example", "--sign-in", "http://127.0.0.1:9/accounts", "--client-id", "board", "--no-open"]).env("BOARDLINGS_CLIENT_SECRET", "made-up"));
    let sent = async |r: &Running, who: &str, method: &str, path: &str, body: serde_json::Value| {
        let cookie = format!("__Host-boardlings_session={who}");
        raw(r.1, method, path, &[&[("Host", "board.example"), ("Cookie", cookie.as_str())], &page[..]].concat(), Some(&body.to_string())).await
    };
    let r = with_accounts();
    let made = sent(&r, &bo, "POST", "/api/cards?space=studio", json!({ "title": "By Bo", "column": "done", "proof": "Seen by Bo" })).await.json();
    let path = format!("/api/cards/{}", made["id"].as_str().unwrap());
    for (who, method, path, body) in [
        (&bo, "POST", format!("{path}/comments?space=studio"), json!({ "text": "Bo was here" })),
        (&ana, "POST", format!("{path}/comments?space=studio"), json!({ "text": "Ana was here" })),
        (&bo, "POST", format!("{path}/archive?space=studio"), json!({})),
    ] {
        assert!((200..300).contains(&sent(&r, who, method, &path, body).await.status), "{method} {path}");
    }
    for (who, tag, status) in [(&ana, "size-*", 200), (&bo, "x", 403)] {
        assert_eq!(sent(&r, who, "PATCH", "/api/rules?space=studio", json!({ "hiddenTags": [tag] })).await.status, status);
    }
    let seen = [sent(&r, &ana, "GET", &format!("{path}/comments?space=studio"), json!({})).await.json(), sent(&r, &bo, "GET", &format!("{path}/history?space=studio"), json!({})).await.json()];
    drop(r);

    // There, everything opens, works, and nothing is mixed. Everybody is the person: it knows no other.
    let r = start_with(&old, &t.0, &[]);
    let there = everything(&r).await;
    assert_eq!(there.len(), before.len() + 1);
    assert_eq!(left_out(&there), [mains.clone(), if knows_tags { json!(["size-*"]) } else { json!([]) }]);
    for one in before.iter().filter(|x| x[1]["id"].is_string()) {
        assert!(there.contains(one), "{one}");
    }
    let said = read(&r, &format!("{path}/comments?space=studio")).await;
    assert_eq!(said["comments"].as_array().unwrap().iter().map(|c| json!([c["text"], c["who"]["kind"]])).collect::<Vec<_>>(), [json!(["Bo was here", "you"]), json!(["Ana was here", "you"])]);
    drop(r);
    let r = start_with(&old, &t.0, &[]);
    // Put away once more there, by somebody whom that version does not name.
    for method in ["DELETE", "POST"] {
        ask(&r, method, &format!("{path}/archive?space=studio"), json!({})).await;
    }
    let there = everything(&r).await;
    drop(r);
    let locked = start_with(&old, &t.0, &["--public-url", "https://board.example"]);
    assert_eq!(sent(&locked, &bo, "GET", "/api/board", json!({})).await.status, 401, "there, nobody enters with a session of here");
    drop(locked);

    // And here again.
    let r = with_accounts();
    assert_eq!(sent(&r, &ana, "GET", &format!("{path}/comments?space=studio"), json!({})).await.json(), seen[0]);
    assert_eq!(seen[0]["comments"].as_array().unwrap().iter().map(|c| c["who"].clone()).collect::<Vec<_>>(), [json!({ "kind": "person", "name": "bo", "role": "guest" }), json!({ "kind": "you" })]);
    let story = sent(&r, &bo, "GET", &format!("{path}/history?space=studio"), json!({})).await.json()["history"].as_array().unwrap().clone();
    let (own, theirs) = story.split_at(seen[1]["history"].as_array().unwrap().len());
    assert_eq!(json!(own), seen[1]["history"]);
    assert_eq!(theirs.iter().map(|l| l["who"].clone()).collect::<Vec<_>>(), [json!({ "kind": "person" }), json!({ "kind": "person" })]);
    let away = sent(&r, &ana, "GET", "/api/archive?space=studio&search=by", json!({})).await.json()["cards"][0].clone();
    let bo_did = json!({ "kind": "person", "name": "bo", "role": "guest" });
    assert_eq!((&away["madeBy"], &away["provedBy"], away.get("archivedBy")), (&bo_did, &bo_did, None), "Bo does not get the blame for what was done there: {away}");
    drop(r);
    let r = start(&t.0, &[]);
    let mut last = everything(&r).await;
    assert_eq!(left_out(&last), [mains, json!(["size-*"])], "what an owner left out came back");
    // Past that list, what version 0.4.0 showed is what there is.
    for (one, other) in last.iter_mut().zip(&there).filter(|(one, _)| one[1]["hiddenTags"].is_array()) {
        one[1]["hiddenTags"] = other[1]["hiddenTags"].clone();
    }
    assert_eq!(last, there);
    // CI looks for this line: a test that was skipped passes too.
    eprintln!("the people went to {version} and came back");
}

/// The published program puts every conversation in the main space. Back in the new version, nobody there sees those of the others.
#[tokio::test(flavor = "multi_thread")]
async fn conversations_that_the_first_version_mixed_are_apart_again() {
    let Some(old) = std::env::var_os("BOARDLINGS_OLD").map(std::path::PathBuf::from) else { return eprintln!("skipped: BOARDLINGS_OLD is not set") };
    let t = Temp::new();
    let f = t3_code().await;
    f.set(|f| f.threads = vec![thread("plants", "running", json!({})), thread("poster", "running", json!({ "projectId": "p2", "title": "Autumn poster" }))]);
    let start = |exe: &Path| launch(program(exe, &t.0, &["--no-open"]).env("BOARDLINGS_T3_ORIGIN", format!("http://127.0.0.1:{}", f.port)));
    let page = [("X-Boardlings", "1"), ("Content-Type", "application/json")];
    let until = async |r: &Running, what: &str, ok: &dyn Fn(&serde_json::Value) -> bool| {
        for _ in 0..200 {
            let b = raw(r.1, "GET", "/api/board", &[], None).await.json();
            if ok(&b) {
                return b;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        panic!("never happened: {what}");
    };
    let r = start(exe());
    let url = raw(r.1, "POST", "/api/t3/connect", &page, Some("{}")).await.json()["url"].as_str().unwrap().to_string();
    assert_eq!(raw(r.1, "GET", &f.approve(&url), &[], None).await.status, 200);
    until(&r, "both", &|b| !find(b, "t3-poster").is_null() && !find(b, "t3-plants").is_null()).await;
    assert!(run(&t.0, &["space", "new", "Studio"]).0);
    assert_eq!(raw(r.1, "POST", "/api/t3/projects", &page, Some("{\"id\":\"p2\",\"space\":\"studio\"}")).await.status, 200);
    let key = String::from_utf8(program(exe(), &t.0, &["key", "new", "watcher", "--with-t3"]).output().unwrap().stdout).unwrap();
    let auth = format!("Bearer {}", key.trim());
    assert!(!raw(r.1, "GET", "/api/board", &[("Authorization", &auth)], None).await.body.contains("Autumn poster"));
    drop(r);
    let r = start(&old);
    until(&r, "mixed", &|b| !find(b, "t3-poster").is_null()).await;
    drop(r);
    f.set(|f| f.down = true);
    let r = start(exe());
    let b = raw(r.1, "GET", "/api/board", &[("Authorization", &auth)], None).await;
    assert!(b.status == 200 && !b.body.contains("Autumn poster") && !b.body.contains("t3-poster"), "{}", b.body);
}

/// Needs version 0.2.0 as it was published: `BOARDLINGS_020=<file> cargo test`. CI downloads it.
/// It knows one machine only. The rules of the others mean nothing to it, and it must not mistake them for its own.
#[tokio::test(flavor = "multi_thread")]
async fn a_folder_goes_to_several_machines_and_back() {
    let Some(old) = published("0.2.0") else { return };
    let t = Temp::new();
    let f = t3_code().await;
    let one = |id: &str, title: &str, project: &str| thread(id, "running", json!({ "projectId": project, "title": title }));
    f.set(|f| f.threads = vec![one("a", "Near plants", "p1"), one("b", "Near poster", "p2")]);
    let start = |exe: &Path| launch(program(exe, &t.0, &["--no-open"]).env("BOARDLINGS_T3_ORIGIN", format!("http://127.0.0.1:{}", f.port)));
    let page = [("X-Boardlings", "1"), ("Content-Type", "application/json")];
    let post = async |r: &Running, path: &str, body: serde_json::Value| raw(r.1, "POST", path, &page, Some(&body.to_string())).await;
    let places = |b: &serde_json::Value| {
        let mut l: Vec<String> = b["cards"].as_array().unwrap().iter().map(|c| format!("{}>{}", c["title"].as_str().unwrap(), c["space"].as_str().unwrap())).collect();
        l.sort();
        l
    };
    let until = async |r: &Running, want: &[&str]| {
        let mut seen = vec![];
        for _ in 0..300 {
            let b = raw(r.1, "GET", "/api/board?space=all", &[], None).await.json();
            seen = places(&b);
            // Not only what is there, but what a program that just read T3 Code says is there.
            if seen == want && b["t3"]["state"] == "connected" {
                return b;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        panic!("wanted {want:?}, got {seen:?}");
    };
    let r = start(&old);
    assert_eq!(raw(r.1, "GET", "/health", &[], None).await.json()["version"], "0.2.0");
    assert_eq!(post(&r, "/api/demo", json!({ "on": false })).await.status, 200);
    let url = post(&r, "/api/t3/connect", json!({})).await.json()["url"].as_str().unwrap().to_string();
    assert_eq!(raw(r.1, "GET", &f.approve(&url), &[], None).await.status, 200);
    until(&r, &["Near plants>main", "Near poster>main"]).await;
    assert!(run_with(&old, &t.0, &["space", "new", "Studio"]).0 && run_with(&old, &t.0, &["space", "new", "Kitchen"]).0);
    assert_eq!(post(&r, "/api/t3/projects", json!({ "id": "p2", "space": "studio" })).await.status, 200);
    assert_eq!(post(&r, "/api/cards", json!({ "title": "Mine" })).await.status, 201);
    assert_eq!(post(&r, "/api/cards?space=studio", json!({ "title": "Mine too" })).await.status, 201);
    let before = until(&r, &["Mine too>studio", "Mine>main", "Near plants>main", "Near poster>studio"]).await;
    let watcher = format!("Bearer {}", String::from_utf8(program(&old, &t.0, &["key", "new", "watcher", "--with-t3"]).output().unwrap().stdout).unwrap().trim());
    drop(r);

    // The same ids on the other machine, in other spaces.
    let far = |l: Vec<serde_json::Value>| Far { threads: l, projects: vec![json!({ "id": "p1", "title": "attic-lamp" }), json!({ "id": "p2", "title": "attic-roof" })], ..Default::default() };
    f.far("m-attic", "Attic", far(vec![one("a", "Attic lamp", "p1"), one("b", "Attic roof", "p2")]));
    let r = start(exe());
    let now = until(&r, &["Attic lamp>main", "Attic roof>main", "Mine too>studio", "Mine>main", "Near plants>main", "Near poster>studio"]).await;
    for c in before["cards"].as_array().unwrap() {
        let n = find(&now, c["id"].as_str().unwrap());
        for k in ["title", "space", "source", "createdAt", "project"] {
            assert_eq!(n[k], c[k], "{k}");
        }
    }
    let mut ready = json!({});
    for _ in 0..100 {
        ready = raw(r.1, "GET", "/api/t3/projects", &[], None).await.json();
        if ready["projects"].as_array().unwrap().len() == 4 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    for (name, space) in [("attic-lamp", "studio"), ("attic-roof", "kitchen")] {
        let id = ready["projects"].as_array().unwrap().iter().find(|p| p["name"] == name).unwrap()["id"].clone();
        assert_eq!(post(&r, "/api/t3/projects", json!({ "id": id, "space": space })).await.status, 200);
    }
    let apart = ["Attic lamp>studio", "Attic roof>kitchen", "Mine too>studio", "Mine>main", "Near plants>main", "Near poster>studio"];
    until(&r, &apart).await;
    drop(r);

    // Back in 0.2.0. It never shows a conversation outside its space, not even before it hears from T3 Code.
    f.set(|f| f.down = true);
    let r = start(&old);
    let look = async |r: &Running| (raw(r.1, "GET", "/api/board", &[("Authorization", &watcher)], None).await.body, places(&raw(r.1, "GET", "/api/board?space=all", &[], None).await.json()));
    for down in [true, false] {
        f.set(|f| f.down = down);
        for _ in 0..if down { 10 } else { 60 } {
            let (main, all) = look(&r).await;
            assert!(main.contains("Near plants") && !["Attic", "attic", "Near poster", "m-attic"].iter().any(|w| main.contains(w)), "{main}");
            assert!(all.iter().all(|c| apart.contains(&c.as_str())), "{all:?}");
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
    }
    until(&r, &["Mine too>studio", "Mine>main", "Near plants>main", "Near poster>studio"]).await;
    assert_eq!(post(&r, "/api/cards?space=kitchen", json!({ "title": "Added meanwhile" })).await.status, 201);
    // A rule changed there, and a space deleted there, count here too.
    assert_eq!(post(&r, "/api/t3/projects", json!({ "id": "p2", "space": "main" })).await.status, 200);
    drop(r);
    let r = start(exe());
    until(&r, &["Added meanwhile>kitchen", "Attic lamp>studio", "Attic roof>kitchen", "Mine too>studio", "Mine>main", "Near plants>main", "Near poster>main"]).await;
    drop(r);
    let mut c = program(&old, &t.0, &["space", "delete", "kitchen"]).stdin(Stdio::piped()).spawn().unwrap();
    std::io::Write::write_all(&mut c.stdin.take().unwrap(), b"kitchen\n").unwrap();
    assert!(c.wait().unwrap().success());
    let r = start(exe());
    until(&r, &["Attic lamp>studio", "Attic roof>main", "Mine too>studio", "Mine>main", "Near plants>main", "Near poster>main"]).await;
}

/// Version 0.3.0 already knows the machines. What it stored of them, the space of each project and what is written here on the
/// cards of the board all stay, whichever of the two has the folder.
#[tokio::test(flavor = "multi_thread")]
async fn the_machines_of_version_0_3_0_stay_on_the_way_here_and_back() {
    let Some(old) = published("0.3.0") else { return };
    let t = Temp::new();
    let f = t3_code().await;
    let one = |id: &str, title: &str, project: &str| thread(id, "running", json!({ "projectId": project, "title": title }));
    let ended = thread("z", "completed", json!({ "projectId": "p1", "title": "Near vase" })); // done to that version, at rest here
    f.set(|f| f.threads = vec![one("a", "Near plants", "p1"), ended]);
    let projects = vec![json!({ "id": "p1", "title": "attic-lamp" }), json!({ "id": "p2", "title": "attic-roof" })];
    f.far("m-attic", "Attic", Far { threads: vec![one("a", "Attic lamp", "p1"), one("b", "Attic roof", "p2")], projects, ..Default::default() });
    let start = |exe: &Path| launch(program(exe, &t.0, &["--no-open"]).env("BOARDLINGS_T3_ORIGIN", format!("http://127.0.0.1:{}", f.port)));
    let page = [("X-Boardlings", "1"), ("Content-Type", "application/json")];
    let ask = async |r: &Running, method: &str, path: &str, body: serde_json::Value| {
        let a = raw(r.1, method, path, &page, Some(&body.to_string())).await;
        assert!((200..300).contains(&a.status), "{method} {path}: {}", a.body);
        a.json()
    };
    let all = async |r: &Running| raw(r.1, "GET", "/api/board?space=all", &[], None).await.json();
    // Only what does not move with the clock.
    let mirrors = |b: &serde_json::Value| {
        let keep = ["id", "title", "space", "machine", "project", "source", "readOnly", "createdAt", "link"];
        let mut l: Vec<String> = b["cards"].as_array().unwrap().iter().filter(|c| c["source"] == "t3").map(|c| keep.map(|k| c[k].to_string()).join(" ")).collect();
        l.sort();
        l
    };
    let until = async |r: &Running, what: &str, ok: &dyn Fn(&serde_json::Value) -> bool| {
        let mut b = json!(null);
        for _ in 0..300 {
            b = all(r).await;
            if ok(&b) {
                return b;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        panic!("never happened: {what}\n{b:#}");
    };
    let r = start(&old);
    assert_eq!(raw(r.1, "GET", "/health", &[], None).await.json()["version"], "0.3.0");
    ask(&r, "POST", "/api/demo", json!({ "on": false })).await;
    assert!(run_with(&old, &t.0, &["space", "new", "Studio"]).0);
    let url = ask(&r, "POST", "/api/t3/connect", json!({})).await["url"].as_str().unwrap().to_string();
    assert_eq!(raw(r.1, "GET", &f.approve(&url), &[], None).await.status, 200);
    until(&r, "the names of the projects", &|b| b["cards"].as_array().unwrap().iter().filter(|c| c["project"].is_string()).count() == 4).await;
    let projects = ask(&r, "GET", "/api/t3/projects", json!({})).await;
    let roof = projects["projects"].as_array().unwrap().iter().find(|p| p["name"] == "attic-roof").unwrap()["id"].clone();
    ask(&r, "POST", "/api/t3/projects", json!({ "id": roof, "space": "studio" })).await;
    let before = mirrors(&until(&r, "the roof in the studio", &|b| b["cards"].as_array().unwrap().iter().any(|c| c["title"] == "Attic roof" && c["space"] == "studio")).await);
    drop(r);

    // Here, before T3 Code says anything, and after it does.
    f.set(|f| f.down = true);
    let r = start(exe());
    assert_eq!(mirrors(&all(&r).await), before, "as they were stored");
    f.set(|f| f.down = false);
    let rests = |b: &serde_json::Value| b["cards"].as_array().unwrap().iter().filter(|c| c["resting"] == true).map(|c| c["title"].as_str().unwrap().to_string()).collect::<Vec<_>>() == ["Near vase"];
    until(&r, "connected, with one at rest", &|b| b["t3"]["state"] == "connected" && mirrors(b) == before && rests(b)).await;
    ask(&r, "PATCH", "/api/rules?space=studio", json!({ "owner": "Ana", "personTag": "needs-ana", "proof": true })).await;
    let mine = ask(&r, "POST", "/api/cards?space=studio", json!({ "title": "Sign", "for": "agent", "brief": { "deliver": "x" }, "tags": ["needs-ana"], "assignee": "Ana" })).await;
    let done = ask(&r, "POST", "/api/cards?space=studio", json!({ "title": "Painted", "column": "done", "proof": "Seen" })).await;
    ask(&r, "POST", &format!("/api/cards/{}/archive?space=studio", done["id"].as_str().unwrap()), json!({})).await;
    assert_eq!((&mine["why"], &mine["column"]), (&json!("only_you"), &json!("you")));
    let own = |b: &serde_json::Value| find(b, mine["id"].as_str().unwrap()).clone();
    let written = own(&all(&r).await);
    drop(r);

    let r = start(&old);
    let there = until(&r, "connected there", &|b| b["t3"]["state"] == "connected" && mirrors(b) == before).await;
    assert_eq!(own(&there)["title"], "Sign");
    ask(&r, "POST", "/api/cards", json!({ "title": "Added there" })).await;
    drop(r);
    let r = start(exe());
    let now = until(&r, "connected again", &|b| b["t3"]["state"] == "connected" && mirrors(b) == before && rests(b)).await;
    assert_eq!(own(&now), written, "nothing of it was lost");
    assert!(now["cards"].as_array().unwrap().iter().any(|c| c["title"] == "Added there"));
    let kept = ask(&r, "GET", "/api/archive?space=studio", json!({})).await;
    assert_eq!((kept["total"].as_i64(), kept["cards"][0]["proof"].as_str()), (Some(1), Some("Seen")));
}

/// Conversations at rest, in the published program and back: nobody loses a card, and here they are at rest again.
#[tokio::test(flavor = "multi_thread")]
async fn conversations_at_rest_go_to_the_published_version_and_back() {
    let Some(old) = std::env::var_os("BOARDLINGS_OLD").map(std::path::PathBuf::from) else { return eprintln!("skipped: BOARDLINGS_OLD is not set") };
    let t = Temp::new();
    let f = t3_code().await;
    f.set(|f| {
        f.threads = vec![
            thread("today", "completed", json!({})),
            thread("lastweek", "completed", json!({ "updatedAt": util::iso(util::now_s() - 7 * 86400) })),
            thread("settled", "completed", json!({ "settled": true, "settledAt": util::iso(util::now_s() - 60) })),
        ]
    });
    let start = |exe: &Path| launch(program(exe, &t.0, &["--no-open"]).env("BOARDLINGS_T3_ORIGIN", format!("http://127.0.0.1:{}", f.port)));
    let page = [("X-Boardlings", "1"), ("Content-Type", "application/json")];
    let until = async |r: &Running, what: &str, ok: &dyn Fn(&serde_json::Value) -> bool| {
        for _ in 0..200 {
            let b = raw(r.1, "GET", "/api/board", &[], None).await.json();
            if ok(&b) {
                return b;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        panic!("never happened: {what}");
    };
    let at_rest = |b: &serde_json::Value| {
        let mut ids: Vec<String> = b["cards"].as_array().unwrap().iter().filter(|c| c["resting"] == true).map(|c| c["id"].as_str().unwrap().into()).collect();
        ids.sort();
        ids
    };
    let both = ["t3-lastweek", "t3-today"];
    let r = start(exe());
    let url = raw(r.1, "POST", "/api/t3/connect", &page, Some("{}")).await.json()["url"].as_str().unwrap().to_string();
    assert_eq!(raw(r.1, "GET", &f.approve(&url), &[], None).await.status, 200);
    until(&r, "two at rest", &|b| at_rest(b) == both).await;
    assert_eq!(raw(r.1, "POST", "/api/cards", &page, Some("{\"title\":\"Mine\",\"column\":\"done\"}")).await.status, 201);
    drop(r);

    // With T3 Code closed the published version has only what is stored: every card, in the column it always used.
    f.set(|f| f.down = true);
    let r = start(&old);
    let b = raw(r.1, "GET", "/api/board", &[], None).await.json();
    assert_eq!(titles(&b), ["Thread today", "Thread lastweek", "Thread settled", "Mine"]);
    assert!(b["cards"].as_array().unwrap().iter().all(|c| c["column"] == "done"));
    // Then it follows its own rule of one day.
    f.set(|f| f.down = false);
    until(&r, "its own rule", &|b| b["t3"]["state"] == "connected" && titles(b) == ["Thread today", "Thread settled", "Mine"]).await;
    drop(r);

    let r = start(exe());
    let b = until(&r, "at rest again", &|b| at_rest(b) == both).await;
    assert!(titles(&b).contains(&"Mine".to_string()) && find(&b, "t3-settled").get("resting").is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_example_saves_nothing() {
    let t = Temp::new();
    let d = t.0.join("data");
    let r = start(&d, &["demo"]);
    let b = raw(r.1, "GET", "/api/board", &[], None).await.json();
    assert_eq!((b["demo"].as_bool(), b["cards"].as_array().unwrap().len()), (Some(true), 10));
    let write = [("X-Boardlings", "1")];
    assert_eq!(raw(r.1, "POST", "/api/t3/connect", &write, None).await.json()["error"], "example_only");
    // A door works here too, until the program ends.
    let page = [("X-Boardlings", "1"), ("Content-Type", "application/json")];
    let made = raw(r.1, "POST", "/api/doors", &page, Some("{\"name\":\"shop\",\"perHour\":2}")).await.json();
    let door = format!("Bearer {}", made["password"].as_str().unwrap());
    let knock = async || raw(r.1, "POST", "/door/errors", &[("Authorization", &door), ("Content-Type", "application/json")], Some("{\"fingerprint\":\"a\",\"title\":\"It broke\"}")).await.status;
    assert_eq!((knock().await, knock().await, knock().await), (202, 202, 429));
    let b = raw(r.1, "GET", "/api/board", &[], None).await.json();
    let card = b["cards"].as_array().unwrap().iter().find(|c| c["title"] == "It broke").unwrap();
    assert_eq!((&card["door"]["times"], &b["leftOut"][0]["count"]), (&json!(2), &json!(1)));
    assert_eq!(raw(r.1, "DELETE", "/api/doors/shop", &page, Some("{}")).await.status, 200);
    assert_eq!(knock().await, 401);
    assert!(!d.exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn another_address_brings_the_access_key() {
    let t = Temp::new();
    let key = |r: &Running| r.2.iter().find_map(|l| l.strip_prefix("Access key (shown only now): ")).map(String::from);
    let enter = async |port: u16, key: &str| raw(port, "POST", "/enter", &[("X-Boardlings", "1"), ("Content-Type", "application/json")], Some(&json!({ "key": key }).to_string())).await.status;
    // A port of its own: the other tests start boards at the same time.
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port().to_string();
    let r = start(&t.0, &["--host", "0.0.0.0", "--port", &port]);
    let first = key(&r).unwrap();
    let other = Temp::new();
    let mut second = Running(program(exe(), &other.0, &["--no-open", "--port", &port]).spawn().unwrap(), 0, vec![]);
    let t0 = std::time::Instant::now();
    let ended = loop {
        match second.0.try_wait().unwrap() {
            Some(status) => break Some(status.success()),
            None if t0.elapsed() > std::time::Duration::from_secs(5) => break None,
            None => std::thread::sleep(std::time::Duration::from_millis(20)),
        }
    };
    assert_eq!(ended, Some(false), "two boards on one port");
    assert_eq!(raw(r.1, "GET", "/api/board", &[], None).await.status, 401);
    assert_eq!(enter(r.1, &first).await, 200);
    drop(r);
    let r = start(&t.0, &["--host", "0.0.0.0", "--port", &port]);
    assert!(key(&r).is_none(), "shown only once");
    assert_eq!(enter(r.1, &first).await, 200);
    drop(r);
    let r = start(&t.0, &["--host", "0.0.0.0", "--port", &port, "--new-access-key"]);
    assert_eq!((enter(r.1, &first).await, enter(r.1, &key(&r).unwrap()).await), (401, 200));
    let last = key(&r).unwrap();
    for (option, ok) in [(&["--host", "0.0.0.0"][..], true), (&["--require-key"], true), (&["--host", "127.0.0.1"], false)] {
        assert_eq!(run(&t.0, &[option, &["--no-open"]].concat()).0, ok, "{option:?}: what it already does is not an error");
    }
    drop(r);
    assert!(key(&start(&t.0, &["--host", "localhost"])).is_none(), "loopback needs no key");
    // A leaked key is replaced even by a board that does not ask for it.
    let r = start(&t.0, &["--new-access-key"]);
    let new = key(&r).unwrap();
    assert!(r.2.iter().any(|l| l.contains("does not ask for a key")), "{:?}", r.2);
    drop(r);
    let r = start(&t.0, &["--require-key"]);
    assert_eq!((enter(r.1, &last).await, enter(r.1, &new).await), (401, 200));
    assert!(!run(&t.0, &["demo", "--no-open", "--new-access-key"]).0, "the example has no key to replace");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_shared_computer_can_ask_for_the_key() {
    let t = Temp::new();
    let r = start(&t.0, &["--require-key"]);
    let key = r.2.iter().find_map(|l| l.strip_prefix("Access key (shown only now): ")).unwrap();
    assert_eq!(raw(r.1, "GET", "/api/board", &[], None).await.status, 401);
    let page = [("X-Boardlings", "1"), ("Content-Type", "application/json")];
    let answer = raw(r.1, "POST", "/enter", &page, Some(&json!({ "key": key }).to_string())).await;
    let session = answer.header("set-cookie").unwrap().split(';').next().unwrap().to_string();
    assert_eq!(raw(r.1, "GET", "/api/board", &[("Cookie", &session)], None).await.status, 200);
    assert!(!r.2.iter().any(|l| l.contains("Other devices") || l.contains("not encrypted")), "{:?}", r.2);
}

#[test]
fn uninstalls_only_what_is_ours() {
    let t = Temp::new();
    let (bin, data) = (t.0.join("bin"), t.0.join("data"));
    std::fs::create_dir_all(&bin).unwrap();
    let copy = bin.join(exe().file_name().unwrap());
    let go = |args: &[&str]| {
        std::fs::copy(exe(), &copy).unwrap();
        let o = output_of_copy(&mut program(&copy, &data, args));
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        String::from_utf8(o.stdout).unwrap()
    };
    assert!(run(&data, &["key", "new", "builder"]).0);
    let out = go(&["uninstall"]);
    assert!(out.contains(&format!("{}. To delete it too, delete that folder", data.display())) && !out.contains("--purge"), "{out}");
    assert!(!copy.exists() && data.join(paths::DATABASE).exists());
    std::fs::write(data.join("yours.txt"), "keep").unwrap();
    assert!(go(&["uninstall", "--purge"]).contains("other files"));
    assert!(!copy.exists() && !data.join(paths::DATABASE).exists() && data.join("yours.txt").exists());
    std::fs::remove_file(data.join("yours.txt")).unwrap();
    go(&["uninstall", "--purge"]);
    assert!(!data.exists() && bin.exists());
}

#[cfg(unix)]
#[test]
fn uninstall_takes_its_lines_out_of_the_shell_files() {
    use std::os::unix::fs::{symlink, PermissionsExt};
    for args in [&["uninstall"][..], &["uninstall", "--purge"]] {
        let t = Temp::new();
        let (home, data) = (t.0.join("home"), t.0.join("data"));
        let bin = home.join(".local/bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(home.join(".config/fish")).unwrap();
        let block = |note: &str| format!("# >>> boardlings >>>{note}\nexport PATH=\"$PATH:$HOME/.local/bin\"\n# <<< boardlings <<<\n");
        let edited = "# >>> boardlings >>>\nmine\n";
        std::fs::write(home.join("real"), format!("alias a=b\n{}later\n", block(""))).unwrap();
        std::fs::set_permissions(home.join("real"), std::fs::Permissions::from_mode(0o640)).unwrap();
        symlink("real", home.join(".zshrc")).unwrap();
        std::fs::write(home.join(".profile"), edited).unwrap();
        std::fs::write(home.join(".config/fish/config.fish"), block(" new file")).unwrap();
        let go = |exe: &Path| {
            std::fs::copy(crate::exe(), exe).unwrap();
            let o = output_of_copy(program(exe, &data, args).env("HOME", &home));
            (o.status.success(), String::from_utf8(o.stdout).unwrap() + &String::from_utf8(o.stderr).unwrap())
        };
        let read = |f: &str| std::fs::read_to_string(home.join(f)).unwrap();
        // Another copy goes away, and the installed one still needs the lines.
        std::fs::copy(exe(), bin.join("boardlings")).unwrap();
        assert!(go(&t.0.join("boardlings")).0 && read("real").contains("boardlings"));
        let (ok, out) = go(&bin.join("boardlings"));
        assert!(ok && out.contains("were edited"), "it says what is left: {out}");
        assert!(!bin.join("boardlings").exists());
        assert_eq!((read("real").as_str(), read(".profile").as_str()), ("alias a=b\nlater\n", edited));
        assert!(home.join(".zshrc").is_symlink() && !home.join(".zshrc.boardlings-backup").exists());
        assert_eq!(std::fs::metadata(home.join("real")).unwrap().permissions().mode() & 0o777, 0o640);
        assert!(!home.join(".config/fish/config.fish").exists(), "the installer had created it");
    }
}

// ---- people, and entering with an account ----
#[tokio::test(flavor = "multi_thread")]
async fn a_sign_in_is_set_up_from_the_terminal() {
    let t = Temp::new();
    let secret = t.0.with_extension("secret");
    std::fs::write(&secret, "made-up-client-secret\n").unwrap();
    let file = secret.to_str().unwrap();
    let all = ["--public-url", "https://board.example", "--sign-in", "http://127.0.0.1:9/accounts", "--client-id", "board", "--client-secret-file", file];
    for (args, says) in [
        (&["--sign-in", "https://accounts.example.com", "--client-id", "board", "--client-secret-file", file][..], "--public-url"),
        (&["--public-url", "https://board.example", "--sign-in", "https://accounts.example.com", "--client-secret-file", file], "--client-id"),
        (&["--public-url", "https://board.example", "--sign-in", "https://accounts.example.com", "--client-id", "board"], "BOARDLINGS_CLIENT_SECRET"),
        (&["--public-url", "https://board.example", "--sign-in", "http://accounts.example.com", "--client-id", "board", "--client-secret-file", file], "--sign-in"),
        (&["--spare-key"], "--sign-in"),
        (&["--client-id", "board"], "--sign-in"),
        (&["status", "--sign-in", "https://accounts.example.com"], "does not go"),
        (&["demo", "--public-url", "https://board.example", "--sign-in", "https://accounts.example.com", "--client-id", "board", "--client-secret-file", file], "example"),
    ] {
        let (ok, said) = run(&t.0, args);
        assert!(!ok && said.contains(says) && !said.contains("made-up-client-secret"), "{args:?}\n{said}");
    }
    let r = start(&t.0, &all);
    let said = r.2.join("\n");
    assert!(said.contains("https://board.example/signin/back") && said.contains("people owner") && !said.contains("Access key") && !said.contains("made-up-client-secret"), "{said}");
    // A secret that others can read is said, and nothing of it is.
    #[cfg(unix)]
    for (mode, warns) in [(0o600, false), (0o640, false), (0o644, true), (0o660, true)] {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&secret, std::fs::Permissions::from_mode(mode)).unwrap();
        // It stops at the next problem, the port, which this other board has.
        let (_, said) = run(&t.0.join("other"), &[&all[..], &["--port", &r.1.to_string(), "--no-open"]].concat());
        assert_eq!((said.contains("chmod 600"), said.contains("made-up-client-secret"), said.contains("Could not listen")), (warns, false, true), "{mode:o}\n{said}");
    }
    // The people change under a running board.
    assert!(run(&t.0, &["space", "new", "Studio"]).0);
    let (ok, said) = run(&t.0, &["people", "add", "Bo@Example.com", "--space", "studio"]);
    assert!(ok && said.contains("bo@example.com") && said.contains("No owner"), "{said}");
    assert!(!run(&t.0, &["people", "add", "cy@example.com"]).0 && !run(&t.0, &["people", "add", "cy@example.com", "--space", "nowhere"]).0 && !run(&t.0, &["people", "owner", "cy"]).0);
    assert!(run(&t.0, &["people", "owner", "ana@example.com"]).0 && run(&t.0, &["people", "add", "cy@example.com", "--space", "main,studio", "--with-t3"]).0);
    let (_, said) = run(&t.0, &["people", "list"]);
    assert_eq!(said.lines().collect::<Vec<_>>(), ["ana@example.com  owner", "bo@example.com  guest  studio", "cy@example.com  guest  main,studio  sees T3 Code"]);
    assert!(run(&t.0, &["status"]).1.contains("People: ana@example.com (owner), bo@example.com (guest)"));
    let access = boardlings::access::Access::open(Some(&t.0.join(paths::DATABASE))).unwrap();
    let cookie = format!("__Host-boardlings_session={}", open_session(&access, "bo@example.com"));
    let ask = async || raw(r.1, "GET", "/api/board", &[("Host", "board.example"), ("Cookie", &cookie)], None).await.status;
    assert_eq!(ask().await, 200);
    // Somebody who changed accounts at the provider: the terminal lets go of the old one, and whoever was in with it is out.
    let (ok, said) = run(&t.0, &["people", "release", "bo@example.com"]);
    assert!(ok && said.contains("signed out of every device") && !run(&t.0, &["people", "release", "nobody@example.com"]).0, "{said}");
    assert_eq!(ask().await, 401);
    assert!(matches!(access.open_session("bo@example.com", "https://made-up.example", "a new account", None).unwrap(), boardlings::people::Opened::In(_)));
    assert!(run(&t.0, &["people", "remove", "bo@example.com"]).0 && !run(&t.0, &["people", "remove", "bo@example.com"]).0);
    assert_eq!(ask().await, 401);
    // Another start with the same options finds the board. One that asks for something else is told so.
    assert!(run(&t.0, &[&all[..], &["--no-open"]].concat()).0);
    let (ok, said) = run(&t.0, &[&all[..], &["--no-open", "--spare-key"]].concat());
    assert!(!ok && said.contains("--spare-key"), "{said}");
    drop(r);
    // The secret from the environment, and the key as a spare.
    let r = launch(program(exe(), &t.0, &[&all[..6], &["--spare-key", "--no-open"]].concat()).env("BOARDLINGS_CLIENT_SECRET", "made-up-client-secret"));
    let said = r.2.join("\n");
    assert!(said.contains("Access key") && !said.contains("people owner"), "{said}");
    for f in std::fs::read_dir(&t.0).unwrap() {
        let b = std::fs::read(f.unwrap().path()).unwrap_or_default();
        assert!(!b.windows(21).any(|w| w == b"made-up-client-secret"));
    }
    std::fs::remove_file(&secret).unwrap();
    // A session of the key from before the accounts: it was as good as any other, and with the spare it would be an owner's.
    let key = said.split("(shown only now): ").nth(1).unwrap().lines().next().unwrap().to_string();
    drop(r);
    let of_the_key = |s: &str| format!("__Host-boardlings_session={s}");
    let r = start(&t.0, &["--public-url", "https://board.example"]);
    let old = of_the_key(&access.enter(&key).unwrap().unwrap());
    let in_with = async |port: u16, cookie: &str| raw(port, "GET", "/api/people", &[("Host", "board.example"), ("Cookie", cookie)], None).await.status;
    let board = async |port: u16, cookie: &str| raw(port, "GET", "/api/board", &[("Host", "board.example"), ("Cookie", cookie)], None).await.status;
    assert_eq!(board(r.1, &old).await, 200);
    drop(r);
    let account = of_the_key(&open_session(&access, "ana@example.com"));
    let r = launch(program(exe(), &t.0, &[&all[..6], &["--spare-key", "--no-open"]].concat()).env("BOARDLINGS_CLIENT_SECRET", "made-up-client-secret"));
    assert!(r.2.join("\n").contains("That key enters as an owner"), "{:?}", r.2);
    assert_eq!((board(r.1, &old).await, in_with(r.1, &old).await), (401, 401), "it has to be entered again");
    assert_eq!(in_with(r.1, &account).await, 200, "nobody with an account goes out");
    let again = of_the_key(&access.enter(&key).unwrap().unwrap());
    assert_eq!(in_with(r.1, &again).await, 200, "and the key is the second door");
}

// ---- the copy, and the way back ----
fn copy_in(folder: &Path) -> std::path::PathBuf {
    let all: Vec<_> = std::fs::read_dir(folder).unwrap().map(|e| e.unwrap().path()).collect();
    assert!(all.len() == 1 && all[0].file_name().unwrap().to_str().unwrap().starts_with("boardlings-") && all[0].extension().is_none(), "{all:?}");
    all[0].clone()
}
#[tokio::test(flavor = "multi_thread")]
async fn copies_every_space_of_a_running_board_and_brings_it_back() {
    let (t, safe, new) = (Temp::new(), Temp::new(), Temp::new());
    let page = [("X-Boardlings", "1"), ("Content-Type", "application/json")];
    let add = async |r: &Running, path: &str, title: &str| assert_eq!(raw(r.1, "POST", path, &page, Some(&json!({ "title": title }).to_string())).await.status, 201);
    let r = start(&t.0, &[]);
    assert_eq!(raw(r.1, "POST", "/api/demo", &page, Some("{\"on\":false}")).await.status, 200);
    assert!(run(&t.0, &["space", "new", "Studio"]).0 && run(&t.0, &["space", "new", "Garden"]).0 && run(&t.0, &["people", "owner", "ana@example.com"]).0);
    let printer = String::from_utf8(program(exe(), &t.0, &["key", "new", "printer", "--space", "studio"]).output().unwrap().stdout).unwrap();
    add(&r, "/api/cards", "In the main one").await;
    add(&r, "/api/cards?space=studio", "Only in the studio").await;
    let access = boardlings::access::Access::open(Some(&t.0.join(paths::DATABASE))).unwrap();
    let session = open_session(&access, "ana@example.com");
    access.set_connected("a-made-up-token", "near").unwrap();
    std::fs::write(t.0.join(paths::TOKEN), "{\"token\":\"a-made-up-token\"}").unwrap();

    // While somebody writes, all the time.
    let port = r.1;
    let writes = tokio::spawn(async move {
        for n in 0..60 {
            raw(port, "POST", "/api/cards?space=garden", &page, Some(&json!({ "title": format!("Seed {n}") }).to_string())).await;
        }
    });
    let (data, to) = (t.0.clone(), safe.0.clone());
    let (ok, said) = tokio::task::spawn_blocking(move || run(&data, &["backup", to.to_str().unwrap()])).await.unwrap();
    writes.await.unwrap();
    assert!(ok && said.contains("Main: 1 card\n") && said.contains("Studio: 1 card\n") && said.contains("Garden: "), "{said}");
    let copy = copy_in(&safe.0);
    let mut files: Vec<_> = std::fs::read_dir(&copy).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    files.sort();
    assert_eq!(files, ["board.db", "space-garden.db", "space-studio.db"], "no token, and nothing left over");
    for f in &files {
        let b = std::fs::read(copy.join(f)).unwrap();
        for secret in [session.as_str(), &boardlings::util::sha(&session), "a-made-up-token", &boardlings::util::sha("a-made-up-token"), printer.trim()] {
            assert!(!b.windows(secret.len()).any(|w| w == secret.as_bytes()), "{f}");
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(copy.join(f)).unwrap().permissions().mode() & 0o777, 0o600);
        }
    }
    assert_eq!(access.session_person(&session).unwrap().unwrap().email, "ana@example.com", "the board itself was left alone");
    add(&r, "/api/cards", "After the copy").await;

    // Back, in an empty folder. The first board is still running, and is not touched.
    let c = copy.to_str().unwrap();
    let (ok, said) = run(&t.0, &["restore", c]);
    assert!(!ok && said.contains("running"), "{said}");
    let (ok, said) = run(&new.0, &["restore", c]);
    assert!(ok && said.contains("Studio: 1 card\n") && said.contains("signs in again"), "{said}");
    let back = start(&new.0, &[]);
    let titles_of = async |r: &Running, space: &str| titles(&raw(r.1, "GET", &format!("/api/board?space={space}"), &[], None).await.json());
    assert_eq!((titles_of(&back, "main").await, titles_of(&back, "studio").await), (vec!["In the main one".to_string()], vec!["Only in the studio".to_string()]));
    let auth = format!("Bearer {}", printer.trim());
    assert_eq!(titles(&raw(back.1, "GET", "/api/board", &[("Authorization", &auth)], None).await.json()), ["Only in the studio"], "the keys work, each in its own space");
    assert_eq!(run(&new.0, &["people", "list"]).1, "ana@example.com  owner\n");
    let there = boardlings::access::Access::open(Some(&new.0.join(paths::DATABASE))).unwrap();
    assert!(there.session_person(&session).unwrap().is_none() && there.connected("a-made-up-token").unwrap().is_none());
    add(&back, "/api/cards?space=garden", "Works as before").await;
    drop((back, there));
    // Not over a board that is there.
    let (ok, said) = run(&new.0, &["restore", c]);
    assert!(!ok && said.contains("already a board"), "{said}");
    drop(r);
}
#[tokio::test(flavor = "multi_thread")]
async fn a_copy_is_whole_or_there_is_none() {
    let (t, safe, new) = (Temp::new(), Temp::new(), Temp::new());
    let to = safe.0.to_str().unwrap();
    let (ok, said) = run(&t.0.join("nothing"), &["backup", to]);
    assert!(!ok && said.contains("no board") && !t.0.join("nothing").exists(), "{said}");
    assert!(run(&t.0, &["space", "new", "Studio"]).0);
    drop(start(&t.0, &[]));
    let (ok, said) = run(&t.0, &["backup", safe.0.join("not-connected").to_str().unwrap()]);
    assert!(!ok && said.contains("does not exist") && !safe.0.join("not-connected").exists(), "{said}");
    // A space that does not open is said, and no half copy is left.
    let studio = t.0.join(paths::space_file("studio"));
    let good = std::fs::read(&studio).unwrap();
    std::fs::write(&studio, "this is not a database, and is long enough to be noticed".repeat(200)).unwrap();
    let (ok, said) = run(&t.0, &["backup", to]);
    assert!(!ok && said.contains("space-studio.db") && std::fs::read_dir(&safe.0).unwrap().count() == 0, "{said}");
    std::fs::write(&studio, good).unwrap();
    assert!(run(&t.0, &["backup", to]).0);

    // Coming back, the copy is looked at before anything is written.
    let copy = copy_in(&safe.0);
    let studio = copy.join(paths::space_file("studio"));
    let good = std::fs::read(&studio).unwrap();
    let mut bad = good.clone();
    let middle = 4096..8192;
    bad[middle].fill(0xff);
    let nothing_there = || {
        let l: Vec<_> = std::fs::read_dir(&new.0).unwrap().map(|e| e.unwrap()).filter(|e| e.metadata().unwrap().len() > 0).map(|e| e.file_name()).collect();
        assert!(l.is_empty(), "{l:?}");
    };
    for broken in [Some(bad), Some(b"short".to_vec()), None] {
        match broken {
            Some(b) => std::fs::write(&studio, b).unwrap(),
            None => std::fs::remove_file(&studio).unwrap(),
        }
        let (ok, said) = run(&new.0, &["restore", copy.to_str().unwrap()]);
        assert!(!ok && said.contains("space-studio.db"), "{said}");
        nothing_there();
    }
    std::fs::write(&studio, &good).unwrap();
    // The folder of a board that still runs, or that was cut off: what is not in the files yet would be lost.
    let waiting = copy.join("space-studio.db-wal");
    std::fs::write(&waiting, "changes").unwrap();
    let (ok, said) = run(&new.0, &["restore", copy.to_str().unwrap()]);
    assert!(!ok && said.contains("not in its files yet"), "{said}");
    nothing_there();
    std::fs::remove_file(&waiting).unwrap();
    assert!(!run(&new.0, &["restore", new.0.to_str().unwrap()]).0);
    let (ok, said) = run(&new.0, &["restore", copy.to_str().unwrap()]);
    assert!(ok, "{said}");
}
#[test]
fn a_restore_that_was_cut_short_starts_over() {
    let (t, safe, new) = (Temp::new(), Temp::new(), Temp::new());
    // Never opened: there is a list by now, and still nothing to copy.
    for command in [&["people", "owner", "ana@example.com"][..], &["space", "new", "Studio"]] {
        assert!(run(&t.0, command).0);
        let (ok, said) = run(&t.0, &["backup", safe.0.to_str().unwrap()]);
        assert!(!ok && said.contains("never opened") && std::fs::read_dir(&safe.0).unwrap().count() == 0, "{said}");
    }
    drop(start(&t.0, &[]));
    assert!(run(&t.0, &["backup", safe.0.to_str().unwrap()]).0);
    let copy = copy_in(&safe.0);
    let c = copy.to_str().unwrap();
    let names = |d: &Path| {
        let mut l: Vec<_> = std::fs::read_dir(d).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        l.sort();
        l
    };
    // As it is when the computer goes off: at the very beginning, in the middle of a space, and in the middle of the last file.
    for (pieces, last) in [(&[][..], &b""[..]), (&["space-studio.db"], b""), (&["space-studio.db", "space-garden.db", "space-garden.db-wal"], b"half of it")] {
        let new = Temp::new();
        std::fs::create_dir_all(&new.0).unwrap();
        std::fs::write(new.0.join(paths::DATABASE), "").unwrap();
        std::fs::write(new.0.join(paths::NEW_DATABASE), last).unwrap();
        for p in pieces {
            std::fs::write(new.0.join(p), "half of it").unwrap();
        }
        // Nothing else starts a board over it, not even a look. The board itself comes last: if it did start, it would not end.
        let was = names(&new.0);
        for command in [&["status"][..], &["people", "list"], &["space", "new", "Garden"], &["backup", safe.0.to_str().unwrap()], &["--no-open"]] {
            let (ok, said) = run(&new.0, command);
            assert!(!ok && said.contains("cut short"), "{command:?} {said}");
        }
        assert_eq!(names(&new.0), was);
        let (ok, said) = run(&new.0, &["restore", c]);
        assert!(ok && said.contains("Studio"), "{pieces:?} {said}");
        let there = names(&new.0);
        assert!(there.iter().all(|n| !n.contains("garden") && !n.contains(".new")) && there.contains(&"space-studio.db".into()), "{there:?}");
        assert_eq!(run(&new.0, &["people", "list"]).1, "ana@example.com  owner\n");
        drop(start(&new.0, &[]));
    }
    // And really cut short, in a copy that is large enough to be caught in the middle.
    let big = rusqlite::Connection::open(copy.join("space-studio.db")).unwrap();
    big.execute("INSERT INTO settings VALUES('large',zeroblob(60000000))", []).unwrap();
    drop(big);
    let caught = (0..20).any(|_| {
        let new = Temp::new();
        let mut restore = program(exe(), &new.0, &["restore", c]).spawn().unwrap();
        while restore.try_wait().unwrap().is_none() && !new.0.join("space-studio.db").exists() {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        let _ = restore.kill();
        if restore.wait().unwrap().success() {
            return false;
        }
        assert!(!run(&new.0, &["people", "list"]).0, "no board is made of the pieces");
        let (ok, said) = run(&new.0, &["restore", c]);
        assert!(ok && run(&new.0, &["people", "list"]).0, "{said}");
        true
    });
    assert!(caught, "it was never in the middle");
    // The file of a space without that mark is somebody's.
    std::fs::create_dir_all(&new.0).unwrap();
    std::fs::write(new.0.join("space-studio.db"), "mine").unwrap();
    let (ok, said) = run(&new.0, &["restore", c]);
    assert!(!ok && said.contains("already a board") && std::fs::read(new.0.join("space-studio.db")).unwrap() == b"mine", "{said}");
}
#[test]
fn a_folder_copied_by_hand_brings_no_session() {
    let (t, by_hand, new) = (Temp::new(), Temp::new(), Temp::new());
    assert!(run(&t.0, &["people", "owner", "ana@example.com"]).0);
    drop(start(&t.0, &[]));
    let (ana, key) = {
        let access = boardlings::access::Access::open(Some(&t.0.join(paths::DATABASE))).unwrap();
        access.set_connected("a-made-up-token", "near").unwrap();
        let key = access.new_access_key().unwrap();
        (open_session(&access, "ana@example.com"), access.enter(&key).unwrap().unwrap())
    };
    // Closed, so everything is in the file.
    std::fs::create_dir_all(&by_hand.0).unwrap();
    std::fs::copy(t.0.join(paths::DATABASE), by_hand.0.join(paths::DATABASE)).unwrap();
    let (ok, said) = run(&new.0, &["restore", by_hand.0.to_str().unwrap()]);
    assert!(ok, "{said}");
    let file = std::fs::read(new.0.join(paths::DATABASE)).unwrap();
    for s in [&ana, &key, "a-made-up-token"] {
        let digest = boardlings::util::sha(s);
        assert!(!file.windows(digest.len()).any(|w| w == digest.as_bytes()));
    }
    let there = boardlings::access::Access::open(Some(&new.0.join(paths::DATABASE))).unwrap();
    assert!(there.session_person(&ana).unwrap().is_none() && !there.session(&key).unwrap() && there.connected("a-made-up-token").unwrap().is_none());
    let person = there.person("ana@example.com").unwrap().unwrap();
    assert!(person.owner && person.linked, "who the account is comes along: another one does not get in with a restore");
}

/// Needs version 0.2.0 as it was published. It knows nothing about people, so it must let none of them in, and lose nothing of theirs.
#[tokio::test(flavor = "multi_thread")]
async fn a_folder_with_people_goes_to_the_version_before_and_back() {
    let Some(old) = std::env::var_os("BOARDLINGS_020").map(std::path::PathBuf::from) else { return eprintln!("skipped: BOARDLINGS_020 is not set") };
    let (t, safe, other) = (Temp::new(), Temp::new(), Temp::new());
    let page = [("X-Boardlings", "1"), ("Content-Type", "application/json")];
    let locked = ["--public-url", "https://board.example"];
    let r = start_with(&old, &t.0, &[]);
    assert_eq!(raw(r.1, "GET", "/health", &[], None).await.json()["version"], "0.2.0");
    assert!(run_with(&old, &t.0, &["space", "new", "Studio"]).0);
    for (path, title) in [("/api/cards", "In the main one"), ("/api/cards?space=studio", "Only in the studio")] {
        assert_eq!(raw(r.1, "POST", path, &page, Some(&json!({ "title": title }).to_string())).await.status, 201);
    }
    // The example is made again at each start, with new times.
    assert_eq!(raw(r.1, "POST", "/api/demo", &page, Some("{\"on\":false}")).await.status, 200);
    let before = raw(r.1, "GET", "/api/board?space=all", &[], None).await.json()["cards"].clone();
    assert_eq!(before.as_array().unwrap().len(), 2);
    drop(r);

    assert!(run(&t.0, &["people", "owner", "ana@example.com"]).0 && run(&t.0, &["people", "add", "bo@example.com", "--space", "studio"]).0);
    let access = boardlings::access::Access::open(Some(&t.0.join(paths::DATABASE))).unwrap();
    let (ana, bo) = (open_session(&access, "ana@example.com"), open_session(&access, "bo@example.com"));
    let ask = async |r: &Running, s: &str| raw(r.1, "GET", "/api/board?space=all", &[("Host", "board.example"), ("Cookie", &format!("boardlings_session={s}; __Host-boardlings_session={s}"))], None).await;
    // Two cards that say who wrote them, before the version that does not know it.
    let ana_id = access.person("ana@example.com").unwrap().unwrap().id;
    let by = |c: &serde_json::Value| (c["madeBy"]["kind"].clone(), c["changedBy"]["kind"].clone());
    let ids: Vec<String> = {
        let store = boardlings::store::Store::open(Some(&t.0.join(paths::DATABASE))).unwrap();
        let ana = boardlings::store::Actor::You(Some(ana_id));
        let mut ids = vec![];
        for title in ["Changed there", "Left alone"] {
            let id = store.create(&ana, &json!({ "title": title })).unwrap().id;
            store.edit(&ana, &id, &json!({ "note": "By Ana" })).unwrap();
            ids.push(id);
        }
        ids
    };
    let r = start_with(&old, &t.0, &locked);
    assert_eq!((ask(&r, &ana).await.status, ask(&r, &bo).await.status), (401, 401));
    drop(r);
    let r = start_with(&old, &t.0, &[]);
    assert_eq!(raw(r.1, "PATCH", &format!("/api/cards/{}", ids[0]), &page, Some("{\"note\":\"By somebody without a name\"}")).await.status, 200);
    let before = raw(r.1, "GET", "/api/board?space=all", &[], None).await.json()["cards"].clone();
    assert_eq!(before.as_array().unwrap().len(), 4);
    drop(r);
    let r = start_with(&old, &t.0, &[]);
    assert_eq!(raw(r.1, "GET", "/api/board?space=all", &[], None).await.json()["cards"], before, "nothing was lost and nothing was mixed");
    drop(r);
    let r = launch(program(exe(), &t.0, &[&locked[..], &["--sign-in", "http://127.0.0.1:9/accounts", "--client-id", "board", "--no-open"]].concat()).env("BOARDLINGS_CLIENT_SECRET", "made-up"));
    let cards = ask(&r, &ana).await.json()["cards"].clone();
    assert_eq!(cards.as_array().unwrap().len(), before.as_array().unwrap().len());
    // Who made it stays. Who changed it last is not known where that version changed it, and Ana does not get the blame.
    let of = |id: &str| by(cards.as_array().unwrap().iter().find(|c| c["id"] == id).unwrap());
    assert_eq!((of(&ids[0]), of(&ids[1])), ((json!("you"), json!(null)), (json!("you"), json!("you"))));
    assert!(titles(&ask(&r, &bo).await.json()) == ["Only in the studio"]);
    drop(r);

    // A folder that only 0.2.0 ever used can be copied too, and 0.2.0 opens what was brought back.
    let r = start_with(&old, &other.0, &[]);
    assert_eq!(raw(r.1, "POST", "/api/cards", &page, Some("{\"title\":\"Older\"}")).await.status, 201);
    let (ok, said) = run(&other.0, &["backup", safe.0.to_str().unwrap()]);
    assert!(ok, "{said}");
    drop(r);
    let back = Temp::new();
    assert!(run(&back.0, &["restore", copy_in(&safe.0).to_str().unwrap()]).0);
    let r = start_with(&old, &back.0, &[]);
    assert!(titles(&raw(r.1, "GET", "/api/board", &[], None).await.json()).contains(&"Older".to_string()));
}

// ---- the doors ----
#[tokio::test(flavor = "multi_thread")]
async fn doors_are_made_changed_and_revoked_under_a_running_board() {
    let t = Temp::new();
    let r = start(&t.0, &[]);
    let out = program(exe(), &t.0, &["door", "new", "shop", "--per-hour", "2", "--when-done", "new"]).output().unwrap();
    let (password, told) = (String::from_utf8(out.stdout).unwrap().trim().to_string(), String::from_utf8(out.stderr).unwrap());
    assert!(password.starts_with("bd_") && !told.contains(&password) && told.contains("/door/errors"), "{told}");
    let auth = format!("Bearer {password}");
    let knock = async |r: &Running, title: &str| raw(r.1, "POST", "/door/errors", &[("Authorization", &auth), ("Content-Type", "application/json")], Some(&json!({ "fingerprint": title, "title": title }).to_string())).await.status;
    assert_eq!(knock(&r, "One").await, 202);
    let list = run(&t.0, &["door", "list"]).1;
    assert!(list.starts_with("shop") && list.contains("up to 2 an hour") && list.contains("when done: new") && !list.contains(&password), "{list}");
    assert!(run(&t.0, &["status"]).1.contains("Doors for errors: shop"));
    let (ok, out) = run(&t.0, &["door", "set", "shop", "--per-hour", "1", "--when-done", "reopen"]);
    assert!(ok && out.contains("up to 1 an hour") && out.contains("when done: reopen"), "{out}");
    assert_eq!(knock(&r, "Two").await, 429);
    for bad in [
        &["door", "new", "shop"][..],
        &["door", "new", "a b"],
        &["door", "new", "x", "--per-hour", "0"],
        &["door", "new", "x", "--per-hour", "many"],
        &["door", "new", "x", "--when-done", "never"],
        &["door", "new", "x", "--space", "nowhere"],
        &["door", "set", "shop"],
        &["door", "set", "nobody", "--per-hour", "3"],
        &["door", "revoke", "nobody"],
        &["key", "new", "x", "--per-hour", "3"],
        &["door", "set", "shop", "--space", "main", "--per-hour", "3"],
    ] {
        assert!(!run(&t.0, bad).0, "{bad:?}");
    }
    assert!(run(&t.0, &["door", "revoke", "shop"]).0);
    assert_eq!(knock(&r, "Three").await, 401);
}
/// From version 0.4.0 to this one, back to it, and here again: the cards with all their fields, the rules, and the tags left off the board.
#[tokio::test(flavor = "multi_thread")]
async fn a_board_of_version_0_4_0_comes_here_goes_back_and_returns() {
    let Some(old) = published("0.4.0") else { return };
    let t = Temp::new();
    let page = [("X-Boardlings", "1"), ("Content-Type", "application/json")];
    let ask = async |r: &Running, method: &str, path: &str, body: serde_json::Value| {
        let a = raw(r.1, method, path, &page, Some(&body.to_string())).await;
        assert!((200..300).contains(&a.status), "{method} {path}: {}", a.body);
        a.json()
    };
    let read = async |r: &Running, path: &str| raw(r.1, "GET", path, &[], None).await.json();
    let all = async |r: &Running| {
        let mut v = vec![];
        for space in ["main", "studio"] {
            v.extend([read(r, &format!("/api/board?space={space}")).await["cards"].clone(), read(r, &format!("/api/archive?space={space}")).await]);
        }
        v
    };
    let r = start_with(&old, &t.0, &[]);
    assert_eq!(read(&r, "/health").await["version"], "0.4.0");
    assert!(program(&old, &t.0, &["space", "new", "Studio"]).output().unwrap().status.success());
    let rules = json!({ "owner": "Ana", "personTag": "needs-ana", "asks": ["deliver", { "name": "Budget" }] });
    for space in ["main", "studio"] {
        ask(&r, "POST", &format!("/api/demo?space={space}"), json!({ "on": false })).await;
        ask(&r, "PATCH", &format!("/api/rules?space={space}"), rules.clone()).await;
        let mut last = json!(null);
        for card in [
            json!({ "title": "Sign", "tags": ["needs-ana", "paper", "size-a4"], "assignee": "Ana", "due": "2027-03-04", "nextStep": "Read it" }),
            json!({ "title": "Draft", "for": "agent", "tags": ["paper"] }),
            json!({ "title": "Whole", "for": "agent", "brief": { "deliver": "A sign", "budget": "200" } }),
            json!({ "title": "Waits", "waitingFor": "Rui" }),
            json!({ "title": "Done", "column": "done", "proof": "Seen on the wall" }),
            json!({ "title": "Put away", "column": "done", "tags": ["size-a4"] }),
        ] {
            last = ask(&r, "POST", &format!("/api/cards?space={space}"), card).await;
        }
        let id = last["id"].as_str().unwrap();
        ask(&r, "POST", &format!("/api/cards/{id}/comments?space={space}"), json!({ "text": "It fits" })).await;
        ask(&r, "POST", &format!("/api/cards/{id}/archive?space={space}"), json!({})).await;
    }
    let before = all(&r).await;
    drop(r);

    let r = start(&t.0, &[]);
    assert_eq!(all(&r).await, before);
    let kept = read(&r, "/api/rules").await;
    assert_eq!((&kept["owner"], &kept["hiddenTags"]), (&json!("Ana"), &json!([])));
    for (space, tags) in [("main", json!(["paper", "size-*"])), ("studio", json!(["needs-*"]))] {
        ask(&r, "PATCH", &format!("/api/rules?space={space}"), json!({ "hiddenTags": tags })).await;
    }
    drop(r);

    // It opens, with every card, and does not know the list. Then it writes the rules, which is when it could lose one.
    let r = start_with(&old, &t.0, &[]);
    assert_eq!(all(&r).await, before);
    let there = read(&r, "/api/rules").await;
    assert!(there["owner"] == "Ana" && there.get("hiddenTags").is_none(), "{there}");
    ask(&r, "PATCH", "/api/rules", json!({ "owner": "Bia", "proof": true })).await;
    drop(r);

    let r = start(&t.0, &[]);
    let (here, studio) = (read(&r, "/api/rules").await, read(&r, "/api/rules?space=studio").await);
    assert_eq!((&here["owner"], &here["proof"], &here["asks"][1]["name"], &here["hiddenTags"]), (&json!("Bia"), &json!(true), &json!("Budget"), &json!(["paper", "size-*"])));
    assert_eq!((&studio["owner"], &studio["hiddenTags"]), (&json!("Ana"), &json!(["needs-*"])));
    assert_eq!(all(&r).await[2..], before[2..]);
    // CI looks for this line: a test that was skipped passes too.
    eprintln!("the tags came back from 0.4.0");
}
/// The versions before 0.5.0 know no doors: their board opens with their cards, and no door opens there.
#[tokio::test(flavor = "multi_thread")]
async fn doors_and_their_cards_survive_the_previous_versions() {
    for version in ["0.5.0", "0.4.0", "0.3.0", "0.2.1", "0.2.0"] {
        doors_survive(version).await;
    }
}
async fn doors_survive(version: &str) {
    let Some(old) = published(version) else { return };
    let t = Temp::new();
    let password = |args: &[&str]| format!("Bearer {}", String::from_utf8(program(exe(), &t.0, args).output().unwrap().stdout).unwrap().trim());
    let page = [("X-Boardlings", "1"), ("Content-Type", "application/json")];
    let r = start(&t.0, &[]);
    assert!(run(&t.0, &["space", "new", "Studio"]).0);
    let (shop, press) = (password(&["door", "new", "shop"]), password(&["door", "new", "press", "--space", "studio"]));
    let knock = async |r: &Running, auth: &str| raw(r.1, "POST", "/door/errors", &[("Authorization", auth), ("Content-Type", "application/json")], Some("{\"fingerprint\":\"a\",\"title\":\"It broke\"}")).await.status;
    let board = async |r: &Running, space: &str| raw(r.1, "GET", &format!("/api/board?space={space}"), &[], None).await.json();
    let errors = |b: &serde_json::Value| b["cards"].as_array().unwrap().iter().filter(|c| c["title"] == "It broke").cloned().collect::<Vec<_>>();
    assert_eq!((knock(&r, &shop).await, knock(&r, &press).await), (202, 202));
    drop(r);

    let r = start_with(&old, &t.0, &[]);
    for space in ["main", "studio"] {
        assert_eq!(errors(&board(&r, space).await).len(), 1, "{space}");
    }
    // Version 0.5.0 knows them, and counts what they say.
    let knows = version == "0.5.0";
    for auth in [&shop, &press] {
        let got = knock(&r, auth).await;
        assert!(if knows { got == 202 } else { [401, 404].contains(&got) }, "{got}");
        assert_eq!(raw(r.1, "GET", "/api/board", &[("Authorization", auth)], None).await.status, 401);
    }
    let id = errors(&board(&r, "main").await)[0]["id"].as_str().unwrap().to_string();
    assert_eq!(raw(r.1, "PATCH", &format!("/api/cards/{id}"), &page, Some("{\"note\":\"Read there\"}")).await.status, 200);
    assert!(program(&old, &t.0, &["space", "list"]).output().unwrap().status.success());
    drop(r);

    let r = start(&t.0, &[]);
    assert_eq!((knock(&r, &shop).await, knock(&r, &press).await), (202, 202));
    for (space, door, note) in [("main", "shop", "Read there"), ("studio", "press", "")] {
        let c = errors(&board(&r, space).await);
        assert_eq!((c.len(), &c[0]["door"]["name"], &c[0]["door"]["times"], c[0]["note"].as_str().unwrap_or("")), (1, &json!(door), &json!(if knows { 3 } else { 2 }), note), "{space}");
    }
    // CI looks for this line: a test that was skipped passes too.
    eprintln!("went to {version} and came back");
}

/// The program itself, with all that it prints: chosen before the first start, changed while it runs, in the published version and back.
#[tokio::test(flavor = "multi_thread")]
async fn what_is_left_out_stays_out_of_the_files_and_of_what_is_printed() {
    let (t, logs) = (Temp::new(), Temp::new());
    let f = t3_code().await;
    let one = |id: &str, status: &str, title: &str, more: serde_json::Value| {
        let mut row = thread(id, status, json!({ "title": title }));
        row.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        row
    };
    f.set(|f| {
        f.threads = vec![
            one("open", "running", "Water the ferns", json!({})),
            one("title", "running", "[Privé] SENTINEL one", json!({})),
            one("project", "running", "SENTINEL two", json!({ "projectId": "p2" })),
            one("orphan", "running", "SENTINEL three", json!({ "parentThreadId": "archived", "relationshipToParent": "subagent" })),
            one("ended", "completed", "SENTINEL four", json!({})),
        ]
    });
    let said = std::sync::Mutex::new(String::new());
    let command = |args: &[&str]| {
        let (ok, text) = run(&t.0, args);
        assert!(ok, "{args:?}: {text}");
        said.lock().unwrap().push_str(&text);
        text
    };
    assert_eq!(command(&["t3", "leave-out"]), "Left out, by how the title begins: none\nProjects left out: none\nOnly what is going on: off\n");
    let rule = "Left out, by how the title begins: [prive]\nProjects left out: p2\nOnly what is going on: on\n";
    assert_eq!(command(&["t3", "leave-out", "--title", "[prive]", "--project", "p2", "--only-live", "on"]), rule);

    let start = |exe: &Path, log: &str| {
        let e = std::fs::File::create(logs.0.join(log)).unwrap();
        launch(program(exe, &t.0, &["--no-open"]).env("BOARDLINGS_T3_ORIGIN", format!("http://127.0.0.1:{}", f.port)).stderr(e))
    };
    let page = [("X-Boardlings", "1"), ("Content-Type", "application/json")];
    let sorted = |b: &serde_json::Value| {
        let mut l = titles(b);
        l.sort();
        l
    };
    let until = async |r: &Running, want: &[&str]| {
        let mut b = json!(null);
        for _ in 0..300 {
            b = raw(r.1, "GET", "/api/board", &[], None).await.json();
            if b["t3"]["state"] == "connected" && sorted(&b) == want {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        panic!("wanted {want:?}, got {b:#}");
    };
    let holding = |dir: &Path, word: &str| {
        let files = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path());
        files.filter(|p| std::fs::read(p).unwrap().windows(word.len()).any(|w| w == word.as_bytes())).collect::<Vec<_>>()
    };
    let nothing = |word: &str| {
        for dir in [&t.0, &logs.0] {
            assert!(holding(dir, word).is_empty(), "{word}: {:?}", holding(dir, word));
        }
        assert!(!said.lock().unwrap().contains(word), "{word}");
    };
    let r = start(exe(), "first");
    let url = raw(r.1, "POST", "/api/t3/connect", &page, Some("{}")).await.json()["url"].as_str().unwrap().to_string();
    assert_eq!(raw(r.1, "GET", &f.approve(&url), &[], None).await.status, 200);
    until(&r, &["Water the ferns"]).await;
    f.set(|f| f.threads.push(one("later", "running", "Paint the HEIRLOOM fence", json!({}))));
    until(&r, &["Paint the HEIRLOOM fence", "Water the ferns"]).await;
    // More is added to what there is, and a board that runs takes it in by itself.
    assert!(command(&["t3", "leave-out", "--title", "PAINT", "--project", "p7", "--machine", "m-attic"]).starts_with("Left out, by how the title begins: [prive], PAINT\nProjects left out: p7 on machine m-attic, p2\n"));
    until(&r, &["Water the ferns"]).await;
    // An error on the way, with everything that it prints.
    f.set(|f| f.garbage = true);
    tokio::time::sleep(std::time::Duration::from_secs(7)).await;
    f.set(|f| f.garbage = false);
    until(&r, &["Water the ferns"]).await;
    command(&["status"]);
    let safe = Temp::new();
    command(&["backup", safe.0.to_str().unwrap()]);
    let copy = copy_in(&safe.0);
    assert!(holding(&copy, "SENTINEL").is_empty() && holding(&copy, "HEIRLOOM").is_empty() && !holding(&copy, "Water the ferns").is_empty());
    said.lock().unwrap().push_str(&r.2.join("\n"));
    // Killed, and not closed in good order: what is in the files is what there was.
    drop(r);
    nothing("SENTINEL");
    nothing("HEIRLOOM");
    let kept = command(&["t3", "leave-out"]);

    let Some(old) = published("0.5.0") else { return };
    let r = start(&old, "old");
    // It does not know the rule. Only a project that was left out goes nowhere there too.
    until(&r, &["Paint the HEIRLOOM fence", "SENTINEL four", "SENTINEL three", "Water the ferns", "[Privé] SENTINEL one"]).await;
    assert_eq!(raw(r.1, "POST", "/api/cards", &page, Some("{\"title\":\"Mine\"}")).await.status, 201);
    drop(r);
    assert!(!holding(&t.0, "SENTINEL").is_empty(), "the way to look finds what is there");
    // Back here, what the rule knows goes before T3 Code says anything, and the subagent with its first answer.
    f.set(|f| f.down = true);
    let r = start(exe(), "back");
    assert_eq!(sorted(&raw(r.1, "GET", "/api/board", &[], None).await.json()), ["Mine", "SENTINEL three", "Water the ferns"]);
    f.set(|f| f.down = false);
    until(&r, &["Mine", "Water the ferns"]).await;
    // The file is written again right after the card leaves.
    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    drop(r);
    nothing("SENTINEL");
    nothing("HEIRLOOM");
    assert_eq!(command(&["t3", "leave-out"]), kept);
    assert_eq!(command(&["t3", "leave-out", "--title", "none", "--title", "Other", "--project", "none", "--only-live", "off"]), "Left out, by how the title begins: Other\nProjects left out: none\nOnly what is going on: off\n");
    // CI looks for this line: a test that was skipped passes too.
    eprintln!("the rule went to 0.5.0 and came back");
}
