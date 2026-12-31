// Whoever opens the board sees somebody at work, without scrolling, and nothing dances because of it.
import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { launch, sleep } from "./browser.mjs";
import { approve, fakeT3, thread } from "./fake-t3.mjs";
import { PHONE, YOU, WAITING, scenes, closed, fits } from "./scene.mjs";

let browser;
before(async () => { browser = await launch(); });
after(() => browser.close());
const scene = scenes(() => browser);
const COMPUTER = { width: 1600, height: 850 };

const names = Array.from({ length: 9 }, (_, i) => "Old card " + (i + 1));
/** Nine old cards that nobody is on, conversations that wait or need the person, and the only one at work, which came last. */
async function crowd(t, page, more = []) {
  const t3 = await fakeT3([]);
  t.after(() => t3.close());
  const { b, p } = await scene(t, { t3: t3.origin, page });
  for (const title of names) { await b.ask("POST", "/api/cards", { title, column: "working", note: "Nobody has touched this one for weeks, and it takes a few lines.", tags: ["paper", "garden"] }); await sleep(3); }
  await b.ask("POST", "/api/cards", { title: "Waits for the shop", column: "waiting", waitingFor: "Rui" });
  await sleep(3);
  const at = (minutes) => ({ createdAt: new Date(Date.now() + minutes * 6e4).toISOString() }), background = { pendingBackgroundTasks: [{ taskId: "a" }] };
  t3.threads = [
    ...["Ask about the paper", "Choose the color of the door", "Which size?"].map((title, i) => thread("ask-" + i, title, i ? "running" : "failed", { waitingForInput: i > 0, ...at(1) })),
    ...["Copy the photos", "Build the catalog", "Check the links", "Count the boxes"].map((title, i) => thread("wait-" + i, title, "waiting", { ...background, ...at(2) })),
    thread("last", "Water the seeds at dawn", "running", at(3)), ...more,
  ];
  await approve(b);
  await p.has("#agent-list", "Water the seeds at dawn");
  await p.until("all of them", (n) => document.querySelectorAll(".card").length === n, 18 + more.length);
  await p.rest();
  return { t3, b, p };
}
/** The pieces at work that are whole on the screen, with nothing over them, and whether they move. */
const atWork = (p) => p.run(async () => {
  const found = [...document.querySelectorAll('.bl[data-state="working"]')].filter((e) => {
    const r = e.getBoundingClientRect();
    let box = { left: 0, top: 0, right: innerWidth, bottom: innerHeight };
    for (let up = e.parentElement; up && up !== document.body; up = up.parentElement) if (getComputedStyle(up).overflowX !== "visible") { const c = up.getBoundingClientRect(); box = { left: Math.max(box.left, c.left), top: Math.max(box.top, c.top), right: Math.min(box.right, c.right), bottom: Math.min(box.bottom, c.bottom) }; }
    const over = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
    return r.width && r.left >= box.left && r.top >= box.top && r.right <= box.right && r.bottom <= box.bottom && e.closest(".agent, .card").contains(over);
  });
  const pose = (e) => getComputedStyle(e.querySelector(".bl-rig")).transform, first = found.map(pose);
  await new Promise((ok) => setTimeout(ok, 300));
  return found.map((e, i) => ({ in: e.closest(".card") ? "card" : "list", size: Math.round(e.getBoundingClientRect().width), moves: pose(e) !== first[i], running: e.getAnimations({ subtree: true }).some((a) => a.playState === "running") }));
});
const still = (p) => p.run(() => [scrollX, scrollY, document.getElementById("agent-list").scrollLeft, document.getElementById("agents").scrollTop]);
const cards = (p, column) => p.run((c) => [...document.querySelectorAll(`.column[data-column="${c}"] .card h3`)].map((x) => x.textContent), column);
const agents = (p) => p.run(() => [...document.querySelectorAll(".agent-name")].map((x) => x.textContent));
/** Writes down every order that the page shows from here on. */
const watch = (p) => p.run(() => {
  const look = () => JSON.stringify([[...document.querySelectorAll('.column[data-column="working"] .card h3')].map((x) => x.textContent), [...document.querySelectorAll(".agent")].map((x) => x.dataset.agent)]);
  window.orders = [look()];
  new MutationObserver(() => { const now = look(); if (now !== window.orders.at(-1)) window.orders.push(now); }).observe(document.body, { childList: true, subtree: true });
});
const orders = (p) => p.run(() => window.orders.length);

