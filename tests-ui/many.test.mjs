// A board with many cards: the tags of a closed card, what comes first of what needs the person, and the card in use, which stays where it is.
import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { launch, sleep } from "./browser.mjs";
import { approve, fakeT3, thread } from "./fake-t3.mjs";
import { PHONE, YOU, mine, todo, scenes, open, closed, fits } from "./scene.mjs";

let browser;
before(async () => { browser = await launch(); });
after(() => browser.close());
const scene = scenes(() => browser);

const day = (from) => { const d = new Date(); d.setDate(d.getDate() + from); return [d.getFullYear(), d.getMonth() + 1, d.getDate()].map((n) => String(n).padStart(2, "0")).join("-"); };
/** Adds cards one after the other, so each one is newer than the one before. Returns their ids by title. */
async function add(b, cards, space = "main") {
  const ids = {};
  for (const card of cards) { ids[card.title] = (await b.ask("POST", "/api/cards?space=" + space, { column: "you", ...card })).id; await sleep(5); }
  return ids;
}
/** What needs the person, from the top of To do, where it waits with a flag. */
const order = mine;
const becomes = async (p, titles, what = "the order") => {
  try { await p.until(what, (x, mine) => JSON.stringify([...document.querySelectorAll(mine)].map((c) => c.querySelector("h3").textContent)) === x, JSON.stringify(titles), YOU); }
  catch { assert.deepEqual(await order(p), titles, what); }
};
const tags = (p, title) => p.run((x) => [...[...document.querySelectorAll(".card")].find((c) => c.querySelector("h3").textContent === x).querySelectorAll(".tagged")].map((e) => e.innerText.trim().split("\n")[0]), title);
const more = (p, title) => p.run((x) => { const e = [...document.querySelectorAll(".card")].find((c) => c.querySelector("h3").textContent === x).querySelector(".tags-left"); return e && [e.title, e.querySelector(".sr").textContent, e.querySelector('[aria-hidden="true"]').textContent]; }, title);
/** Where a card is on the screen, and whether the keyboard is on it. */
const where = (p, title) => p.run((x) => { const c = [...document.querySelectorAll(".card")].find((c) => c.querySelector("h3").textContent === x); return { top: Math.round(c.getBoundingClientRect().top), on: c.contains(document.activeElement) }; }, title);
const focus = (p, title) => p.run((x) => { const c = [...document.querySelectorAll(".card")].find((c) => c.querySelector("h3").textContent === x); c.scrollIntoView({ block: "center" }); c.querySelector(".card-open").focus({ preventScroll: true }); }, title);

test("a closed card shows two tags and how many more, and the card itself has them all", async (t) => {
  const { b, p } = await scene(t);
  const all = ["paper", "Size-A4", "size-a5", "draft", "garden", "winter"];
  await add(b, [{ title: "Full", tags: all }, { title: "Two", tags: ["paper", "garden"] }, { title: "Three", tags: ["paper", "garden", "winter"] }, { title: "None" }]);
  await p.has(".card", "None");
  assert.deepEqual([await tags(p, "Full"), await tags(p, "Two"), await tags(p, "Three"), await tags(p, "None")], [["paper", "Size-A4", "+4"], ["paper", "garden"], ["paper", "garden", "+1"], []]);
  const four = "4 more tags: size-a5, draft, garden, and winter";
  assert.deepEqual([await more(p, "Full"), await more(p, "Two"), await more(p, "Three")], [[four, four, "+4"], null, ["1 more tag: winter", "1 more tag: winter", "+1"]]);
  // By ear it is a sentence, and not a plus sign.
  const said = (await p.cdp("Accessibility.getFullAXTree")).nodes.filter((n) => !n.ignored).map((n) => n.name?.value);
  assert.ok(said.includes(four) && !said.includes("+4"));

  // What the space leaves out: a whole tag, or how it begins, in any letters. It does not count in the number either.
  await b.ask("PATCH", "/api/rules", { hiddenTags: ["SIZE-*", "Draft", "pap"] });
  await p.until("the tags of the rule", () => document.querySelector(".tags-left")?.title === "1 more tag: winter");
  assert.deepEqual([await tags(p, "Full"), await tags(p, "Two")], [["paper", "garden", "+1"], ["paper", "garden"]]);
  for (const word of ["size-a5", "draft"]) {
    await p.type("#search", word);
    await p.until(word + " found", () => document.querySelectorAll(".card").length === 1);
    assert.deepEqual(await order(p), ["Full"]);
  }
  await p.type("#search", "");
  await p.has(".card", "None");
  // The number opens the card, like the rest of it, and nothing is missing there.
  await p.click(".tags-left");
  await p.until("the card, open", () => document.getElementById("drawer").open);
  assert.equal(await p.run(() => document.getElementById("field-tags").value), all.join(", "));
  await p.click(".drawer .button.strong", "Save");
  await closed(p);
  const [card] = (await b.ask("GET", "/api/board")).cards;
  assert.deepEqual(card.tags, all);
  await b.ask("PATCH", "/api/cards/" + card.id, { column: "done" });
  await b.ask("POST", `/api/cards/${card.id}/archive`);
  await p.click('.column[data-column="done"] .stored-open', "Archive");
  await p.click(".stored summary", "Full");
  for (const tag of all) await p.has("#drawer", tag);
  await p.key("Escape");
  await b.ask("PATCH", "/api/rules", { hiddenTags: ["*"] });
  await p.until("no tag at all", () => !document.querySelector(".tagged"));
});

