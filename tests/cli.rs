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
    let Output { status, stdout, stderr } = program(exe(), data, args).output().unwrap();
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
    let mut c = program(exe(), data, &[args, &["--no-open"]].concat()).spawn().unwrap();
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

#[test]
fn says_who_it_is_and_refuses_nonsense() {
    let d = Temp::new();
    assert_eq!(run(&d.0, &["--version"]), (true, format!("boardlings {}\n", env!("CARGO_PKG_VERSION"))));
    let (ok, help) = run(&d.0, &["--help"]);
    assert!(ok && help.contains("Not affiliated with or endorsed by T3 Code"));
    for bad in [&["dance"][..], &["--nope"], &["status", "--port", "5"], &["--purge"], &["key"], &["key", "new", "two words"], &["key", "revoke", "nobody"], &["key", "list", "--with-t3"], &["--with-t3"]] {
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
        assert!(paths::FILES.contains(&name.as_str()), "uninstall --purge does not know {name}");
    }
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