for (const [size, page] of [["1600x850", COMPUTER], ["390x844", PHONE]]) for (const [language, dark] of [["en-US", false], ["pt-BR", true]]) test(`${size}, ${language}, ${dark ? "dark" : "light"}: somebody at work is in sight, and moves`, async (t) => {
  const { p } = await crowd(t, { ...page, language, dark });
  // A phone opens on the lane where the work is.
  if (page.touch) assert.equal(await p.run(() => document.body.dataset.view), "working");
  const seen = await atWork(p);
  assert.deepEqual(await still(p), [0, 0, 0, 0], "nothing was scrolled");
  // The piece is on its card, the first of Working. Its place in the crew keeps its shadow, and a ring that says it works.
  assert.deepEqual(seen.map((x) => x.in).sort(), ["card"]);
  assert.ok(seen.every((x) => x.moves && x.running), JSON.stringify(seen));
  const home = await p.run((title) => {
    const a = [...document.querySelectorAll(".busy .agent")].find((x) => x.querySelector(".agent-name").textContent === title), ring = a.querySelector(".ring"), r = ring.getBoundingClientRect(), box = document.getElementById("agent-list").getBoundingClientRect();
    return { ring: ring.dataset.ring, out: ring.dataset.out, whole: r.top >= box.top && r.bottom <= box.bottom && r.left >= box.left && r.right <= box.right && r.bottom <= innerHeight };
  }, "Water the seeds at dawn");
  // A conversation never says how far it is: the ring is the dotted one. On a computer it is whole in sight; on a phone the crew is one row, and the work is seen on the card.
  assert.deepEqual(home, { ring: "unknown", out: "true", whole: page.touch ? home.whole : true }, JSON.stringify(home));
  // Its name can be read, whole in the tip, and the cards are not pushed out of sight.
  const name = await p.run(() => { const e = document.querySelector(".busy .agent-name"), r = e.getBoundingClientRect(); return { lines: Math.round(e.clientHeight / parseFloat(getComputedStyle(e).lineHeight)), right: r.right, font: parseFloat(getComputedStyle(e).fontSize), tip: e.closest(".agent").title.startsWith(e.textContent) }; });
  assert.ok(name.lines >= 1 && name.lines <= 2 && name.right <= page.width && name.font >= 12 && name.tip, JSON.stringify(name));
  if (page.touch) assert.ok(await p.run(() => document.querySelector(".busy .agent").getBoundingClientRect().height <= 104 && [...document.querySelectorAll(".card h3")].find((x) => x.getClientRects().length).getBoundingClientRect().bottom < (innerHeight * 2) / 3), "the first card is in sight, above the last third");
  assert.deepEqual(await fits(p), []);
});

