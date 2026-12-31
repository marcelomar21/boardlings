// A click is a press and a release. News that redraws the page between the two must not lose it.
import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { launch, sleep } from "./browser.mjs";
import { board } from "./board.mjs";
import { approve, fakeT3, thread } from "./fake-t3.mjs";
import { YOU, mine, todo, lands } from "./scene.mjs"; // `todo`: no card of To do may change place under a finger

let browser;
before(async () => { browser = await launch(); });
after(() => browser.close());

async function scene(t, { threads, connected, ...setup } = {}) {
  const t3 = await fakeT3(threads), b = await board({ t3: t3.origin, ...setup }), p = await browser.page({ still: true });
  t.after(async () => { await p.close(); await b.close(); await t3.close(); });
  if (connected) await approve(b);
  await p.go(b.url);
  await p.until("live", () => document.getElementById("live").dataset.line === "live");
  await p.has(".t3-state", connected ? "Connected" : "Not connected");
  return { t3, b, p };
}
/** Presses on `selector`, lets `news` reach the page by the server, as it always does, and only then releases. */
async function clickDuring(p, selector, news, drawn) {
  await p.rest();
  const { x, y } = await p.spot(selector), mouse = (type, more) => p.cdp("Input.dispatchMouseEvent", { type, x, y, button: "left", clickCount: 1, ...more });
  await mouse("mouseMoved", { button: "none" });
  await mouse("mousePressed");
  await news();
  await p.has(...drawn);
  await mouse("mouseReleased");
}
const opened = (p) => p.until("the panel", () => document.getElementById("drawer").open);

for (const part of [".t3-word", ".t3-state"]) test(`the T3 Code button, pressed on ${part}, when the connection changes`, async (t) => {
  const { b, p } = await scene(t);
  await clickDuring(p, "#t3-open " + part, () => b.ask("POST", "/api/t3/connect"), [".t3-state", "Waiting for approval"]);
  await opened(p);
  await p.has("#t3-now", "Approve in T3 Code");
});

test("the notice, when T3 Code connects", async (t) => {
  const { b, p } = await scene(t);
  await clickDuring(p, "#bar button:last-child", () => b.ask("POST", "/api/t3/connect"), [".t3-state", "Waiting for approval"]);
  await p.until("no example", () => document.getElementById("demo-tag").hidden);
});

/** A card that an agent is working on. `work` changes its step. */
async function atWork(t) {
  const { b, p } = await scene(t, { demo: false }), agent = b.agent("Juniper"), { id } = await b.ask("POST", "/api/cards", { title: "Water the ferns" });
  const work = (step) => agent("POST", `/api/cards/${id}/work`, { step });
  await work("One");
  await p.has(".card .step", "One");
  return { p, work, rest: () => agent("DELETE", `/api/cards/${id}/work`) };
}
test("the title of a card, when its agent says something new", async (t) => {
  const { p, work } = await atWork(t);
  await clickDuring(p, ".card-open", () => work("Two"), [".card .step", "Two"]);
  await opened(p);
});
test("the button that finishes a card, when its agent says something new", async (t) => {
  const { p, work } = await atWork(t);
  await clickDuring(p, ".stamp", () => work("Two"), [".card .step", "Two"]);
  await p.has('.column[data-column="done"] .card', "Water the ferns");
});
test("an agent in the list, when its state changes", async (t) => {
  const { p, rest } = await atWork(t);
  // It stops, and for a moment it keeps its place and its ring: what changes at once is the line of what it does, which now names its card.
  await p.has(".agent-doing", "One");
  await clickDuring(p, ".agent-name", rest, [".agent-doing", "Water the ferns"]);
  await p.has("#filter", "Juniper");
});

test("a space, when the number next to it changes", async (t) => {
  const { b, p } = await scene(t, { demo: false });
  b.command(["space", "new", "Studio"]);
  await p.has("#spaces", "Studio");
  const add = (title) => () => b.ask("POST", "/api/cards?space=studio", { title, column: "you" });
  await add("Choose the paper")(); // the first number makes the button wider; from there on it stays where it is
  await p.has('[data-space="studio"]', "1");
  await clickDuring(p, '[data-space="studio"]', add("Approve the poster"), ['[data-space="studio"]', "2"]);
  await p.until("chosen", () => document.querySelector('[data-space="studio"]').getAttribute("aria-pressed") === "true");
});