test("the tag of the person goes without saying only where the card already says it", async (t) => {
  const { b, p } = await scene(t);
  await b.ask("PATCH", "/api/rules", { owner: "Ana", personTag: "needs-ana" });
  await add(b, [{ title: "Hers", column: "next", assignee: "Ana", tags: ["paper", "Needs-Ana", "garden"] }, { title: "Of somebody else", assignee: "Rui", tags: ["needs-ana", "paper"] }]);
  await p.has(".card", "Only you can settle this");
  assert.deepEqual([await tags(p, "Hers"), await tags(p, "Of somebody else")], [["paper", "garden"], ["needs-ana", "paper"]]);
  await p.click(".card-open", "Hers");
  assert.equal(await p.run(() => document.getElementById("field-tags").value), "paper, Needs-Ana, garden");
});

test("each space leaves out its own tags, also with all of them on the screen", async (t) => {
  const { b, p } = await scene(t);
  b.command(["space", "new", "Studio"]);
  b.command(["space", "set", "studio", "--hide-tag", "size-*"]);
  await add(b, [{ title: "At home", tags: ["size-a4", "paper"] }]);
  await add(b, [{ title: "At the studio", tags: ["size-a4", "paper"] }], "studio");
  await p.click(".space-pick", "Everything");
  await p.has(".card", "At the studio");
  assert.deepEqual([await tags(p, "At home"), await tags(p, "At the studio")], [["size-a4", "paper"], ["paper"]]);
  b.command(["space", "set", "studio", "--hide-tag", "none"]);
  await p.until("shown again", () => document.querySelectorAll(".tagged").length === 4);
});

for (const [language, size, words] of [["en-US", {}, ["Tags on the board", "Tags to leave out", "up to 30 tags"]], ["pt-BR", PHONE, ["Etiquetas no painel", "Etiquetas que não aparecem", "até 30 etiquetas"]]]) test(`the settings of the space say which tags stay out, in ${language}`, async (t) => {
  const { b, p } = await scene(t, { page: { ...size, language } });
  await b.ask("PATCH", "/api/rules", { owner: "Ana", personTag: "needs-ana", proof: true });
  await add(b, [{ title: "Full", tags: ["size-a4", "paper"] }]);
  await p.click("#settings");
  await p.has("#drawer legend", words[0]);
  assert.ok((await p.run(() => document.querySelector("#field-hiddenTags").labels[0].innerText)).startsWith(words[1]));
  assert.ok((await p.run(() => document.getElementById(document.getElementById("field-hiddenTags").getAttribute("aria-describedby").split(" ")[0]).textContent)).includes("*"));
  assert.deepEqual(await fits(p), []);
  await p.type("#field-hiddenTags", Array.from({ length: 31 }, (_, i) => "t" + i).join(","));
  await p.click(".drawer .button.strong");
  await p.has("#drawer .notice", words[2]);
  p.problems.length = 0; // the browser writes down the refusal
  await p.type("#field-hiddenTags", " size-*, SIZE-* ,, old ");
  await p.click(".drawer .button.strong");
  await closed(p);
  const { hiddenTags, owner, personTag, proof } = await b.ask("GET", "/api/rules");
  assert.deepEqual({ hiddenTags, owner, personTag, proof }, { hiddenTags: ["size-*", "old"], owner: "Ana", personTag: "needs-ana", proof: true });
  assert.deepEqual(await tags(p, "Full"), ["paper"]);
  await p.click("#settings");
  assert.equal(await p.run(() => document.getElementById("field-hiddenTags").value), "size-*, old");
  await p.type("#field-hiddenTags", "");
  await p.click(".drawer .button.strong");
  await closed(p);
  assert.deepEqual((await b.ask("GET", "/api/rules")).hiddenTags, []);
});

