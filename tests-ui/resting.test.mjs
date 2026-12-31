// The drawer of the conversations that stopped and that nobody closed, on a board with a hundred of them mixed.
import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { launch } from "./browser.mjs";
import { board } from "./board.mjs";
import { approve, fakeT3, piled, thread } from "./fake-t3.mjs";

let browser;
before(async () => { browser = await launch(); });
after(() => browser.close());

const settled = () => ({ settled: true, settledAt: new Date().toISOString() });
async function scene(t, page = {}, threads = piled()) {
  const t3 = await fakeT3(threads), b = await board({ demo: false, t3: t3.origin }), p = await browser.page(page);
  t.after(async () => { await p.close(); await b.close(); await t3.close(); });
  await approve(b);
  for (let i = 0; i < 200 && (await b.ask("GET", "/api/board")).cards.length < threads.length; i++) await new Promise((ok) => setTimeout(ok, 50));
  // Every trip of a card, and where it starts.
  await p.cdp("Page.addScriptToEvaluateOnNewDocument", { source: `window.trips = []; new MutationObserver((all) => { for (const { target } of all) if ("blMoving" in target.dataset) { const { left, top } = target.getBoundingClientRect(); trips.push({ id: target.dataset.id, left, top }); } }).observe(document, { subtree: true, attributeFilter: ["data-bl-moving"] });` });
  await p.go(b.url);
  await p.until("live", () => document.getElementById("live").dataset.line === "live" && document.querySelector(".card, #resting:not([hidden])"));
  const change = (id, status, more = {}) => { const i = t3.threads.findIndex((x) => x.threadId === id); t3.threads[i] = thread(id, t3.threads[i].title, status, more); };
  return { t3, b, p, change };
}
const counts = (p) => p.run(() => Object.fromEntries([["resting", document.querySelector("#resting .count").textContent], ...[...document.querySelectorAll(".column")].map((c) => [c.dataset.column, c.querySelector(".count").textContent])].map(([k, n]) => [k, Number(n)])));
const rows = (p) => p.run(() => [...document.querySelectorAll(".stored-title")].map((e) => e.textContent));
const trips = (p) => p.run(() => window.trips);

test("a hundred conversations: each in its place, with all of them counted", async (t) => {
  const { p } = await scene(t, { still: true });
  assert.deepEqual(await counts(p), { resting: 63, you: 9, next: 0, working: 8, waiting: 5, done: 15 });
  assert.equal(await p.run(() => document.getElementById("resting").getAttribute("aria-label")), "Resting, 63 conversations");

  // Done shows the last ten, newest first, and all of them when asked.
  const done = () => p.run(() => [...document.querySelectorAll("#column-done h3")].map((e) => /\((.*)\)/.exec(e.textContent)[1]));
  const all = Array.from({ length: 15 }, (_, i) => "settled " + (i + 1));
  assert.deepEqual(await done(), all.slice(0, 10));
  await p.click("#column-done .more", "See all (15)");
  assert.deepEqual(await done(), all);

  // The drawer is closed until it is opened. The last to stop comes first, some at a time, and the total is always there.
  assert.equal(await p.run(() => document.getElementById("drawer").open), false);
  await p.click("#resting");
  await p.has("#drawer h2", "Resting");
  await p.has("#drawer [role=status]", "63 conversations in here");
  let titles = await rows(p);
  assert.equal(titles.length, 50);
  assert.deepEqual(titles.slice(0, 3).map((x) => /\((.*)\)/.exec(x)[1]), ["rest 1", "rest 2", "rest 3"]);
  await p.click("#drawer .form > .button", "Show 13 more");
  titles = await rows(p);
  assert.equal(titles.length, 63);
  assert.match(titles[62], /snoozed/, "the oldest is the last");
  assert.equal(await p.run(() => document.activeElement.closest("li").dataset.id), await p.run(() => document.querySelectorAll(".stored > li")[50].dataset.id), "the keyboard goes on from the first new one");
  await p.key("Enter");
  await p.has(".stored-body", "Open conversation");
  assert.deepEqual(p.problems, []);
});

test("a search and a filter say what is in the drawer, and lead to it", async (t) => {
  const { p, change } = await scene(t, { still: true });
  await p.type("#search", "(rest 60)");
  await p.has("#resting-found", "1 conversation found in Resting");
  await p.click("#resting-found button");
  await p.has("#drawer [role=status]", "1 of 63 in here");
  assert.deepEqual((await rows(p)).map((x) => /\((.*)\)/.exec(x)[1]), ["rest 60"]);
  await p.key("Escape"); // the first one empties the search, as in any search field
  await p.has("#drawer [role=status]", "63 conversations in here");
  await p.key("Escape");
  await p.until("closed", () => !document.getElementById("drawer").open);
  await p.type("#search", "(run 1)");
  await p.until("nothing in there", () => document.getElementById("resting-found").hidden);
  await p.type("#search", "");

  // One conversation is all that shows, and it stops: it is still what was asked for.
  await p.click('.agent[data-agent$="t3-run-0"]');
  await p.has("#filter", "(run 1)");
  change("run-0", "completed");
  await p.has("#resting-found", "1 conversation found in Resting");
  await p.has("#filter", "(run 1)");
  await p.click("#resting-found button");
  assert.deepEqual((await rows(p)).map((x) => /\((.*)\)/.exec(x)[1]), ["run 1"]);
  assert.deepEqual(p.problems, []);
});