test("the order: who works, who needs the person, who has an agent, and the others; in the crew, who is at work or waits, by name, then who needs the person", async (t) => {
  const { t3, b, p } = await crowd(t, COMPUTER, [thread("early", "Air the room", "running")]), both = ["Air the room", "Water the seeds at dawn"];
  const asking = ["Ask about the paper", "Choose the color of the door", "Which size?"], waiting = ["Copy the photos", "Build the catalog", "Check the links", "Count the boxes"];
  assert.deepEqual(await cards(p, "working"), [...both, ...asking, ...waiting, ...names, "Waits for the shop"]);
  assert.deepEqual(await p.run((waits) => [...document.querySelectorAll(waits)].map((c) => c.querySelector("h3").textContent), WAITING), [...waiting, "Waits for the shop"]);
  assert.deepEqual(await p.run(() => [...document.querySelectorAll('.column[data-column="working"] .card:has(.flag) h3')].map((x) => x.textContent)), asking);
  // Starting and stopping change nobody's place in the crew, so it goes by name. Who works is told by the ring.
  assert.deepEqual(await agents(p), ["Air the room", "Build the catalog", "Check the links", "Copy the photos", "Count the boxes", "Water the seeds at dawn", ...asking]);
  assert.deepEqual(await p.run(() => [...document.querySelectorAll(".agent .ring")].map((e) => e.dataset.ring)), ["unknown", "waiting", "waiting", "waiting", "waiting", "unknown", "ask", "ask", "ask"]);
  assert.deepEqual(await p.run(() => [...document.querySelectorAll("#agent-list > li")].map((e) => e.classList.contains("busy"))), [true, false, false, false, false, true, false, false, false]);
  // T3 Code closes. Nobody there is at work any more, and after a moment the list says so too. Whoever begins now goes before them.
  t3.up = false;
  await p.within(60, "nobody at work", () => !document.querySelector('.bl[data-state="working"], .busy'));
  const afterwards = await cards(p, "working");
  assert.deepEqual([afterwards.length, afterwards.filter((x) => names.includes(x)), afterwards.indexOf(both[1]) < afterwards.indexOf(names[0])], [19, names, true], "the conversations are still before the cards that nobody is on");
  const { id } = (await b.ask("GET", "/api/board")).cards.find((c) => c.title === "Old card 9");
  await b.agent("Juniper")("POST", `/api/cards/${id}/work`, { step: "Begins" });
  await p.has(".card .step", "Begins");
  assert.deepEqual(await cards(p, "working"), ["Old card 9", ...afterwards.filter((x) => x !== "Old card 9")]);
});

test("a machine without contact does not count as at work", async (t) => {
  const t3 = await fakeT3([thread("near", "Near", "running")]);
  t3.machines = [{ id: "made-up-attic", label: "Attic", projects: { p1: "garden-planner" }, threads: [thread("far", "Far", "running", { createdAt: "2026-01-01T10:00:00Z" })] }];
  t.after(() => t3.close());
  const { b, p } = await scene(t, { t3: t3.origin, page: COMPUTER });
  await approve(b);
  await p.until("both", () => document.querySelectorAll(".card").length === 2);
  assert.deepEqual([await cards(p, "working"), await p.run(() => document.querySelectorAll(".busy").length)], [["Far", "Near"], 2]);
  t3.machines[0].up = false;
  await p.within(60, "no contact", () => document.querySelector(".card.lost"));
  await p.until("small, and last", () => document.querySelectorAll(".busy").length === 1 && document.querySelector(".agent-name").textContent === "Near");
  assert.deepEqual(await cards(p, "working"), ["Near", "Far"]);
});

/** Four cards, and two agents with a key on the last two. `more` cards come after them, so that the page is longer than the screen. */
async function pair(t, page = COMPUTER, more = 0) {
  const { b, p } = await scene(t, { page }), ids = {}, who = { Juniper: b.agent("Juniper"), Maple: b.agent("Maple") };
  for (const title of ["One", "Two", "Three", "Four", ...Array.from({ length: more }, (_, i) => "More " + i)]) { ids[title] = (await b.ask("POST", "/api/cards", { title, column: "working" })).id; await sleep(3); }
  const work = (name, title, step) => who[name]("POST", `/api/cards/${ids[title]}/work`, { step }), stop = (name, title) => who[name]("DELETE", `/api/cards/${ids[title]}/work`);
  await work("Juniper", "Three", "Begins");
  await work("Maple", "Four", "Begins");
  if (page.touch) await p.click('.tab[data-view="working"]');
  await p.until("both at work", () => document.querySelectorAll(".card .bl").length === 2 && document.querySelectorAll(".busy").length === 2);
  await p.rest();
  assert.deepEqual((await cards(p, "working")).slice(0, 4), ["Three", "Four", "One", "Two"]);
  return { b, p, ids, work, stop };
}