test("Needs you starts with what is urgent, in one space and in all of them", async (t) => {
  const ago = (minutes) => new Date(Date.now() - minutes * 6e4).toISOString();
  const t3 = await fakeT3([
    thread("a", "Asks, the newer", "running", { waitingForInput: true, createdAt: ago(20) }), thread("b", "Asks, the older", "running", { waitingForInput: true, createdAt: ago(30) }), thread("c", "Failed", "failed", { createdAt: ago(40) }),
  ]);
  t3.machines = [{ id: "made-up-attic", label: "Attic", projects: { p1: "garden-planner" }, threads: [thread("d", "Asks from the attic", "running", { waitingForInput: true, createdAt: ago(50) })] }];
  t.after(() => t3.close());
  const { b, p } = await scene(t, { t3: t3.origin });
  await approve(b);
  b.command(["space", "rename", "main", "Home"]);
  b.command(["space", "new", "Studio"]);
  for (const space of ["main", "studio"]) b.command(["space", "set", space, "--owner", "Ana", "--person-tag", "needs-ana"]);
  const hers = { column: "next", assignee: "Ana", tags: ["needs-ana"] };
  await add(b, [
    { title: "A reminder" }, { title: "A draft", column: "next", for: "agent" }, { title: "Only her", ...hers }, { title: "In a month", due: day(30) }, { title: "Tomorrow", due: day(1) },
    { title: "Today, the older", due: day(0) }, { title: "Yesterday", due: day(-1) }, { title: "Last year", due: day(-365) }, { title: "Today, only her", due: day(0), ...hers }, { title: "Another reminder" },
  ]);
  await add(b, [{ title: "Studio: last week", due: day(-7) }, { title: "Studio: a reminder" }, { title: "Studio: only her", ...hers }, { title: "Studio: tomorrow", due: day(1) }], "studio");
  const main = ["Last year", "Yesterday", "Today, the older", "Today, only her", "Asks from the attic", "Asks, the older", "Asks, the newer", "Tomorrow", "In a month", "Only her", "Failed", "A reminder", "A draft", "Another reminder"];
  await p.click(".space-pick", "Home");
  await becomes(p, main);
  await p.click(".space-pick", "Everything");
  const all = ["Last year", "Studio: last week", "Yesterday", "Today, the older", "Today, only her", "Asks from the attic", "Asks, the older", "Asks, the newer", "Tomorrow", "Studio: tomorrow", "In a month", "Only her", "Studio: only her", "Failed", "A reminder", "A draft", "Another reminder", "Studio: a reminder"];
  await becomes(p, all, "the order of everything");
  // The one that asks and cannot hear the answer goes last.
  t3.machines[0].up = false;
  await p.within(60, "out of reach", () => document.querySelector('.card [data-reason="lost"]'));
  await becomes(p, [...all.filter((x) => x !== "Asks from the attic"), "Asks from the attic"], "without the machine");
});

