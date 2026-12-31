// A made-up board, to look at the page without building the program. It serves web/ with the headers of the real one, answers the API
// with invented data and plays a short story over the live line. Nothing is stored, and it listens on 127.0.0.1 only.
//   node web-proof/board.mjs [scene] [--port 4750] [--still]
//   scenes: normal · t3 (conversations only: no progress, no sentence of their own) · full · empty · error · offline · loading
// `--still` leaves the story out. Opening /proof/<scene> in the browser changes the scene of a running one.
import { createServer } from "node:http";
import { readFile } from "node:fs/promises";
import { join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const WEB = fileURLToPath(new URL("../web/", import.meta.url));
const CSP = "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; font-src 'self'; connect-src 'self'; manifest-src 'self'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'";
const SHIELD = { "content-security-policy": CSP, "x-content-type-options": "nosniff", "x-frame-options": "DENY", "referrer-policy": "no-referrer", "cross-origin-resource-policy": "same-origin", "cross-origin-opener-policy": "same-origin" };
const KINDS = { html: "text/html; charset=utf-8", js: "text/javascript; charset=utf-8", css: "text/css; charset=utf-8", svg: "image/svg+xml" };
export const SCENES = ["normal", "t3", "full", "empty", "error", "offline", "loading"];

// ---------- invented data ----------
const ago = (minutes) => new Date(Date.now() - minutes * 60000).toISOString();
const card = (id, title, column, more = {}) => ({
  id, source: "you", title, note: "", column, project: null, link: null, pulls: [], agent: null, reason: null, machine: null, lostSince: null, readOnly: false,
  createdAt: ago(900), updatedAt: ago(4), doneAt: column === "done" ? ago(40) : null, version: 1, ...more,
});
const pull = (n, state) => ({ url: "https://example.com/corner-shop/pull/" + n, state });
/** A conversation of T3 Code: a mirror that says who is on it and nothing of how far it is. */
const talk = (id, title, column, more = {}) => card("t3-" + id, title, column, { source: "t3", readOnly: true, project: "corner-shop", link: "https://example.com/threads/" + id, ...more });
const RULES = { owner: null, personTag: null, asks: [{ id: "deliver", name: "What to deliver", example: "", own: false }], proof: false, hiddenTags: [] };
const T3_OFF = { state: "not_found", origin: null, since: null, threads: 0, message: null, code: null };
const T3_ON = { state: "connected", origin: "http://127.0.0.1:3773", since: ago(300), threads: 0, message: null, code: null };

/** The last 24 hours. `gaps`: hours ago of which there is no record, because the board was not running. */
function pulse(working, shipped, gaps = []) {
  const start = new Date();
  start.setMinutes(0, 0, 0);
  return Array.from({ length: 24 }, (_, i) => {
    const back = 23 - i, there = !gaps.includes(back);
    return { at: new Date(start.getTime() - back * 3600000).toISOString(), working: there ? working[i % working.length] : null, shipped: there ? shipped[i % shipped.length] : null };
  });
}
const DAY = [[0, 0, 0, 0, 0, 1, 2, 3, 3, 4, 5, 4, 3, 4, 5, 5, 4, 3, 2, 3, 4, 3, 3, 3], [0, 0, 0, 0, 0, 0, 1, 2, 1, 3, 2, 4, 1, 2, 3, 5, 2, 2, 1, 1, 3, 2, 1, 2]];

function normal() {
  const team = { maple: ["Maple", "codex"], comet: ["Comet", "claude"], biscuit: ["Biscuit", "opencode"], orbit: ["Orbit", "cursor"], juniper: ["Juniper", "claude"] };
  const who = (id, state, step, more = {}) => ({ id: "crew-" + id, name: team[id][0], kind: team[id][1], model: null, state, step, ...more });
  const cards = [
    card("c-1", "Pick the welcome message for new accounts", "you", { why: "only_you", assignee: "Ana", tags: ["needs-ana", "copy"], due: new Date().toISOString().slice(0, 10), project: "storefront", comments: 2 }),
    card("c-2", "Make a sign for the door", "you", { for: "agent", missing: ["deliver"], project: "workshop" }),
    card("c-3", "Add a dark theme to the settings page", "next", { for: "agent", brief: { deliver: "A dark palette that follows the system." }, project: "storefront", tags: ["design"] }),
    card("c-4", "Export invoices as CSV", "next", { for: "agent", brief: { deliver: "A CSV file for each month." }, project: "corner-shop", createdAt: ago(1200) }),
    card("c-5", "Shrink the home page images", "next", { for: "agent", brief: { deliver: "The same pictures, at a third of the weight." }, project: "storefront", createdAt: ago(700) }),
    card("c-6", "Write the release notes for version 2.4", "next", { project: "field-guide", due: "2099-04-12", createdAt: ago(600) }),
    card("c-7", "Remove the old login screen", "next", { project: "storefront", createdAt: ago(500) }),
    card("c-8", "Fix the checkout test that fails on Mondays", "working", { source: "agent", project: "corner-shop", pulls: [pull(41, "open")], agent: who("maple", "working", "Comparing the two time zones", { progress: 55, since: ago(26) }) }),
    card("c-9", "Make search ignore accents", "working", { source: "agent", project: "field-guide", agent: who("comet", "working", "Adding the last rule", { progress: 85, since: ago(48) }) }),
    talk("a1", "Speed up the product list", "working", { agent: { id: "t3-a1", name: "Claude", kind: "claudeAgent", model: "claude-opus-5-6", state: "working", step: "", since: ago(12) } }),
    card("c-10", "Update the image library", "waiting", { source: "agent", project: "storefront", waitingFor: "the full test run", agent: who("biscuit", "waiting", "Tests are running") }),
    card("c-11", "Rename the settings page?", "you", { source: "agent", project: "storefront", reason: "input", agent: who("orbit", "waiting", "“Settings”, or “Preferences” as in the menu?") }),
    card("c-12", "Show the delivery date on the order page", "done", { ready: true, source: "agent", project: "corner-shop", result: "The date shows on 3 pages · tests pass", pulls: [pull(39, "merged")], doneAt: ago(18) }),
    card("c-13", "Tidy the test folder", "done", { ready: true, source: "agent", project: "corner-shop", proof: "Ran the suite twice: 212 tests pass, none skipped.", doneAt: ago(34) }),
    card("c-14", "Nightly backup check", "done", { ready: true, source: "agent", project: "storefront", pulls: [pull(36, "merged"), pull(37, "merged")], doneAt: ago(52) }),
    talk("a2", "Compare two ways to cache the product list", "done", { ready: true, doneAt: ago(75) }),
    // Shipped is in the order of the approvals. One card was finished the day before and approved a while ago; two are from before
    // there were approvals, and only say when they were finished.
    card("c-15", "Draw the beds by season", "done", { project: "garden-planner", result: "4 plans, one for each season", doneAt: ago(95), approvedAt: ago(90) }),
    card("c-16", "Import the seed list", "done", { project: "seed-catalog", result: "312 seeds in, 4 without a name", doneAt: ago(140), approvedAt: ago(120) }),
    card("c-17", "Retry the print jobs that jam", "done", { project: "print-queue", proof: "https://example.com/print-queue/runs/88", pulls: [pull(31, "merged")], doneAt: ago(190), approvedAt: ago(185) }),
    card("c-18", "Pick the paper size", "done", { project: "print-queue", result: "A4, matte, 200 g", doneAt: ago(260) }),
    card("c-19", "Call the printer shop", "done", { project: "workshop", doneAt: ago(330) }),
    card("c-20", "Order the ink", "done", { project: "workshop", proof: "It arrived on Monday.", doneAt: ago(1700), approvedAt: ago(25) }),
    talk("r1", "Which units for the spacing?", "done", { resting: true, doneAt: ago(400) }),
    talk("r2", "Sketch the autumn poster", "done", { resting: true, doneAt: ago(900) }),
  ];
  const agents = cards.filter((x) => x.agent).map((x) => ({ ...x.agent, card: x.id, seenAt: ago(1) }));
  agents.push({ ...who("juniper", "idle", ""), card: null, seenAt: ago(3) });
  // The story: somebody free takes the next card, the work goes on, two cards get ready. Approving is up to whoever looks.
  const step = (id, progress, words) => (b) => b.work(id, { progress, step: words });
  const story = [
    [900, (b) => b.take("c-4", who("juniper", "working", "Reading the invoice format", { progress: 6 }))],
    [2700, step("c-8", 68, "Running the test 200 times")],
    [3300, step("c-9", 100, "Checking the last rule")],
    [3900, step("c-4", 34, "Writing the columns")],
    [4600, (b) => b.ready("c-9", { result: "“cafe” finds “café” · 14 tests pass" })],
    [5700, step("c-4", 71, "Checking three formats")],
    [6400, step("c-8", 84, "Writing down the cause")],
    [7000, step("c-4", 100, "Checking three formats")],
    [7600, (b) => b.ready("c-4", { result: "One CSV for each month · 3 formats checked", pulls: [pull(42, "merged")] })],
    [12500, (b) => b.take("c-5", who("comet", "working", "Measuring the page", { progress: 4 }))],
  ];
  return { spaces: [{ id: "main", name: null }], cards: { main: cards }, agents: { main: agents }, t3: { ...T3_ON, threads: 4 }, rules: { main: { ...RULES, owner: "Ana", personTag: "needs-ana" } }, hours: pulse(...DAY, [19, 18, 17]), story };
}

/** Only conversations of T3 Code: the case most boards are in. Nobody says how far it is, and no card has a sentence of its own. */
function t3() {
  const on = (id, model, state, since) => ({ id: "t3-" + id, name: model.startsWith("gpt") ? "Codex" : "Claude", kind: model.startsWith("gpt") ? "codex" : "claudeAgent", model, state, step: "", ...(since && { since: ago(since) }) });
  const cards = [
    talk("b1", "Make the importer resume after a crash", "working", { agent: on("b1", "claude-opus-5-6", "working", 41), pulls: [pull(41, "open")] }),
    talk("b2", "Speed up the product list", "working", { agent: on("b2", "claude-sonnet-5-6", "working", 12), project: "storefront" }),
    talk("b3", "Find out why the nightly export is slow", "working", { agent: on("b3", "gpt-5.1-codex", "working", 187), project: "storefront" }),
    talk("b4", "Sort the seed catalog by sowing month", "working", { agent: on("b4", "claude-opus-5-6", "working"), project: "seed-catalog" }),
    talk("b5", "Rename the settings page?", "you", { reason: "input", agent: on("b5", "claude-sonnet-5-6", "waiting"), project: "storefront" }),
    talk("b6", "Nightly backup check", "you", { reason: "failed", agent: on("b6", "gpt-5.1-codex", "idle") }),
    talk("b7", "Run the full test suite on the new image library", "waiting", { reason: "background", agent: on("b7", "claude-opus-5-6", "waiting"), project: "storefront" }),
    talk("b8", "Tidy the test folder", "done", { ready: true, pulls: [pull(39, "merged")], doneAt: ago(14) }),
    talk("b9", "Compare two ways to cache the product list", "done", { ready: true, doneAt: ago(47) }),
    talk("b10", "Draw the beds by season", "done", { ready: true, project: "garden-planner", pulls: [pull(12, "merged"), pull(13, "merged")], doneAt: ago(63) }),
    talk("b11", "Import the seed list", "done", { project: "seed-catalog", pulls: [pull(9, "merged")], doneAt: ago(120) }),
    talk("b12", "Retry the print jobs that jam", "done", { project: "print-queue", doneAt: ago(200) }),
    talk("b13", "Pick the paper size", "done", { project: "print-queue", doneAt: ago(300) }),
    talk("b14", "Which units for the spacing?", "done", { resting: true, doneAt: ago(400) }),
    talk("b15", "Sketch the autumn poster", "done", { resting: true, doneAt: ago(700) }),
    talk("b16", "Try a smaller font on the labels", "done", { resting: true, doneAt: ago(1500) }),
    card("c-1", "Call the printer shop", "next", { note: "Ask about the matte paper.", project: "workshop" }),
    card("c-2", "Buy soil for the balcony", "next", { project: "home" }),
    card("c-3", "Pick a color for the hallway", "you", { project: "home" }),
  ];
  const agents = cards.filter((x) => x.agent).map((x) => ({ ...x.agent, card: x.id, seenAt: ago(1) }));
  const story = [
    [900, (b) => b.add(talk("b17", "Draft the changelog for version 3.1", "working", { agent: on("b17", "claude-opus-5-6", "working"), project: "field-guide", createdAt: ago(0), updatedAt: ago(0) }))],
    [3200, (b) => b.change("t3-b2", { column: "you", reason: "input" }, "waiting")],
    [6000, (b) => b.change("t3-b2", { column: "working", reason: null }, "working")],
    [7600, (b) => b.ready("t3-b1", { pulls: [pull(41, "merged")] })],
  ];
  return { spaces: [{ id: "main", name: null }], cards: { main: cards }, agents: { main: agents }, t3: { ...T3_ON, threads: 16 }, rules: { main: RULES }, hours: pulse(...DAY, [20, 19, 18, 17, 9]), story };
}

/** What a board looks like after months: three spaces, long titles, many of everything. */
function full() {
  let seed = 7;
  const pick = (list) => list[(seed = (seed * 1103515245 + 12345) & 0x7fffffff) % list.length];
  const VERBS = ["Fix", "Draw", "Measure", "Rewrite", "Check", "Translate", "Sort", "Rename", "Compare", "Shrink", "Tidy", "Test", "Plan", "Count", "Label"];
  const THINGS = ["the checkout page", "the seed catalog", "the print queue", "the opening hours", "the invoice export", "the welcome message", "the search index", "the product list", "the autumn poster", "the back wall", "the test folder", "the image library", "the order page", "the settings page", "the delivery dates"];
  const TAILS = ["", "", "", " on a phone", " before the fair", " for the new shop", ", and write down what changed so that the next person does not have to ask again", " in both languages"];
  const PROJECTS = ["corner-shop", "storefront", "field-guide", "garden-planner", "seed-catalog", "print-queue", "workshop"];
  const title = () => `${pick(VERBS)} ${pick(THINGS)}${pick(TAILS)}`;
  const LONG = "Compare the three printers by price, by delivery time and by how the matte paper looks under the shop lights at night";
  const spaces = [{ id: "main", name: "Home" }, { id: "studio", name: "Studio" }, { id: "garden", name: "Garden" }], cards = { main: [], studio: [], garden: [] }, agents = { main: [], studio: [], garden: [] };
  const put = (n, make) => { for (let i = 0; i < n; i++) { const space = spaces[i % 3].id, c = make(i, space); cards[space].push(c); if (c.agent) agents[space].push({ ...c.agent, card: c.id, seenAt: ago(1) }); } };
  const model = (i) => ["claude-opus-5-6", "claude-sonnet-5-6", "gpt-5.1-codex"][i % 3];
  const mirror = (i, state, since) => ({ id: "t3-f" + i, name: i % 3 === 2 ? "Codex" : "Claude", kind: i % 3 === 2 ? "codex" : "claudeAgent", model: model(i), state, step: "", ...(since && { since: ago(since) }) });
  const NAMES = ["Maple", "Comet", "Biscuit", "Orbit", "Juniper", "Pebble", "Thistle", "Quill"];
  put(122, (i) => card("n-" + i, i === 1 ? LONG : title(), "next", { project: pick(PROJECTS), createdAt: ago(3000 - i), ...(i % 4 === 0 && { for: "agent", brief: { deliver: "As the title says." } }), ...(i % 9 === 0 && { tags: ["paper", "size-a4", "autumn"] }), ...(i % 11 === 0 && { due: "2099-05-0" + (1 + (i % 9)) }) }));
  put(48, (i) => card("y-" + i, title(), "you", { project: pick(PROJECTS), createdAt: ago(5000 - i), ...(i % 3 === 0 ? { why: "only_you", assignee: "Ana", tags: ["needs-ana"] } : i % 3 === 1 ? { for: "agent", missing: ["deliver"] } : {}), ...(i % 5 === 0 && { due: "2026-01-0" + (1 + (i % 9)) }) }));
  put(8, (i) => card("w-" + i, i === 0 ? LONG : title(), "working", { source: "agent", project: pick(PROJECTS), createdAt: ago(900 - i), agent: { id: "crew-" + i, name: NAMES[i], kind: "claude", model: null, state: "working", step: ["Reading what is there", "Trying the short way", "Running the tests", "Writing it down"][i % 4], progress: [12, 35, 48, 61, 77, 83, 90, 97][i], since: ago(10 + i * 9) }, ...(i === 0 && { pulls: [pull(51, "merged"), pull(52, "merged"), pull(53, "open"), pull(54, "open"), pull(55, "closed")] }) }));
  put(12, (i) => talk("f" + i, title(), "working", { project: pick(PROJECTS), createdAt: ago(800 - i), agent: mirror(i, "working", i % 4 === 3 ? 0 : 6 + i * 23) }));
  put(30, (i) => talk("f" + (20 + i), title() + "?", "you", { project: pick(PROJECTS), createdAt: ago(700 - i), reason: i % 4 === 3 ? "failed" : "input", agent: mirror(20 + i, "waiting") }));
  put(4, (i) => talk("f" + (80 + i), title(), "waiting", { project: pick(PROJECTS), createdAt: ago(600 - i), reason: "background", agent: mirror(80 + i, "waiting") }));
  put(3, (i) => card("q-" + i, title(), "waiting", { project: pick(PROJECTS), waitingFor: ["Rui", "the printer shop", "the landlord"][i] }));
  put(14, (i) => card("r-" + i, title(), "done", { ready: true, source: "agent", project: pick(PROJECTS), doneAt: ago(8 + i * 11), ...(i % 3 === 0 ? { result: ["212 tests pass", "3 pages changed, both languages", "Half the weight, same pictures", "No change needed", "Sent to the printer"][i % 5] } : i % 3 === 1 ? { pulls: [pull(60 + i, "merged")] } : {}) }));
  put(600, (i) => card("d-" + i, title(), "done", { project: pick(PROJECTS), doneAt: ago(25 + i * 37), ...(i % 5 && { approvedAt: ago(22 + i * 37) }), ...(i % 2 === 0 && { result: ["Done as asked", "Checked on a phone", "Merged and released"][i % 3] }) }));
  put(9, (i) => talk("z" + i, title(), "done", { resting: true, doneAt: ago(300 + i * 90) }));
  for (const [i, name] of ["Fern", "Sorrel", "Tansy"].entries()) agents[spaces[i].id].push({ id: "crew-idle-" + i, name, kind: "claude", model: null, state: "idle", step: "", card: null, seenAt: ago(9) });
  return { spaces, cards, agents, t3: { ...T3_ON, threads: 37 }, rules: { main: { ...RULES, owner: "Ana", personTag: "needs-ana" }, studio: RULES, garden: RULES }, hours: pulse([9, 12, 14, 17, 20, 19, 16, 18, 20, 15, 11, 8], [2, 5, 3, 7, 4, 6, 9, 3, 5, 8, 4, 2], [3]), story: [] };
}
const nothing = () => ({ spaces: [{ id: "main", name: null }], cards: { main: [] }, agents: { main: [] }, t3: T3_OFF, rules: { main: RULES }, hours: null, story: [] });
const MAKE = { normal, t3, full, empty: nothing, error: nothing, offline: normal, loading: nothing };

// ---------- the board ----------
export async function start({ scene = "normal", port = 0, story = true } = {}) {
  let name, it, seq, lines = new Set(), timers = [], playing = false, approved = 0;
  const knobs = { pulse: 0, approve: 0 }; // `approve`: the status an approval fails with. `pulse`: the status the last 24 hours answer with instead of the numbers, for a look at a board that fails there
  const clear = () => { for (const timer of timers.splice(0)) clearTimeout(timer); playing = false; };
  function set(to) {
    clear();
    approved = 0;
    name = to;
    it = MAKE[to]();
    seq = Object.fromEntries(it.spaces.map((x) => [x.id, 100]));
    for (const line of lines) line.end();
    lines = new Set();
  }
  set(SCENES.includes(scene) ? scene : "normal");

  const find = (id, space = "main") => it.cards[space]?.find((x) => x.id === id);
  /** The last 24 hours, with what was approved since this board started in the hour that is running. */
  const hours = () => it.hours && it.hours.map((slot, i, all) => (i === all.length - 1 && slot.shipped !== null ? { ...slot, shipped: Math.max(0, slot.shipped + approved) } : slot));
  function emit(space, event) {
    const full = { seq: ++seq[space], at: new Date().toISOString(), space, ...event };
    for (const line of lines) line.write(`event: change\nid: ${space}:${full.seq}\ndata: ${JSON.stringify(full)}\n\n`);
  }
  /** Writes the agent that is on a card, or that left it, in the list too. */
  function crew(space, worker, cardId) {
    const list = it.agents[space], at = list.findIndex((x) => x.id === worker.id), now = { ...worker, card: cardId, seenAt: new Date().toISOString() };
    if (at < 0) list.push(now); else list[at] = now;
    return now;
  }
  const touch = (c, changes) => Object.assign(c, changes, { version: c.version + 1, updatedAt: new Date().toISOString() });
  // What the story does, each as the event the real board would send.
  const play = {
    take(id, worker) { const c = find(id); if (!c || c.column !== "next") return; touch(c, { column: "working", agent: { ...worker, state: "working", since: new Date().toISOString() } }); emit("main", { type: "moved", card: c, before: { column: "next" }, agent: crew("main", c.agent, id) }); },
    work(id, changes) { const c = find(id); if (!c?.agent || c.column !== "working") return; touch(c, { agent: { ...c.agent, ...changes } }); emit("main", { type: "progress", card: c, agent: crew("main", c.agent, id) }); },
    ready(id, more) {
      const c = find(id);
      if (!c || c.column === "done") return;
      const worker = c.agent, mirror = c.source === "t3";
      touch(c, { column: "done", ready: true, agent: null, reason: null, doneAt: new Date().toISOString(), ...more });
      // A conversation that ended has no agent any more. An agent of the board stays, free for the next card.
      if (worker && mirror) { it.agents.main = it.agents.main.filter((x) => x.id !== worker.id); emit("main", { type: "done", card: c, before: { column: "working" } }); emit("main", { type: "agent_gone", id: worker.id }); }
      else emit("main", { type: "done", card: c, before: { column: "working" }, ...(worker && { agent: crew("main", { ...worker, state: "idle", step: "", progress: undefined, since: undefined }, null) }) });
    },
    /** Any change to a card that leaves it where it is: other words, another result. `agent` changes who is on it. */
    set(id, changes, agent) { const c = find(id); if (!c) return; touch(c, { ...changes, ...(agent && c.agent && { agent: { ...c.agent, ...agent } }) }); emit("main", { type: "edited", card: c, ...(c.agent && { agent: crew("main", c.agent, id) }) }); },
    add(c) { it.cards.main.push(c); emit("main", { type: "created", card: c, ...(c.agent && { agent: crew("main", c.agent, c.id) }) }); },
    change(id, changes, state) { const c = find(id); if (!c) return; touch(c, { ...changes, agent: c.agent && { ...c.agent, state } }); emit("main", { type: "moved", card: c, ...(c.agent && { agent: crew("main", c.agent, id) }) }); },
  };
  /** The story starts when the first page listens, so that page sees all of it. */
  function begin() {
    if (playing || !story || !it.story.length) return;
    playing = true;
    for (const [after, act] of it.story) timers.push(setTimeout(() => act(play), after));
  }

  const board = () => ({
    seq: { ...seq }, now: new Date().toISOString(), locked: false, list: "proof",
    spaces: it.spaces.map((x) => ({ ...x, demo: false, broken: false })),
    cards: it.spaces.flatMap(({ id }) => it.cards[id].map((c) => ({ ...c, space: id }))),
    agents: it.spaces.flatMap(({ id }) => it.agents[id].map((a) => ({ ...a, space: id }))),
    t3: it.t3, rules: it.rules, leftOut: Object.fromEntries(it.spaces.map((x) => [x.id, []])),
  });
  const send = (res, status, body, more = {}) => { res.writeHead(status, { ...SHIELD, "cache-control": "no-store", "content-type": "application/json", ...more }); res.end(body === undefined ? "" : JSON.stringify(body)); };
  const fail = (res, status, error) => send(res, status, { error, message: "The made-up board says no." });
  const read = (req) => new Promise((ok) => { let text = ""; req.on("data", (d) => { text += d; if (text.length > 65536) req.destroy(); }); req.on("end", () => { try { ok(JSON.parse(text || "{}")); } catch { ok(null); } }); });
  /** Approves, or takes the approval away. A card that is not there, or not done, is left as it is. */
  function approve(space, ids, back) {
    const changed = [], at = new Date().toISOString(); // one moment for all that were approved together
    for (const asked of Array.isArray(ids) ? ids : []) {
      // Of every space at once, an id has its space in front.
      const cut = space === "all" ? String(asked).indexOf("/") : -1, home = cut < 0 ? space : asked.slice(0, cut), c = find(asked.slice(cut + 1), home);
      if (!c || c.column !== "done" || c.resting || !!c.ready === back) continue;
      touch(c, { ready: back || undefined, approvedAt: back ? undefined : at });
      approved += back ? -1 : 1;
      changed.push({ ...c, space: home });
      emit(home, { type: "moved", card: c, before: { column: "done" } });
    }
    return changed;
  }

  const server = createServer(async (req, res) => {
    const url = new URL(req.url, "http://" + req.headers.host), path = url.pathname, space = url.searchParams.get("space") || "main", write = req.method !== "GET" && req.method !== "HEAD";
    // The guard of the real board, in short: our own name, our own origin, and a header that a form cannot send.
    if (!/^(127\.0\.0\.1|localhost):\d+$/.test(req.headers.host || "") || (req.headers.origin && req.headers.origin !== "http://" + req.headers.host) || req.headers["sec-fetch-site"] === "cross-site") return fail(res, 403, "forbidden");
    if (path.startsWith("/proof/") && SCENES.includes(path.slice(7))) { set(path.slice(7)); res.writeHead(302, { ...SHIELD, location: "/" }); return res.end(); }
    if (path === "/health") return send(res, 200, { ok: true, version: "proof", scene: name });
    if (!path.startsWith("/api/")) {
      const file = path === "/" ? "index.html" : path.slice(1);
      if (write || !/^[\w-]+\.(html|js|css|svg)$/.test(file)) return fail(res, 404, "not_found");
      try { const body = await readFile(join(WEB, file)); res.writeHead(200, { ...SHIELD, "cache-control": "no-store", "content-type": KINDS[file.split(".").pop()] }); return res.end(body); }
      catch { return fail(res, 404, "not_found"); }
    }
    if (write && req.headers["x-boardlings"] !== "1") return fail(res, 403, "forbidden");
    if (name === "loading" && path === "/api/board") return; // never answers: the page keeps opening
    if (name === "error") return fail(res, 503, "busy");
    if (space !== "all" && !it.cards[space]) return fail(res, 404, "no_space");
    const body = write ? await read(req) : null, [, , what, id, part] = path.split("/").map(decodeURIComponent);
    if (write && !body) return fail(res, 400, "bad_json");
    if (path === "/api/board") return send(res, 200, board());
    if (path === "/api/live") {
      if (name === "offline") return fail(res, 503, "busy");
      res.writeHead(200, { ...SHIELD, "cache-control": "no-store", "content-type": "text/event-stream" });
      res.write(": listening\n\n");
      lines.add(res);
      req.on("close", () => lines.delete(res));
      return begin();
    }
    if (path === "/api/pulse") return knobs.pulse ? fail(res, knobs.pulse, knobs.pulse === 404 ? "not_found" : "busy") : send(res, 200, { hours: hours() });
    if (path === "/api/approve" && knobs.approve) return fail(res, knobs.approve, "busy");
    if (path === "/api/approve") return send(res, 200, { cards: approve(space, body.ids, req.method === "DELETE") });
    if (path === "/api/archive") return send(res, 200, req.method === "GET" ? { total: 0, cards: [] } : { archived: 0 });
    if (path === "/api/rules") return send(res, 200, it.rules[space] || RULES);
    if (path === "/api/t3/projects") return send(res, 200, { projects: [], machines: [], leftOut: 0, leaveOut: { titles: [], onlyLive: false, conversations: 0 } });
    if (path === "/api/doors") return send(res, 200, { doors: [] });
    if (what === "cards" && !id && req.method === "POST") {
      const c = card("new-" + (seq[space] + 1), String(body.title || "Untitled").slice(0, 200), ["you", "next", "working", "waiting", "done"].includes(body.column) ? body.column : "next", { note: body.note || "", project: body.project || null, createdAt: new Date().toISOString() });
      it.cards[space].push(c);
      emit(space, { type: "created", card: c });
      return send(res, 200, c);
    }
    const c = what === "cards" && find(id, space);
    if (!c) return fail(res, 404, "not_found");
    if (part === "comments") return send(res, 200, req.method === "GET" ? { comments: [] } : { id: 1, at: new Date().toISOString(), who: { kind: "you" }, text: String(body.text || "") });
    if (part === "history") return send(res, 200, { history: [] });
    if (part || req.method === "GET") return send(res, 200, c);
    if (c.readOnly) return fail(res, 409, "read_only");
    if (req.method === "DELETE") { it.cards[space] = it.cards[space].filter((x) => x !== c); emit(space, { type: "removed", id }); return send(res, 200, {}); }
    const { version, ...changes } = body, before = c.column;
    if (version != null && version !== c.version) return fail(res, 409, "stale");
    // Whoever finishes a card by hand has seen it: it is shipped at once.
    const at = changes.column === "done" ? new Date().toISOString() : null;
    touch(c, { ...changes, ...(changes.column && changes.column !== before && { ready: undefined, doneAt: at, approvedAt: at ?? undefined }) });
    emit(space, { type: changes.column && changes.column !== before ? "moved" : "edited", card: c, before: { column: before } });
    send(res, 200, c);
  });
  await new Promise((ok, no) => { server.once("error", no); server.listen(port, "127.0.0.1", ok); });
  return {
    url: "http://127.0.0.1:" + server.address().port,
    scene: () => name,
    /** For a script that looks at the page: does to the board what the story would, as `(play) => play.ready("c-8")`, or turns a knob. */
    tell: (act) => act(play),
    knobs,
    close: () => new Promise((ok) => { clear(); for (const line of lines) line.end(); server.closeAllConnections(); server.close(ok); }),
  };
}

if (import.meta.url === pathToFileURL(process.argv[1] || "").href) {
  const args = process.argv.slice(2), at = args.indexOf("--port"), port = at < 0 ? 4750 : Number(args[at + 1]), scene = args.find((x) => SCENES.includes(x)) || "normal";
  const it = await start({ scene, port, story: !args.includes("--still") });
  console.log(`A made-up board, scene "${scene}": ${it.url}\nOther scenes: ${SCENES.map((x) => it.url + "/proof/" + x).join("  ")}`);
}
