// A real browser with nothing to install: starts a Chromium found on this machine and drives it through its debugging protocol.
// It always gets a temporary profile, never the one of whoever is running the tests. BOARDLINGS_CHROME chooses the program.
import { spawn } from "node:child_process";
import { existsSync, mkdtempSync, readdirSync, rmSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { join } from "node:path";

function findChrome() {
  if (process.env.BOARDLINGS_CHROME) return process.env.BOARDLINGS_CHROME;
  const found = [];
  for (const cache of [join(homedir(), "Library", "Caches", "ms-playwright"), join(homedir(), ".cache", "ms-playwright")]) {
    if (!existsSync(cache)) continue;
    for (const name of readdirSync(cache).filter((n) => n.startsWith("chromium_headless_shell-")).sort((a, b) => b.split("-")[1] - a.split("-")[1])) {
      for (const sub of readdirSync(join(cache, name))) for (const file of ["chrome-headless-shell", "headless_shell"]) found.push(join(cache, name, sub, file));
    }
  }
  for (const app of ["Google Chrome", "Chromium", "Microsoft Edge", "Brave Browser"]) found.push(`/Applications/${app}.app/Contents/MacOS/${app}`);
  for (const name of ["google-chrome", "google-chrome-stable", "chromium", "chromium-browser", "microsoft-edge"]) found.push("/usr/bin/" + name);
  for (const base of [process.env.PROGRAMFILES, process.env["PROGRAMFILES(X86)"]].filter(Boolean)) found.push(join(base, "Google", "Chrome", "Application", "chrome.exe"), join(base, "Microsoft", "Edge", "Application", "msedge.exe"));
  const path = found.find((p) => existsSync(p));
  if (!path) throw new Error("No Chrome, Chromium or Edge found. Set BOARDLINGS_CHROME.");
  return path;
}
export const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));