test("the order follows a date that changes, and the day that turns where the browser is", async (t) => {
  const { b, p } = await scene(t);
  // A clock that can be moved, and a place where it is already another day.
  await p.cdp("Page.addScriptToEvaluateOnNewDocument", { source: "{ const Real = Date; window.ahead = 0; window.Date = class extends Real { constructor(...a) { if (a.length) super(...a); else super(Real.now() + window.ahead); } static now() { return Real.now() + window.ahead; } }; }" });
  const zone = new Date().getUTCHours() < 12 ? "Etc/GMT+12" : "Pacific/Kiritimati"; // never the day of UTC
  await p.cdp("Emulation.setTimezoneOverride", { timezoneId: zone });
  await open(b, p);
  const there = (days) => p.run((n) => { const d = new Date(); d.setDate(d.getDate() + n); return [d.getFullYear(), d.getMonth() + 1, d.getDate()].map((x) => String(x).padStart(2, "0")).join("-"); }, days);
  const [today, next] = [await there(0), await there(1)];
  assert.notEqual(today, new Date().toISOString().slice(0, 10));
  const ids = await add(b, [{ title: "Only her", assignee: "Ana", tags: ["needs-ana"], column: "next" }, { title: "Next day", due: next }, { title: "This day", due: today }]);
  await becomes(p, ["This day", "Next day"]);
  assert.ok((await p.text(YOU)).includes("Due today"));
  assert.deepEqual(await todo(p), ["This day", "Next day", "Only her"], "what an agent can take comes after");
  // A rule changes, and then a date.
  await b.ask("PATCH", "/api/rules", { owner: "Ana", personTag: "needs-ana" });
  await becomes(p, ["This day", "Next day", "Only her"]);
  await b.ask("PATCH", "/api/cards/" + ids["This day"], { due: await there(9) });
  await becomes(p, ["Next day", "This day", "Only her"]);
  await b.ask("PATCH", "/api/cards/" + ids["Next day"], { due: null });
  await becomes(p, ["This day", "Only her", "Next day"]);
  // Ten days later, with the page open all along.
  await b.ask("PATCH", "/api/cards/" + ids["Next day"], { due: await there(8) });
  await b.ask("PATCH", "/api/cards/" + ids["Only her"], { due: await there(20) });
  await becomes(p, ["Next day", "This day", "Only her"]);
  assert.equal(await p.run(() => document.querySelectorAll('.due[data-late="true"]').length), 0);
  await p.run(() => { window.ahead = 10 * 864e5; document.dispatchEvent(new Event("visibilitychange")); });
  await p.until("two of them late", () => document.querySelectorAll('.due[data-late="true"]').length === 2);
});

for (const [size, page] of [["a computer", {}], ["a phone", PHONE]]) test(`on ${size}, news does not move the card in use, nor take the keyboard from it`, async (t) => {
  const { b, p } = await scene(t, { page });
  const names = Array.from({ length: 12 }, (_, i) => "Card " + String(i + 1).padStart(2, "0")), ids = await add(b, names.map((title) => ({ title, note: "Something to read here." })));
  if (page.touch) await p.click('.tab[data-view="next"]');
  await becomes(p, names);
  await p.rest();
  await focus(p, "Card 06");
  const at = await where(p, "Card 06"), stays = async (what) => { await sleep(150); await p.rest(); const now = await where(p, "Card 06"); assert.ok(now.on, what + ": the keyboard"); assert.ok(Math.abs(now.top - at.top) <= 2, `${what}: from ${at.top} to ${now.top}`); };
  // Three things more urgent than it: a new one, one from below, and itself.
  await add(b, [{ title: "New and late", due: day(-2) }]);
  await becomes(p, [...names.slice(0, 6), "New and late", ...names.slice(6)], "the new one waits below");
  await stays("a new card");
  await b.ask("PATCH", "/api/cards/" + ids["Card 11"], { due: day(-3) });
  await becomes(p, [...names.slice(0, 6), "Card 11", "New and late", ...names.slice(6, 10), "Card 12"], "the one from below too");
  await stays("a date on another");
  await b.ask("PATCH", "/api/cards/" + ids["Card 06"], { due: day(-1) });
  await p.has(".card", "Overdue");
  assert.equal((await order(p))[5], "Card 06");
  await stays("a date on it");
  // One above goes away, and one above grows.
  await b.ask("PATCH", "/api/cards/" + ids["Card 02"], { column: "next" });
  await p.until("one less above", (mine) => document.querySelectorAll(mine).length === 12, YOU);
  { const all = await todo(p); assert.ok(all.includes("Card 02") && all.indexOf("Card 02") < all.indexOf("Card 06"), "it lost its flag and is still above: what was above the card in use stays there"); }
  await stays("one less above");
  await b.ask("PATCH", "/api/cards/" + ids["Card 03"], { nextStep: "A long next step, which takes a few lines of the card. ".repeat(3) });
  await p.has(".card", "A long next step");
  await stays("one that grew");
  // The person leaves it, and everything goes to its place.
  await p.run(() => document.activeElement.blur());
  const right = ["Card 11", "New and late", "Card 06", "Card 01", "Card 03", "Card 04", "Card 05", "Card 07", "Card 08", "Card 09", "Card 10", "Card 12"];
  await becomes(p, right, "the right order, once the person left");
  assert.deepEqual(await todo(p), [...right, "Card 02"], "and what does not need the person is below");

  // Open in the panel: the same, and closing it gives the keyboard back to the card.
  await p.click(".card-open", "Card 05");
  await p.until("open", () => document.getElementById("drawer").open);
  await b.ask("PATCH", "/api/cards/" + ids["Card 05"], { due: day(-9) });
  await p.until("the news", () => [...document.querySelectorAll(".card")].find((c) => c.querySelector("h3").textContent === "Card 05").querySelector(".due"));
  assert.deepEqual(await order(p), right);
  await p.key("Escape");
  await closed(p);
  await p.run(() => new Promise((ok) => requestAnimationFrame(() => setTimeout(ok, 50)))); // the page hears of it a little later
  await p.until("the keyboard on the card again", () => document.activeElement.closest(".card")?.querySelector("h3").textContent === "Card 05");
  await p.run(() => document.activeElement.blur());
  await becomes(p, ["Card 05", ...right.filter((x) => x !== "Card 05")], "after closing it");

  // What the person changes goes to its place at once.
  await p.click(".card-open", "Card 12");
  await p.until("open", () => document.getElementById("drawer").open);
  if (await p.run(() => !document.querySelector(".extra").open)) await p.click(".extra > summary");
  await p.run((due) => { const e = document.getElementById("field-due"); e.value = due; e.dispatchEvent(new Event("input", { bubbles: true })); }, day(-20));
  await p.click(".drawer .button.strong", "Save");
  await closed(p);
  await becomes(p, ["Card 12", "Card 05", ...right.filter((x) => !["Card 05", "Card 12"].includes(x))], "its own change");
});

