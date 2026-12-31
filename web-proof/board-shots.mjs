// Pictures of the made-up board in each scene, and the frames of its story: node web-proof/board-shots.mjs <folder> [part of a name]
// With `--film`, it also leaves the frames of the story in <folder>/film-light and <folder>/film-dark, 30 a second, for a video.
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { launch, sleep } from "../tests-ui/browser.mjs";
import { start } from "./board.mjs";

const args = process.argv.slice(2).filter((x) => !x.startsWith("--")), film = process.argv.includes("--film");
const out = args[0], only = args[1] || "";
if (!out) throw new Error("Give the folder for the pictures.");
mkdirSync(out, { recursive: true });

const DESK = { width: 1440, height: 900, scale: 2 }, NARROW = { width: 1280, height: 800, scale: 2 }, PHONE = { width: 390, height: 844, scale: 2, touch: true };
const ready = (p) => p.until("the board", () => document.querySelector(".card") && !document.querySelector("#columns[data-opening]"));
const tab = (id) => async (p) => { await p.click(`.tab[data-view="${id}"]`); await sleep(200); };
const hold = (p, type, at, more = {}) => p.cdp("Input.dispatchMouseEvent", { type, x: at.x, y: at.y, button: "left", clickCount: 1, ...more });
// name, scene, page, what to wait for or do before the picture; `true` at the end: the picture is taken in the middle of a motion
const SHOTS = [
  ["desk-normal-light", "normal", DESK, ready],
  ["desk-normal-dark", "normal", { ...DESK, dark: true }, ready],
  ["desk-normal-pt", "normal", { ...DESK, language: "pt-BR" }, ready],
  ["desk-1280-normal", "normal", NARROW, ready],
  ["desk-t3-light", "t3", DESK, ready],
  ["desk-t3-dark", "t3", { ...DESK, dark: true }, ready],
  ["desk-full-light", "full", DESK, ready],
  ["desk-full-dark", "full", { ...DESK, dark: true }, ready],
  ["desk-1280-full", "full", NARROW, ready],
  ["desk-needs-you", "full", DESK, async (p) => { await ready(p); await p.click("#needs"); await sleep(300); }],
  ["desk-approve-all", "normal", DESK, async (p) => { await ready(p); await p.click(".approve-all"); await sleep(560); }, true],
  ["desk-ready-panel", "normal", DESK, async (p) => { await ready(p); await p.click('.column[data-column="ready"] .card:nth-child(2) .card-open'); await sleep(350); }],
  ["desk-drop-refused", "normal", DESK, async (p) => {
    await ready(p);
    const [from, to] = await p.run(() => { const a = document.querySelector('.column[data-column="next"] .card:nth-child(3)').getBoundingClientRect(), b = document.querySelector('.column[data-column="ready"]').getBoundingClientRect(); return [{ x: a.left + 60, y: a.top + 20 }, { x: b.left + 150, y: b.top + 330 }]; });
    await hold(p, "mouseMoved", from, { button: "none" }); await hold(p, "mousePressed", from);
    for (let i = 1; i <= 8; i++) await hold(p, "mouseMoved", { x: from.x + ((to.x - from.x) * i) / 8, y: from.y + ((to.y - from.y) * i) / 8 }, { buttons: 1 });
  }, true],
  ["desk-empty", "empty", DESK, (p) => p.until("the empty board", () => document.querySelector(".column .quiet") && !document.querySelector("#columns[data-opening]"))],
  ["desk-error", "error", DESK, (p) => p.until("the refusal", () => document.querySelector(".failed"))],
  ["desk-offline", "offline", DESK, async (p) => { await ready(p); await p.until("the lost line", () => document.getElementById("live").dataset.line === "retry"); }],
  ["desk-loading", "loading", DESK, () => sleep(700)],
  ["desk-chart-tip", "normal", DESK, async (p) => { await ready(p); await p.run(() => { document.getElementById("pulse-plot").focus(); }); await p.key("ArrowLeft"); await p.key("ArrowLeft"); await sleep(200); }],
  ["phone-working-light", "normal", PHONE, async (p) => { await ready(p); await tab("working")(p); }],
  ["phone-working-dark", "normal", { ...PHONE, dark: true }, async (p) => { await ready(p); await tab("working")(p); }],
  ["phone-ready-light", "normal", PHONE, async (p) => { await ready(p); await tab("ready")(p); }],
  ["phone-ready-dark", "normal", { ...PHONE, dark: true }, async (p) => { await ready(p); await tab("ready")(p); }],
  ["phone-t3-working", "t3", PHONE, async (p) => { await ready(p); await tab("working")(p); }],
  ["phone-full-todo", "full", PHONE, async (p) => { await ready(p); await tab("next")(p); }],
  ["phone-full-working", "full", PHONE, async (p) => { await ready(p); await tab("working")(p); }],
  ["phone-shipped-pt", "normal", { ...PHONE, language: "pt-BR" }, async (p) => { await ready(p); await tab("done")(p); }],
  ["phone-loading", "loading", PHONE, () => sleep(700)],
];