test("the button that deletes a comment, when another comment arrives", async (t) => {
  const { b, p } = await scene(t, { demo: false }), { id } = await b.ask("POST", "/api/cards", { title: "Water the ferns" });
  const add = (text) => () => b.ask("POST", `/api/cards/${id}/comments`, { text });
  await add("Twice a week")();
  await p.has(".card .talked", "1");
  await p.click(".card-open");
  await p.has(".talk", "Twice a week");
  await clickDuring(p, ".talk .said .button", add("Not in winter"), [".talk", "Not in winter"]);
  await p.has(".talk .question", "It cannot be undone");
});
test("the button that archives all that is done, when one more is done", async (t) => {
  const { b, p } = await scene(t, { demo: false }), add = (title) => () => b.ask("POST", "/api/cards", { title, column: "done" });
  await add("Water the ferns")();
  await p.has("#column-done .count", "1");
  await p.click(".stored-open");
  await clickDuring(p, "#drawer .actions .button", add("Turn the pots"), ["#column-done .count", "2"]);
  await p.until("the question", () => document.querySelector("#drawer .question"));
});

/** One conversation of T3 Code, and how it gets another title. */
async function conversation(t) {
  const { t3, p } = await scene(t, { demo: false, connected: true, threads: [thread("a", "Title 1", "running")] });
  await p.has(".card", "Title 1");
  return { p, rename: (title) => { t3.threads = [thread("a", title, "running")]; } };
}
test("the filter, when the conversation gets another title", async (t) => {
  const { p, rename } = await conversation(t);
  await p.click(".agent");
  await p.has("#filter", "Title 1");
  // The words before it get no longer, so the button stays where it is.
  await clickDuring(p, "#filter button", () => rename("Title 2"), ["#filter", "Title 2"]);
  await p.until("no filter", () => document.getElementById("filter").hidden);
});
test("the panel of a conversation, when it gets another title", async (t) => {
  const { p, rename } = await conversation(t);
  await p.click(".card-open");
  await clickDuring(p, ".drawer-top button", () => rename("Title 2"), ["#drawer", "Title 2"]);
  await p.until("no panel", () => !document.getElementById("drawer").open);
  assert.deepEqual(p.problems, []);
});

// ---------- a card that changes place between the press and the release ----------
/** Three cards that need the person, at the top of To do, and one that an agent works on: what it says is seen at once, so it tells when the news before it arrived. */
async function places(t, page = {}) {
  const b = await board({ demo: false }), p = await browser.page(page), agent = b.agent("Juniper"), ids = {};
  t.after(async () => { await p.close(); await b.close(); assert.deepEqual(p.problems, []); });
  for (const title of FIRST) { ids[title] = (await b.ask("POST", "/api/cards", { title, column: "you" })).id; await sleep(5); }
  const { id } = await b.ask("POST", "/api/cards", { title: "Mix the paint" });
  await p.go(b.url);
  await p.until("live", () => document.getElementById("live").dataset.line === "live");
  let n = 0;
  const change = (title, what) => b.ask("PATCH", "/api/cards/" + ids[title], what);
  /** Runs `news`, and waits until the page has it. */
  const arrives = async (news) => { await news(); const step = "Step " + ++n; await agent("POST", `/api/cards/${id}/work`, { step }); await p.until(step, (x) => [...document.querySelectorAll(".card .step")].some((e) => e.textContent === x), step); };
  await arrives(() => {});
  if (page.touch) await p.click('.tab[data-view="next"]');
  await p.rest();
  assert.deepEqual([await todo(p), await mine(p)], [FIRST, FIRST]);
  return { b, p, ids, change, arrives };
}
const FIRST = ["Water the ferns", "Turn the pots", "Buy soil"];
const isOpen = (p, title) => p.until("the card, open", (x) => document.getElementById("drawer").open && document.getElementById("field-title").value === x, title);
async function hold(p, title, part = ".card-open") {
  const { x, y } = await p.until("the card", (x, part) => { const e = [...document.querySelectorAll(".card")].find((c) => c.querySelector("h3").textContent === x)?.querySelector(part), r = e?.getBoundingClientRect(); return r && { x: r.left + r.width / 2, y: r.top + r.height / 2 }; }, title, part);
  const mouse = (type, more) => p.cdp("Input.dispatchMouseEvent", { type, x, y, button: "left", clickCount: 1, ...more });
  await mouse("mouseMoved", { button: "none" });
  await mouse("mousePressed");
  return { x, y, mouse, release: () => mouse("mouseReleased") };
}