export async function launch() {
  const profile = mkdtempSync(join(tmpdir(), "boardlings-ui-"));
  const child = spawn(findChrome(), ["--headless=new", "--remote-debugging-port=0", "--user-data-dir=" + profile, "--no-first-run", "--no-default-browser-check", "--disable-extensions", "--disable-background-networking", "--disable-sync", "--force-color-profile=srgb", "--hide-scrollbars", ...(process.env.CI ? ["--no-sandbox"] : []), "about:blank"], { stdio: ["ignore", "ignore", "pipe"] });
  const address = await new Promise((ok, no) => {
    let text = "";
    const timer = setTimeout(() => no(new Error("The browser did not start.\n" + text)), 30000);
    child.stderr.on("data", (d) => { text += d; const m = /ws:\/\/\S+/.exec(text); if (m) { clearTimeout(timer); ok(m[0]); } });
    child.on("exit", (code) => { clearTimeout(timer); no(new Error("The browser closed: " + code + "\n" + text)); });
  });
  const socket = new WebSocket(address);
  await new Promise((ok, no) => { socket.onopen = ok; socket.onerror = no; });
  let next = 0;
  const waiting = new Map(), listeners = new Set();
  socket.onmessage = ({ data }) => {
    const m = JSON.parse(data);
    if (!m.id) return listeners.forEach((fn) => fn(m));
    const w = waiting.get(m.id);
    waiting.delete(m.id);
    if (m.error) w.no(new Error(w.method + ": " + m.error.message)); else w.ok(m.result);
  };
  const send = (method, params = {}, sessionId) => new Promise((ok, no) => { waiting.set(++next, { ok, no, method }); socket.send(JSON.stringify({ id: next, method, params, sessionId })); });
  return {
    async page(options) { return openPage(send, listeners, options); },
    async close() {
      const gone = new Promise((ok) => child.once("exit", ok));
      send("Browser.close").catch(() => {});
      await Promise.race([gone, sleep(4000).then(() => child.kill("SIGKILL"))]);
      rmSync(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
    },
  };
}

const KEYS = { Enter: 13, Escape: 27, Tab: 9, ArrowUp: 38, ArrowDown: 40, ArrowLeft: 37, ArrowRight: 39, " ": 32 };
async function openPage(send, listeners, { width = 1440, height = 900, scale = 1, dark = false, still = false, touch = false, language = "en-US", beside = null, anyCertificate = false } = {}) {
  // Its own cookies, storage and connections, or those of the page it is opened beside.
  const { browserContextId } = beside || await send("Target.createBrowserContext");
  const { targetId } = await send("Target.createTarget", { url: "about:blank", browserContextId, ...(beside ? {} : { width, height }) }); // a tab has the size of its window
  const { sessionId } = await send("Target.attachToTarget", { targetId, flatten: true });
  const cdp = (method, params) => send(method, params, sessionId);
  const problems = [], opened = []; // everything the console complained about, and tabs opened by the page
  const listen = (m) => {
    if (m.method === "Target.targetCreated" && m.params.targetInfo.browserContextId === browserContextId && m.params.targetInfo.targetId !== targetId) opened.push(m.params.targetInfo);
    if (m.method === "Target.targetInfoChanged") { const t = opened.find((x) => x.targetId === m.params.targetInfo.targetId); if (t) Object.assign(t, m.params.targetInfo); }
    if (m.sessionId !== sessionId) return;
    const p = m.params;
    if (m.method === "Runtime.exceptionThrown") problems.push("exception: " + (p.exceptionDetails.exception?.description || p.exceptionDetails.text));
    if (m.method === "Runtime.consoleAPICalled" && ["error", "warning", "assert"].includes(p.type)) problems.push("console: " + p.args.map((a) => a.value ?? a.description).join(" "));
    if (m.method === "Log.entryAdded" && ["error", "warning"].includes(p.entry.level)) problems.push("log: " + p.entry.text + " " + (p.entry.url || ""));
  };
  listeners.add(listen);
  await send("Target.setDiscoverTargets", { discover: true });
  await Promise.all(["Page", "Runtime", "Log", "DOM", "Accessibility"].map((d) => cdp(d + ".enable")));
  await cdp("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: scale, mobile: touch });
  await cdp("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: dark ? "dark" : "light" }, { name: "prefers-reduced-motion", value: still ? "reduce" : "no-preference" }] });
  await cdp("Emulation.setUserAgentOverride", { userAgent: "Mozilla/5.0 (boardlings tests) Chrome", acceptLanguage: language });
  await cdp("Emulation.setLocaleOverride", { locale: language });
  if (anyCertificate) await cdp("Security.setIgnoreCertificateErrors", { ignore: true });
  if (touch) await cdp("Emulation.setTouchEmulationEnabled", { enabled: true });

  const run = async (fn, ...args) => {
    const r = await cdp("Runtime.evaluate", { expression: `(${typeof fn === "string" ? "() => " + fn : fn})(...${JSON.stringify(args)})`, awaitPromise: true, returnByValue: true });
    if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text);
    return r.result.value;
  };
  const until = async (what, fn, ...args) => within(10, what, fn, ...args);
  /** Waits up to `seconds` for something true. */
  const within = async (seconds, what, fn, ...args) => {
    const end = Date.now() + seconds * 1000;
    let last;
    for (;;) {
      try { last = await run(fn, ...args); if (last) return last; } catch (error) { last = error.message; }
      if (Date.now() > end) throw new Error(`Never happened: ${what} (last: ${JSON.stringify(last)})`);
      await sleep(40);
    }
  };
  /** The middle of the first visible match, after bringing it into view and out from under anything fixed. `text` narrows by content. */
  const spot = (selector, text) => until(`${selector} ${text || ""} on screen`, (selector, text) => {
    const el = [...document.querySelectorAll(selector)].find((e) => e.getClientRects().length && !e.disabled && (!text || e.textContent.includes(text)));
    if (!el) return null;
    let r = el.getBoundingClientRect();
    const middle = () => ({ x: r.left + r.width / 2, y: r.top + r.height / 2 }), free = () => { const { x, y } = middle(); return el.contains(document.elementFromPoint(x, y)); };
    if (r.top < 0 || r.bottom > innerHeight || r.left < 0 || r.right > innerWidth || !free()) { el.scrollIntoView({ block: "center", inline: "center" }); r = el.getBoundingClientRect(); }
    return free() ? middle() : null;
  }, selector, text);
  const mouse = (type, p, more) => cdp("Input.dispatchMouseEvent", { type, x: p.x, y: p.y, button: "left", clickCount: 1, ...more });
  const page = {
    /** Listens to one event of the protocol; returns how to stop. */
    on(method, fn) { const l = (m) => { if (m.sessionId === sessionId && m.method === method) fn(m.params); }; listeners.add(l); return () => listeners.delete(l); },
    cdp, run, until, within, problems, opened, spot, browserContextId,
    async go(url) { await cdp("Page.navigate", { url }); await until("page load", () => document.readyState === "complete" && location.href !== "about:blank"); },
    async click(selector, text) {
      const p = await spot(selector, text);
      if (touch) { await cdp("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [p] }); await cdp("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] }); }
      else { await mouse("mouseMoved", p, { button: "none" }); await mouse("mousePressed", p); await mouse("mouseReleased", p); }
    },
    async drag(from, to) {
      await mouse("mouseMoved", from, { button: "none" }); await mouse("mousePressed", from);
      for (let i = 1; i <= 12; i++) await mouse("mouseMoved", { x: from.x + ((to.x - from.x) * i) / 12, y: from.y + ((to.y - from.y) * i) / 12 }, { buttons: 1 });
      await mouse("mouseReleased", to);
    },
    async key(key, { shift = false } = {}) {
      const base = { key, code: key === " " ? "Space" : key, windowsVirtualKeyCode: KEYS[key], modifiers: shift ? 8 : 0 };
      await cdp("Input.dispatchKeyEvent", { type: "keyDown", ...base, ...(key === "Enter" ? { text: "\r" } : key === " " ? { text: " " } : {}) });
      await cdp("Input.dispatchKeyEvent", { type: "keyUp", ...base });
    },
    /** Replaces what is in a field, by typing. */
    async type(selector, text) {
      await run((s) => { const e = document.querySelector(s); e.focus(); e.select?.(); }, selector);
      if (text) await cdp("Input.insertText", { text }); else await cdp("Input.dispatchKeyEvent", { type: "keyDown", key: "Backspace", code: "Backspace", windowsVirtualKeyCode: 8 });
    },
    choose: (selector, value) => run((s, v) => { const e = document.querySelector(s); e.value = v; e.dispatchEvent(new Event("change", { bubbles: true })); }, selector, value),
    text: (selector) => run((s) => document.querySelector(s)?.innerText ?? null, selector),
    has: (selector, text) => until(`${selector} with "${text}"`, (s, t) => [...document.querySelectorAll(s)].some((e) => e.getClientRects().length && e.innerText.includes(t)), selector, text),
    /** Waits until nothing is being carried. */
    rest: () => until("the pieces to rest", () => !document.querySelector("[data-bl-moving], [data-bl-busy], .bl-slot, .bl-veil")),
    async shot(file) { const { writeFileSync } = await import("node:fs"); const { data } = await cdp("Page.captureScreenshot", { format: "png" }); writeFileSync(file, Buffer.from(data, "base64")); },
    async close() { listeners.delete(listen); if (!beside) await send("Target.disposeBrowserContext", { browserContextId }).catch(() => {}); },
  };
  return page;
}