test("twenty steps in a row change what the cards say, and no place", async (t) => {
  const { b, p, ids, work } = await pair(t);
  await watch(p);
  for (let i = 1; i <= 20; i++) await work(i % 2 ? "Maple" : "Juniper", i % 2 ? "Four" : "Three", "Step " + i);
  await b.ask("PATCH", "/api/cards/" + ids.Four, { title: "Another title", note: "More words" });
  await p.has(".card h3", "Another title");
  await p.has(".card .step", "Step 20");
  await p.has(".agent-doing", "Step 20");
  assert.equal(await p.run(() => new Set(window.orders.map((x) => JSON.parse(x)[1].join())).size), 1);
  assert.equal(await p.run(() => new Set(window.orders.map((x) => JSON.parse(x)[0].join().replace("Another title", "Four"))).size), 1);
});

test("another title of a conversation does not change its place in the list", async (t) => {
  const { t3, p } = await crowd(t, COMPUTER, [thread("early", "Air the room", "running")]);
  const before = await p.run(() => [...document.querySelectorAll(".agent")].map((x) => x.dataset.agent));
  t3.threads = t3.threads.map((x) => (x.threadId === "early" ? { ...x, title: "Zigzag" } : x));
  await p.within(30, "the title", () => [...document.querySelectorAll(".agent-name")].some((x) => x.textContent === "Zigzag"));
  assert.deepEqual(await p.run(() => [...document.querySelectorAll(".agent")].map((x) => x.dataset.agent)), before);
});

test("an agent that stops and goes on does not make the cards dance; one that stops for good leaves after a moment", async (t) => {
  const { p, work, stop } = await pair(t);
  await watch(p);
  const piece = () => p.run(() => document.querySelector('.card[data-column="working"] .bl').dataset.state);
  for (let i = 0; i < 4; i++) {
    await stop("Juniper", "Three");
    await p.until("it says that it stopped", () => document.querySelector(".card .bl").dataset.state === "idle" && document.querySelector(".busy .bl").dataset.state === "idle");
    await sleep(700);
    await work("Juniper", "Three", "Again " + i);
    await p.has(".card .step", "Again " + i);
    assert.equal(await piece(), "working");
  }
  assert.equal(await orders(p), 1, "one order all along");
  // The time counts from when it stopped, each time.
  const from = Date.now();
  await stop("Juniper", "Three");
  await sleep(4000);
  assert.deepEqual([await orders(p), await cards(p, "next")], [1, []]);
  await p.until("it left", () => document.querySelector('.column[data-column="next"] .card h3')?.textContent === "Three");
  assert.ok(Date.now() - from >= 5500 && Date.now() - from < 9000, "after " + (Date.now() - from));
  await p.rest();
  assert.deepEqual([await cards(p, "working"), await p.run(() => document.querySelectorAll(".busy").length)], [["Four", "One", "Two"], 1]);
  await p.until("its piece is picked up", () => !document.querySelector('.column[data-column="next"] .bl'));
});

test("what needs the person, what is done, what the person moves and an agent on another card do not wait", async (t) => {
  const { b, p, ids, work } = await pair(t), soon = (title, column) => p.within(3, `${title} in ${column}`, (x, c) => [...document.querySelectorAll(`.column[data-column="${c}"] .card h3`)].some((e) => e.textContent === x), title, column);
  await work("Juniper", "One", "Another one");
  await soon("Three", "next");
  await p.rest();
  await p.until("each agent in one place", () => document.querySelectorAll(".card .bl").length === 2);
  await b.ask("PATCH", "/api/cards/" + ids.One, { column: "you" });
  await p.within(3, "One with its flag, at the top of To do", (mine) => document.querySelector(mine)?.querySelector("h3").textContent === "One", YOU);
  await b.ask("PATCH", "/api/cards/" + ids.Four, { column: "done" });
  await soon("Four", "done");
  await work("Maple", "Two", "Mine");
  await p.has(".card .step", "Mine");
  await p.rest();
  await p.click(".card-open", "Two");
  await p.until("open", () => document.getElementById("drawer").open);
  await p.choose("#field-column", "next");
  await p.click(".drawer .button.strong", "Save");
  await closed(p);
  await soon("Two", "next");
});