for (const [name, news, after] of [
  ["goes to another column", ({ change }) => change("Turn the pots", { column: "waiting" }), ["Water the ferns", "Buy soil"]],
  ["gets a date that puts it first", ({ change }) => change("Turn the pots", { due: "2020-01-01" }), null],
  ["has another one put before it", ({ change }) => change("Buy soil", { due: "2020-01-01" }), null],
  ["loses the one above it", ({ change }) => change("Water the ferns", { column: "next" }), ["Turn the pots", "Buy soil"]],
  ["loses the one above it to the bin", ({ b, ids }) => b.ask("DELETE", "/api/cards/" + ids["Water the ferns"]), ["Turn the pots", "Buy soil"]],
]) for (const still of [true, false]) test(`the title of a card that ${name}, ${still ? "without" : "with"} movement`, async (t) => {
  const it = await places(t, { still }), { p } = it, press = await hold(p, "Turn the pots");
  await it.arrives(() => news(it));
  assert.deepEqual(await todo(p), FIRST, "nothing moves under the finger");
  await press.release();
  await isOpen(p, "Turn the pots");
  if (after) await p.until("the news", (x, mine) => JSON.stringify([...document.querySelectorAll(mine)].map((e) => e.querySelector("h3").textContent)) === x, JSON.stringify(after), YOU);

  await p.key("Escape");
  await p.rest();
  await p.run(() => new Promise((ok) => setTimeout(() => { document.activeElement.blur(); ok(); }, 100)));
  if (!after) await p.until("the late one first", (x) => document.querySelector('.column[data-column="next"] h3').textContent === x, name.startsWith("gets") ? "Turn the pots" : "Buy soil");
  if (!after) assert.equal((await mine(p)).length, 3);
});
test("the button that finishes a card, when the card goes to another column", async (t) => {
  const { p, change, arrives } = await places(t, { still: true }), press = await hold(p, "Turn the pots", ".stamp");
  await arrives(() => change("Turn the pots", { column: "waiting" }));
  await press.release();
  await lands(p, "Turn the pots", "done");
});
test("the title of a card, when a rule of the space sends it to another column", async (t) => {
  const { b, p, change, arrives } = await places(t, { still: true });
  await arrives(() => change("Turn the pots", { column: "next", assignee: "Ana", tags: ["needs-ana"] }));
  await lands(p, "Turn the pots", "next");
  await p.rest();
  const press = await hold(p, "Turn the pots");
  await arrives(() => b.ask("PATCH", "/api/rules", { owner: "Ana", personTag: "needs-ana" })); // the page reads the whole board again
  assert.deepEqual(await todo(p), ["Water the ferns", "Buy soil", "Turn the pots"], "it is still last, under the finger");
  await press.release();
  await isOpen(p, "Turn the pots");
  await lands(p, "Turn the pots", "you");
});
test("on a phone, a card that goes to another column under the finger", async (t) => {
  const { b, p, ids, arrives } = await places(t, { width: 390, height: 844, touch: true }), at = await p.spot(".card-open", "Turn the pots");
  await p.cdp("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [at] });
  await arrives(() => b.ask("PATCH", "/api/cards/" + ids["Turn the pots"], { column: "waiting" }));
  assert.deepEqual(await todo(p), FIRST);
  await p.cdp("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
  await isOpen(p, "Turn the pots");
  await lands(p, "Turn the pots", "waiting");
});
for (const [name, end] of [
  ["released outside the window", (p, press) => press.mouse("mouseMoved", { button: "none", buttons: 0, x: press.x + 3 })],
  ["left for another window", (p) => p.run(() => { window.dispatchEvent(new Event("blur")); })],
  ["cancelled", (p) => p.run(() => { window.dispatchEvent(new PointerEvent("pointercancel", { isPrimary: true })); })],
  ["forgotten", () => {}],
]) test(`a press that is ${name} does not hold the news back`, async (t) => {
  const { p, change, arrives } = await places(t, { still: true }), press = await hold(p, "Turn the pots");
  await arrives(async () => { await change("Turn the pots", { column: "waiting" }); await change("Turn the pots", { note: "With care", column: "next" }); await change("Buy soil", { due: "2020-01-01" }); });
  assert.deepEqual(await todo(p), FIRST);
  await end(p, press);
  await lands(p, "Turn the pots", "next");
  await arrives(() => change("Water the ferns", { column: "waiting" }));
  await lands(p, "Water the ferns", "waiting");
  assert.equal(await p.run(() => document.getElementById("drawer").open), false);
});
test("a card that is dragged while another one leaves lands where it is dropped", async (t) => {
  const { p, change, arrives } = await places(t), press = await hold(p, "Turn the pots"), to = await p.run(() => { const r = document.querySelector('.column[data-column="working"]').getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + 80 }; });
  await press.mouse("mouseMoved", { buttons: 1, x: press.x + 40 });
  await arrives(() => change("Water the ferns", { column: "next" }));
  assert.deepEqual(await todo(p), FIRST);
  await press.mouse("mouseMoved", { buttons: 1, ...to });
  await press.mouse("mouseReleased", to);
  await lands(p, "Turn the pots", "working");
  await lands(p, "Water the ferns", "next");
  await p.rest();
});
