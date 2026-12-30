// Tests the checks themselves: each one has to fail when it should.  node scripts/test-checks.mjs
// Everything happens in temporary folders. The private data here is made up, and put together while running,
// so that this file passes the check it tests.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { chmodSync, cpSync, mkdirSync, mkdtempSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const SCRIPTS = fileURLToPath(new URL(".", import.meta.url));
const email = ["someone", "private.invalid"].join("@");
const unix = process.platform === "win32" ? { skip: "needs a Unix shell" } : {};
const folder = (t) => { const d = mkdtempSync(join(tmpdir(), "boardlings-checks-")); t.after(() => rmSync(d, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 })); return d; };
const env = { PATH: process.env.PATH, SystemRoot: process.env.SystemRoot, GIT_CONFIG_GLOBAL: process.platform === "win32" ? "NUL" : "/dev/null", GIT_CONFIG_NOSYSTEM: "1", GIT_AUTHOR_NAME: "a", GIT_AUTHOR_EMAIL: "a@example.com", GIT_COMMITTER_NAME: "a", GIT_COMMITTER_EMAIL: "a@example.com" };
const run = (cwd, cmd, args, more = {}) => { const r = spawnSync(cmd, args, { cwd, encoding: "utf8", env, ...more }); return { status: r.status, said: r.stdout + r.stderr }; };

// ---------- check-private.mjs ----------
const repository = (t) => {
  const d = folder(t), git = (...a) => { const r = run(d, "git", a); assert.equal(r.status, 0, r.said); };
  git("init", "-q");
  writeFileSync(join(d, "a.txt"), "hello\n");
  const save = () => { git("add", "-A"); git("commit", "-q", "-m", "one"); };
  save();
  return { d, git, save, check: (...a) => run(d, process.execPath, [join(SCRIPTS, "check-private.mjs"), ...a]) };
};
test("says how much it read, and that no name was checked", (t) => {
  const { d, git, check } = repository(t);
  git("tag", "-a", "v1", "-m", "first");
  let r = check();
  assert.equal(r.status, 0, r.said);
  assert.match(r.said, /read 1 file, 1 commit and 1 annotated tag/);
  assert.match(r.said, /names were NOT checked/);
  const names = join(folder(t), "names");
  writeFileSync(names, "# only a comment\n");
  assert.match(check("--names", names).said, /NOT checked/);
  writeFileSync(names, "Zebulon Quux\nJosé Ficção\n");
  r = check("--names", names);
  assert.ok(r.status === 0 && !r.said.includes("NOT checked"), r.said);
  writeFileSync(join(d, "b.txt"), Buffer.from("um: José Ficção\n", "utf16le"));
  git("add", "-A");
  assert.equal(check("--names", names).status, 1);
  assert.match(check("--names", names, "--staged").said, /b\.txt:1: name on the list/);
});
test("reads UTF-16, now and in the history", (t) => {
  const { d, git, save, check } = repository(t);
  const text = `first\r\nmail: ${email}\r\n`, little = Buffer.from("\ufeff" + text, "utf16le");
  for (const [name, bytes] of [["little", little], ["big", Buffer.from(little).swap16()], ["bare", Buffer.from(text, "utf16le")]]) {
    writeFileSync(join(d, name), bytes);
    git("add", "-A");
    let r = check("--staged");
    assert.ok(r.status === 1 && r.said.includes(`staged ${name}:2: email`), r.said);
    save();
    r = check();
    assert.ok(r.status === 1 && r.said.includes(`${name}:2: email`), r.said);
    assert.ok(!r.said.includes(email), "it never shows what it found");
    rmSync(join(d, name));
    save();
    r = check();
    assert.ok(r.status === 1 && new RegExp(`commit \\w+ ${name}:2: email`).test(r.said), r.said);
  }
});
test("reads the message and the author of a tag, and of a tag of a tag", (t) => {
  for (const spoil of [
    (git) => git("tag", "-a", "v1", "-m", "ask " + email),
    (git) => git("-c", "user.email=" + email, "tag", "-a", "v1", "-m", "x"),
    (git) => { git("tag", "-a", "v0", "-m", "ask " + email); git("tag", "-a", "v1", "v0", "-m", "x"); git("tag", "-d", "v0"); },
  ]) {
    const { d, git, check } = repository(t);
    assert.equal(check().status, 0);
    spoil((...a) => { if (a[0] !== "-c") return git(...a); const r = run(d, "git", a, { env: { ...env, GIT_COMMITTER_EMAIL: email } }); assert.equal(r.status, 0, r.said); });
    const r = check();
    assert.ok(r.status === 1 && /refs\/tags\/v1 tag message or author: email/.test(r.said), r.said);
  }
});
test("a message that looks like a change hides nothing", (t) => {
  const { git, check } = repository(t);
  git("commit", "-q", "--allow-empty", "-m", "x\n\n@@ -1 +1 @@\nask " + email);
  assert.match(check().said, /message or author: email/);
});
test("what it cannot read is not a pass", (t) => {
  let { d, git, check } = repository(t);
  rmSync(join(d, "a.txt"));
  let r = check();
  assert.ok(r.status === 2 && r.said.includes("a.txt: could not be read") && !r.said.includes("nothing found"), r.said);
  ({ d, git, check } = repository(t));
  if (process.platform !== "win32" && process.getuid() !== 0) {
    chmodSync(join(d, "a.txt"), 0);
    assert.equal(check().status, 2);
    chmodSync(join(d, "a.txt"), 0o644);
  }
  if (process.platform !== "win32") {
    symlinkSync("/nowhere/" + email, join(d, "link"));
    git("add", "-A");
    assert.match(check().said, /link:1: email/);
    git("rm", "-qf", "link");
  }
  git("tag", "blob", "HEAD:a.txt");
  assert.match(check().said, /points at a blob/);
  git("tag", "-d", "blob");
  git("commit", "-q", "--allow-empty", "-m", "two");
  const shallow = join(folder(t), "shallow");
  git("clone", "-q", "--depth", "1", "file://" + d, shallow);
  r = run(shallow, process.execPath, [join(SCRIPTS, "check-private.mjs")]);
  assert.ok(r.status === 2 && r.said.includes("whole history"), r.said);
});