test("a click that began before the news opens the card it began on", async (t) => {
  const { b, p } = await scene(t);
  await add(b, [{ title: "First" }, { title: "Second" }, { title: "Third" }]);
  await becomes(p, ["First", "Second", "Third"]);
  await p.rest();
  const at = await p.spot(".card-open", "Second"), mouse = (type) => p.cdp("Input.dispatchMouseEvent", { type, x: at.x, y: at.y, button: "left", clickCount: 1 });
  await mouse("mousePressed");
  await add(b, [{ title: "Late", due: day(-1) }]);
  await sleep(300);
  assert.deepEqual(await order(p), ["First", "Second", "Third"]);
  await mouse("mouseReleased");
  await p.until("the card", () => document.getElementById("drawer").open && document.getElementById("field-title").value === "Second");
  await becomes(p, ["First", "Second", "Late", "Third"]);
});

test("the card in use stays on the page, however many are more urgent", async (t) => {
  const { b, p } = await scene(t);
  const names = Array.from({ length: 42 }, (_, i) => "Card " + String(i + 1).padStart(2, "0"));
  await add(b, names.map((title) => ({ title })));
  await p.has(".column", "Card 40");
  await focus(p, "Card 40");
  await add(b, [{ title: "Late", due: day(-1) }]);
  await sleep(300);
  assert.deepEqual([(await where(p, "Card 40")).on, (await order(p)).length], [true, 40]);
  // Three minutes without a touch: the late one goes first, and the keyboard is still where it was, now on the forty-first.
  await p.run(() => { const real = Date.now; Date.now = () => real() + 180000; document.dispatchEvent(new Event("visibilitychange")); });
  await p.until("the late one first", () => document.querySelector('.column[data-column="next"] h3').textContent === "Late");
  assert.deepEqual([(await where(p, "Card 40")).on, (await order(p)).length], [true, 41]);
});

test("390 px: a card full of tags is short, and nothing sticks out", async (t) => {
  const { b, p } = await scene(t, { page: { ...PHONE, language: "pt-BR" } });
  await b.ask("PATCH", "/api/rules", { owner: "Ana", personTag: "precisa-ana", hiddenTags: ["tamanho-*"] });
  const list = ["precisa-ana", "tamanho-a4", "uma-etiqueta-bem-comprida-aqui", "outra-etiqueta-bem-comprida-xy", ...Array.from({ length: 6 }, (_, i) => "etiqueta-" + i)];
  await add(b, Array.from({ length: 6 }, (_, i) => ({ title: "Comprar papel para a oficina " + i, column: "next", assignee: "Ana", due: day(i - 2), tags: list })));
  await p.click('.tab[data-view="next"]');
  await p.has(YOU, "Só você resolve");
  assert.ok(await p.run(() => document.documentElement.scrollWidth <= innerWidth));
  assert.deepEqual(await tags(p, "Comprar papel para a oficina 0"), ["uma-etiqueta-bem-comprida-aqui", "outra-etiqueta-bem-comprida-xy", "+6"]);
  await p.until("three whole cards in sight", () => [...document.querySelectorAll(".card")].filter((c) => { const r = c.getBoundingClientRect(); return r.top >= 0 && r.bottom <= innerHeight; }).length >= 3);
});
