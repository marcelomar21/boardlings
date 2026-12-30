// A click is a press and a release. News that redraws the page between the two must not lose it.
import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { launch } from "./browser.mjs";
import { board } from "./board.mjs";
import { approve, fakeT3, thread } from "./fake-t3.mjs";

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
  await clickDuring(p, ".agent-state span", rest, [".agent-state", "Idle"]);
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
