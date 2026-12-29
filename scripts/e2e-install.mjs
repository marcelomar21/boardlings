// Installs a real build from a local server, starts it, checks it, breaks the checksum and uninstalls.
//   node scripts/e2e-install.mjs <folder with one package> <build>
// Meant for CI: on Windows it changes the PATH of the current user, and puts it back.
import { spawn, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { createServer } from "node:http";
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const windows = process.platform === "win32";
const [from] = process.argv.slice(2);
const work = mkdtempSync(join(tmpdir(), "boardlings-e2e-"));
const home = join(work, "home"), site = join(work, "site"), files = join(site, "latest", "download");
mkdirSync(home); mkdirSync(files, { recursive: true });
const assert = (ok, what) => { if (!ok) throw new Error(what); console.log(`ok    ${what}`); };
const pause = (ms) => new Promise((r) => setTimeout(r, ms));

for (const f of readdirSync(from)) copyFileSync(join(from, f), join(files, f));
const sums = readdirSync(files).map((f) => `${createHash("sha256").update(readFileSync(join(files, f))).digest("hex")}  ${f}\n`).join("");
writeFileSync(join(files, "SHA256SUMS"), sums);

const server = createServer((q, r) => { try { r.end(readFileSync(join(site, q.url))); } catch { r.writeHead(404).end(); } });
await new Promise((r) => server.listen(0, "127.0.0.1", r));
const env = windows
  ? { ...process.env, LOCALAPPDATA: home, BOARDLINGS_DATA: join(home, "data") }
  : { HOME: home, PATH: "/usr/bin:/bin:/usr/sbin:/sbin", SHELL: "/bin/bash", BOARDLINGS_DATA: join(home, "data") };
env.BOARDLINGS_BASE_URL = `http://127.0.0.1:${server.address().port}`;
const program = windows ? join(home, "Boardlings", "bin", "boardlings.exe") : join(home, ".local", "bin", "boardlings");
const shell = process.env.E2E_POWERSHELL ?? "powershell";
const install = (...a) => new Promise((done) => {
  const [cmd, args] = windows
    ? [shell, ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "install.ps1", ...a.map((x) => ({ "--no-start": "-NoStart", "--uninstall": "-Uninstall" })[x])]]
    : ["sh", ["install.sh", ...a]];
  spawn(cmd, args, { env, stdio: "inherit" }).on("close", done);
});

let app;
try {
  const t0 = performance.now();
  assert((await install("--no-start")) === 0, "installs");
  assert(spawnSync(program, ["--version"], { encoding: "utf8" }).stdout.startsWith("boardlings "), "answers --version");
  const port = 47470;
  app = spawn(program, ["--no-open", "--port", String(port)], { env, stdio: "inherit" });
  let health;
  for (let i = 0; i < 100 && !health; i++) { try { health = await (await fetch(`http://127.0.0.1:${port}/health`)).json(); } catch { await pause(100); } }
  assert(health?.ok === true, "answers /health");
  console.log(`      ${((performance.now() - t0) / 1000).toFixed(1)} s from the command to the board`);
  assert((await fetch(`http://127.0.0.1:${port}/`)).ok, "serves the page");
  assert((await install("--no-start")) === 0, "updates while it is running");
  const stopped = new Promise((r) => app.once("exit", r)); app.kill(); await stopped; app = null;
  const good = readFileSync(program);
  writeFileSync(join(files, "SHA256SUMS"), sums.replace(/^.{8}/gm, "00000000"));
  assert((await install("--no-start")) !== 0, "refuses a wrong checksum");
  assert(readFileSync(program).equals(good), "and keeps the program it had");
  assert((await install("--uninstall")) === 0 && !existsSync(program), "uninstalls");
} finally {
  app?.kill();
  server.close();
  await pause(300);
  rmSync(work, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
}