test("back to work, it comes out of the drawer as any card moves; settled, it goes to Done", async (t) => {
  const { p, change } = await scene(t);
  assert.deepEqual(await trips(p), [], "nobody moves when the page opens");
  const door = await p.run(() => { const { left, top } = document.getElementById("resting").getBoundingClientRect(); return { left, top }; });
  change("rest-30", "running", { createdAt: new Date(Date.now() - 864e5).toISOString() }); // the oldest goes on top, in sight
  await p.has('.column[data-column="working"] .card', "(rest 31)");
  await p.rest();
  const all = await trips(p), trip = all[0];
  assert.deepEqual([...new Set(all.map((x) => x.id))], ["main/t3-rest-30"], "it, and nobody else");
  assert.ok(Math.abs(trip.left - door.left) < 30 && Math.abs(trip.top - door.top) < 30, `it left from ${JSON.stringify(trip)}, and the drawer is at ${JSON.stringify(door)}`);
  assert.ok(await p.run(() => document.querySelector('.card[data-id$="t3-rest-30"] .bl')), "with its character");
  assert.equal((await counts(p)).resting, 62);

  change("rest-31", "completed", settled());
  await p.has('.column[data-column="done"] .card', "(rest 32)");
  await p.rest();
  await p.until("stamped", () => document.querySelector('.card[data-id$="t3-rest-31"][data-bl-outcome="done"]'));
  change("rest-30", "completed");
  await p.until("back in the drawer", () => document.querySelector("#resting .count").textContent === "62" && !document.querySelector('.card[data-id$="t3-rest-30"]'));
  assert.deepEqual(p.problems, []);
});

test("dozens sorted out at once: nobody moves", async (t) => {
  const { t3, p } = await scene(t, {}, Array.from({ length: 40 }, (_, i) => thread("s-" + i, `Conversation ${i}`, "completed", settled())));
  assert.equal(await p.run(() => document.getElementById("resting").hidden), true, "an empty drawer has no door");
  t3.threads = t3.threads.map((x, i) => (i < 30 ? { ...x, settled: false, settledAt: null } : x));
  await p.has("#resting .count", "30");
  await new Promise((ok) => setTimeout(ok, 500));
  assert.deepEqual(await trips(p), []);
  assert.equal(await p.run(() => document.querySelectorAll("[data-bl-moving], [data-bl-busy], .bl-slot").length), 0);
  assert.equal((await counts(p)).done, 10);
});

test("on a phone: the number is in sight, a finger fits, and nothing sticks out", async (t) => {
  const { p, change } = await scene(t, { width: 390, height: 844, touch: true, still: true });
  for (const view of ["next", "working", "ready", "done"]) {
    await p.click(`.tab[data-view="${view}"]`);
    const door = await p.run(() => { const r = document.getElementById("resting").getBoundingClientRect(); return { top: r.top, bottom: r.bottom, height: r.height, count: document.querySelector("#resting .count").getClientRects().length }; });
    assert.ok(door.top >= 0 && door.bottom < 844 && door.height >= 44 && door.count, JSON.stringify(door));
  }
  await p.click("#resting");
  await p.has("#drawer [role=status]", "63 conversations in here");
  await p.click(".stored summary");
  await p.has(".stored-body", "Open conversation");
  assert.ok(await p.run(() => { const d = document.querySelector(".drawer"); return d.scrollWidth <= innerWidth && document.documentElement.scrollWidth <= innerWidth; }));
  // The list follows the board while it is open, and an open row stays open.
  change("rest-1", "running");
  await p.has("#drawer [role=status]", "62 conversations in here");
  assert.equal(await p.run(() => document.querySelectorAll(".stored details[open]").length), 1);
  assert.deepEqual(p.problems, []);
});

test("several machines: each row says where it is, the search finds it by that, and one without contact loses nothing", async (t) => {
  const old = { updatedAt: new Date(Date.now() - 9 * 864e5).toISOString() }, t3 = await fakeT3([thread("a", "Prune the roses", "completed"), thread("b", "Water the ferns", "running")]);
  t3.machines = [{ id: "made-up-attic", label: "Attic", projects: { p1: "attic-lamp" }, threads: [thread("a", "Rewire the lamp", "completed", old), thread("c", "Sweep the floor", "completed", old)] }];
  const b = await board({ demo: false, t3: t3.origin }), p = await browser.page({ still: true, width: 390, height: 844, touch: true });
  t.after(async () => { await p.close(); await b.close(); await t3.close(); });
  await approve(b);
  await p.go(b.url);
  await p.has("#resting .count", "3");
  await p.type("#search", "attic");
  await p.has("#resting-found", "2 conversations found in Resting");
  await p.click("#resting-found button");
  await p.has("#drawer [role=status]", "2 of 3 in here");
  const hints = () => p.run(() => [...document.querySelectorAll(".stored summary .hint")].map((e) => e.textContent));
  assert.ok((await hints()).every((x) => x.includes("attic-lamp · Attic · stopped")), String(await hints()));
  await p.type("#resting-search", "this computer");
  await p.has("#drawer [role=status]", "1 of 3 in here");
  assert.match((await hints())[0], /This computer/);
  await p.type("#resting-search", "attic");
  await p.click(".stored summary");
  await p.has(".stored-body .facts", "Attic");
  t3.machines[0].up = false;
  await p.within(60, "no contact, and still there", () => { const all = [...document.querySelectorAll(".stored summary .hint")]; return all.length === 2 && all.every((e) => e.textContent.includes("No contact since")); });
  await p.has(".stored-body .facts", "No contact since");
  assert.equal(await p.run(() => document.querySelectorAll(".stored details[open]").length), 1);
  assert.equal((await counts(p)).resting, 3);
  assert.ok(await p.run(() => document.querySelector(".drawer").scrollWidth <= innerWidth));
  assert.deepEqual(p.problems, []);
});