// ---------- scan-packages.sh ----------
test("every package has to have its program", unix, (t) => {
  const d = folder(t), out = join(d, "packages"), stubs = join(d, "stubs");
  mkdirSync(join(d, "scripts")); mkdirSync(out); mkdirSync(stubs);
  for (const f of ["scan-packages.sh", "check-binary.mjs"]) cpSync(join(SCRIPTS, f), join(d, "scripts", f));
  // The scanners only run on Linux and are not what is tested here.
  writeFileSync(join(d, "scripts", "scan-secrets.sh"), 'cat "$1"/*/boardlings.txt\n');
  const bits = "U".repeat(16) + "3".repeat(16);
  writeFileSync(join(stubs, "strings"), `#!/bin/sh\nprintf '%s\\n' text ${bits} key=${bits} ${bits}4\n`, { mode: 0o755 });
  const pack = (name, file) => { writeFileSync(join(d, file), "a program"); assert.equal(run(d, "tar", ["-czf", join(out, name), file]).status, 0); };
  const scan = () => run(d, "sh", ["scripts/scan-packages.sh", "packages"], { env: { ...env, PATH: stubs + ":" + env.PATH } });
  assert.notEqual(scan().status, 0, "no package at all");
  pack("boardlings-linux-x64.tar.gz", "boardlings");
  let r = scan();
  assert.ok(r.status === 0 && r.said.includes("1 program(s)"), r.said);
  assert.ok(r.said.includes(`text\nkey=${bits}\n${bits}4\n`), "only the exact table is left out: " + r.said);
  pack("boardlings-macos-arm64.tar.gz", "LICENSE");
  r = scan();
  assert.ok(r.status !== 0 && r.said.includes("boardlings-macos-arm64.tar.gz has no program"), r.said);
  // The program of another system does not count.
  pack("boardlings-macos-arm64.tar.gz", "boardlings.exe");
  assert.notEqual(scan().status, 0);
});

// ---------- only-docs.sh ----------
test("only documents skip the build", unix, () => {
  const skips = (...files) => run(SCRIPTS, "sh", ["only-docs.sh"], { input: files.map((f) => f + "\n").join("") }).status === 0;
  for (const files of [["README.md"], ["docs/api.md", "docs/media/board.gif", "SECURITY.md"], [".github/ISSUE_TEMPLATE/bug.yml", ".github/pull_request_template.md"]]) assert.ok(skips(...files), files.join());
  for (const file of ["src/main.rs", "Cargo.toml", "rustfmt.toml", ".cargo/config.toml", "build.rs", "rust-toolchain.toml", "web/index.html", "web/notes.md", "LICENSE", ".gitattributes", ".github/workflows/ci.yml", "install.sh", "something-new/x", "README.md.sh", "docs", '"docs/\\303\\251.md"']) {
    assert.ok(!skips(file), file);
    assert.ok(!skips("README.md", file, "docs/api.md"), file);
  }
  assert.ok(!skips(), "when in doubt, build");
});