const browser = await launch(), problems = [];
try {
  for (const [name, scene, how, before, moving] of SHOTS.filter(([name]) => name.includes(only))) {
    const board = await start({ scene, story: false }), p = await browser.page(how);
    try {
      // A page that never loads never says that it is complete: the pictures of the opening only wait for its shape.
      if (scene === "loading") { await p.cdp("Page.navigate", { url: board.url }); await p.until("the shape", () => document.querySelector(".ghost")); }
      else await p.go(board.url);
      await before(p);
      if (scene !== "loading" && !moving) { await p.rest(); await sleep(350); }
      await p.shot(join(out, name + ".png"));
      // Nothing may stick out sideways, and the console has to be clean. A scene that refuses on purpose says so there.
      const wide = await p.run(() => document.documentElement.scrollWidth > innerWidth);
      const said = p.problems.filter((x) => !(["error", "offline"].includes(scene) && /503|Failed to load resource|EventSource/.test(x)));
      if (wide) problems.push(name + ": the page scrolls sideways");
      if (said.length) problems.push(name + ": " + said.join(" | "));
      console.log(name);
    } finally { await p.close(); await board.close(); }
  }
  if (film) for (const dark of [false, true].filter((dark) => (dark ? "film-dark" : "film-light").includes(only))) {
    const folder = join(out, dark ? "film-dark" : "film-light"), board = await start({ scene: "normal" }), p = await browser.page({ width: 1440, height: 810, scale: 1, dark });
    mkdirSync(folder, { recursive: true });
    const frames = [];
    const stop = p.on("Page.screencastFrame", ({ data, metadata, sessionId }) => { frames.push([metadata.timestamp, data]); p.cdp("Page.screencastFrameAck", { sessionId }).catch(() => {}); });
    try {
      await p.go(board.url);
      await ready(p);
      await p.cdp("Page.startScreencast", { format: "jpeg", quality: 92, everyNthFrame: 1 });
      // The person looks on while two cards get ready, approves both at once, and the next card is taken.
      await p.within(20, "two more ready", () => document.querySelectorAll('.column[data-column="ready"] .card').length >= 6);
      await sleep(2400); // the second one lands, and its piece goes home
      await p.click(".approve-all");
      await sleep(3200);
      await p.cdp("Page.stopScreencast");
    } finally { stop(); await p.close(); await board.close(); }
    // The browser sends a frame when something changed. A video wants them evenly: each moment gets the last frame there was.
    const first = frames[0][0], last = frames[frames.length - 1][0];
    let at = 0, n = 0;
    for (let time = first; time <= last; time += 1 / 30) {
      while (at + 1 < frames.length && frames[at + 1][0] <= time) at++;
      writeFileSync(join(folder, String(++n).padStart(4, "0") + ".jpg"), Buffer.from(frames[at][1], "base64"));
    }
    console.log(`${folder}: ${n} frames, ${(last - first).toFixed(1)} s`);
  }
} finally { await browser.close(); }
if (problems.length) { console.error(problems.join("\n")); process.exit(1); }
