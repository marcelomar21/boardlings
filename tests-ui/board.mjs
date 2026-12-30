// Starts the real program on a free port, with a temporary data folder and never near the T3 Code of this machine.
import { spawn, spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, rmSync } from "node:fs";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { sleep } from "./browser.mjs";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const PROGRAM = process.env.BOARDLINGS_BIN || join(ROOT, "target", "debug", process.platform === "win32" ? "boardlings.exe" : "boardlings");
export async function freePort() {
  const s = createServer();
  await new Promise((ok) => s.listen(0, "127.0.0.1", ok));
  const { port } = s.address();
  await new Promise((ok) => s.close(ok));
  return port;
}
/** `demo: false` starts empty. `host` asks for the access key. `t3` is the address of a made-up T3 Code. */
export async function board({ demo = true, host = null, t3 = null, port = null } = {}) {
  if (!existsSync(PROGRAM)) throw new Error("Build the program first: cargo build");
  const data = mkdtempSync(join(tmpdir(), "boardlings-data-")), nowhere = "http://127.0.0.1:" + (await freePort());
  port ??= await freePort();
  const it = { port, url: "http://127.0.0.1:" + port, data, output: "", more: [], env: {} }; // `more` and `env` are for the next start
  it.start = async () => {
    it.child = spawn(PROGRAM, ["--no-open", "--port", String(port), ...(host ? ["--host", host] : []), ...it.more], {
      stdio: ["ignore", "pipe", "pipe"],
      env: { PATH: process.env.PATH, SystemRoot: process.env.SystemRoot, BOARDLINGS_DATA: data, BOARDLINGS_WEB: join(ROOT, "web"), BOARDLINGS_T3_ORIGIN: t3 || nowhere, ...it.env },
    });
    for (const s of [it.child.stdout, it.child.stderr]) s.on("data", (d) => { it.output += d; });
    for (let i = 0; ; i++) {
      try { if ((await fetch("http://127.0.0.1:" + port + "/health")).ok) return; } catch { /* not yet */ }
      if (i > 150 || it.child.exitCode != null) throw new Error("The program did not start.\n" + it.output);
      await sleep(100);
    }
  };
  // This one, even if another was started before the time is up.
  it.stop = async () => { const child = it.child; if (child.exitCode != null) return; const gone = new Promise((ok) => child.once("exit", ok)); child.kill(); await Promise.race([gone, sleep(3000).then(() => child.kill("SIGKILL"))]); };
  it.close = async () => { await it.stop(); rmSync(data, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 }); };
  /** The access key, which the program shows once. */
  it.key = async () => {
    for (let i = 0; i < 100; i++) { const key = /Access key[^:]*: (\S+)\s/.exec(it.output)?.[1]; if (key) return key; await sleep(50); }
    throw new Error("The program did not show the access key.");
  };
  /** Runs another `boardlings` command on the same data folder. `input` is what the person types. */
  it.command = (args, input = "") => spawnSync(PROGRAM, args, { input, encoding: "utf8", env: { PATH: process.env.PATH, SystemRoot: process.env.SystemRoot, BOARDLINGS_DATA: data } }).stdout.trim();
  /** Creates a key and returns how an agent talks to the board. */
  it.agent = (name, ...more) => {
    const key = it.command(["key", "new", name, ...more]);
    return async (method, path, body) => { const r = await fetch(it.url + path, { method, headers: { Authorization: "Bearer " + key, "Content-Type": "application/json" }, body: JSON.stringify(body || {}) }); if (!r.ok) throw new Error(`${method} ${path}: ${r.status} ${await r.text()}`); return r.json(); };
  };
  it.ask = async (method, path, body) => {
    const r = await fetch(it.url + path, { method, headers: method === "GET" ? {} : { "X-Boardlings": "1", "Content-Type": "application/json" }, body: method === "GET" ? undefined : JSON.stringify(body || {}) });
    if (!r.ok) throw new Error(`${method} ${path}: ${r.status} ${await r.text()}`);
    return r.json();
  };
  await it.start();
  if (!demo) await it.ask("POST", "/api/demo", { on: false });
  return it;
}