/** Three stopped, and the server has it in Up next. The page still shows it in Working. */
async function keeping(t) {
  const it = await pair(t), { b, p, ids, stop } = it, card = `.card[data-id$="${ids.Three}"]`;
  const server = async () => (await b.ask("GET", "/api/board")).cards.find((c) => c.id === ids.Three).column;
  await stop("Juniper", "Three");
  await p.until("it says that it stopped", (s) => document.querySelector(s + " .bl").dataset.state === "idle", card);
  assert.deepEqual([await server(), (await cards(p, "working"))[0]], ["next", "Three"]);
  const lands = (column) => p.within(3, "Three in " + column, (s, c) => document.querySelector(s)?.closest(".column").dataset.column === c, card, column);
  return { ...it, card, server, lands };
}

test("a card that keeps its place and is finished goes back to where the server had it", async (t) => {
  const { p, card, server, lands } = await keeping(t);
  await p.click(card + " .stamp");
  await lands("done");
  await p.rest();
  assert.equal(await server(), "done");
  await p.click(".toast button", "Undo");
  await lands("next");
  await p.rest();
  assert.equal(await server(), "next");
});

test("when finishing it fails, the page shows where the server has it, and it does not stay in Working", async (t) => {
  const { p, card, server, lands } = await keeping(t);
  await p.run(() => { const real = window.fetch; window.fetch = (url, how) => (how?.method === "PATCH" ? Promise.reject(new TypeError("no network")) : real(url, how)); });
  await p.click(card + " .stamp");
  await p.until("it says so", () => document.querySelector(".toast"));
  await lands("next");
  await p.rest();
  assert.deepEqual([await server(), await cards(p, "working")], ["next", ["Four", "One", "Two"]]);
});

test("a card that keeps its place goes at once where the person drops it", async (t) => {
  const { p, card, server, lands } = await keeping(t);
  await p.drag(await p.spot(card + " h3"), await p.spot('.column[data-column="next"] h2'));
  await lands("next");
  await p.rest();
  assert.equal(await server(), "next");
});

for (const [size, page] of [["a computer", COMPUTER], ["a phone", PHONE]]) test(`on ${size}, the card in use stays in Working while others start and stop`, async (t) => {
  const { p, work, stop } = await pair(t, page, 14);
  const where = () => p.run(() => { const c = document.activeElement.closest(".card"); return c && [c.querySelector("h3").textContent, Math.round(c.getBoundingClientRect().top)]; });
  await p.run(() => { const c = [...document.querySelectorAll(".card")].find((c) => c.querySelector("h3").textContent === "One"); scrollBy(0, c.getBoundingClientRect().top - 150); c.querySelector(".card-open").focus({ preventScroll: true }); });
  const at = await where();
  await work("Maple", "Two", "Now on this one"); // it leaves Four, and Two would go to the top
  await p.has(".card .step", "Now on this one");
  await sleep(300);
  await p.rest();
  const now = await where();
  assert.ok(now && now[0] === "One" && Math.abs(now[1] - at[1]) <= 2, JSON.stringify([at, now]));
  assert.deepEqual((await cards(p, "working")).slice(0, 4), ["Three", "One", "Two", "More 0"], "what it left goes, and what starts waits below");
  await p.run(() => document.activeElement.blur());
  await p.until("the right order, once the person left", () => [...document.querySelectorAll('.column[data-column="working"] .card h3')].slice(0, 3).map((x) => x.textContent).join() === "Two,Three,One");
  // Open in the panel, and its own agent stops: it goes when its time is over, not before, and the panel stays.
  await p.click(".card-open", "Three");
  await p.until("open", () => document.getElementById("drawer").open);
  await stop("Juniper", "Three");
  await sleep(1000);
  assert.ok((await cards(p, "working")).includes("Three"));
  await p.within(8, "it left", () => [...document.querySelectorAll('.column[data-column="next"] .card h3')].some((x) => x.textContent === "Three"));
  assert.ok(await p.run(() => document.getElementById("drawer").open));
});

