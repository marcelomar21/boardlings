//! The program itself, as a person runs it.
mod common;
use boardlings::paths;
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
    ] {
        assert!(!run(&d.0, bad).0, "{bad:?}");
    }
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
    let Some(old) = std::env::var_os("BOARDLINGS_020").map(std::path::PathBuf::from) else { return eprintln!("skipped: BOARDLINGS_020 is not set") };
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

#[tokio::test(flavor = "multi_thread")]
async fn the_example_saves_nothing() {
    let t = Temp::new();
    let d = t.0.join("data");
    let r = start(&d, &["demo"]);
    let b = raw(r.1, "GET", "/api/board", &[], None).await.json();
    assert_eq!((b["demo"].as_bool(), b["cards"].as_array().unwrap().len()), (Some(true), 10));
    let write = [("X-Boardlings", "1")];
    assert_eq!(raw(r.1, "POST", "/api/t3/connect", &write, None).await.json()["error"], "example_only");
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