test("the card with the keyboard stays on the page of Working, however many start above it", async (t) => {
  const { b, p } = await scene(t, { page: COMPUTER }), ids = [];
  for (let i = 1; i <= 42; i++) ids.push((await b.ask("POST", "/api/cards", { title: "Card " + i, column: "working" })).id), await sleep(3);
  await p.has(".column", "Card 40");
  await p.run(() => { const c = [...document.querySelectorAll(".card")].find((c) => c.querySelector("h3").textContent === "Card 40"); c.scrollIntoView({ block: "center" }); c.querySelector(".card-open").focus({ preventScroll: true }); });
  await b.agent("Juniper")("POST", `/api/cards/${ids[41]}/work`, { step: "Begins" });
  await p.until("the list knows", () => document.querySelector(".busy"));
  const on = () => p.run(() => document.activeElement.closest(".card")?.querySelector("h3").textContent);
  assert.equal(await on(), "Card 40");
  // Nobody touched anything for three minutes: the one at work goes first, and the keyboard is still where it was.
  await p.run(() => { const real = Date.now; Date.now = () => real() + 180000; document.dispatchEvent(new Event("visibilitychange")); });
  await p.until("the one at work first", () => document.querySelector('.column[data-column="working"] h3').textContent === "Card 42");
  assert.deepEqual([await on(), (await cards(p, "working")).length], ["Card 40", 41]);
});

test("the list of agents: the keyboard stays on an agent that changes place, and reaches the ones behind the one at work", async (t) => {
  const { t3, p } = await crowd(t, PHONE);
  await p.run(() => document.querySelectorAll(".agent")[6].focus());
  const id = await p.run(() => document.activeElement.dataset.agent);
  t3.threads = t3.threads.map((x) => (id.endsWith(x.threadId) ? { ...x, status: "running", pendingBackgroundTasks: [] } : x));
  await p.within(30, "it works", (id) => document.querySelector(`[data-agent="${id}"]`).parentNode.className === "busy", id);
  assert.equal(await p.run(() => document.activeElement.dataset.agent), id);
  const hidden = await p.run(async () => {
    const out = [], list = document.getElementById("agent-list");
    list.scrollLeft = 0;
    for (const e of document.querySelectorAll(".agent")) { e.focus(); await new Promise((ok) => setTimeout(ok, 60)); const r = e.getBoundingClientRect(); if (!e.contains(document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2))) out.push(e.textContent); }
    return out;
  });
  assert.deepEqual(hidden, []);
});

for (const [size, page] of [["1600x850", COMPUTER], ["390x844", PHONE]]) test(`${size}, less motion: the same order and size, and nothing moves`, async (t) => {
  const { p } = await crowd(t, { ...page, still: true });
  const seen = await atWork(p);
  assert.ok(seen.length === (page.touch ? 1 : 2) && seen.every((x) => !x.moves && !x.running), JSON.stringify(seen));
  assert.deepEqual(await cards(p, "working"), ["Water the seeds at dawn", ...names]);
});

test("a card that starts is carried to the top of Working", async (t) => {
  const { b, p, work } = await pair(t);
  const { id } = await b.ask("POST", "/api/cards", { title: "Newest", column: "next" });
  await p.has('.column[data-column="next"] .card', "Newest");
  await p.rest();
  await b.agent("Comet")("POST", `/api/cards/${id}/work`, { step: "Begins" });
  await p.until("on its way", () => document.querySelector(".card[data-bl-held]"));
  await work("Maple", "Four", "Meanwhile");
  await p.rest();
  assert.deepEqual(await cards(p, "working"), ["Three", "Four", "Newest", "One", "Two"]);
  assert.equal(await p.run(() => document.querySelectorAll(".bl-slot, [data-bl-moving]").length), 0);
});
