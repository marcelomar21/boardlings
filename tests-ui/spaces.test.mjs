// More than one space: the picker, everything together, a new card, a space that is deleted, and the projects of T3 Code.
import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { launch, sleep } from "./browser.mjs";
import { board } from "./board.mjs";
import { fakeT3, thread } from "./fake-t3.mjs";

let browser;
before(async () => { browser = await launch(); });
after(() => browser.close());

const cards = (p) => p.run(() => [...document.querySelectorAll(".card")].filter((c) => c.getClientRects().length).map((c) => c.querySelector("h3").textContent).sort());
const picks = (p) => p.run(() => [...document.querySelectorAll(".space-pick")].map((b) => b.innerText.replace(/\s+/g, " ").trim() + (b.getAttribute("aria-pressed") === "true" ? " *" : "")));
const live = (p) => p.until("live", () => document.getElementById("live").dataset.line === "live");
/** Home, where one card needs the person, and Studio, where two do. */
async function two(t, { page: how, noisy, ...setup } = {}) {
  const b = await board({ demo: false, ...setup }), p = await browser.page(how);
  t.after(async () => { await p.close(); await b.close(); if (!noisy) assert.deepEqual(p.problems, [], "the console is clean"); });
  b.command(["space", "rename", "main", "Home"]);
  b.command(["space", "new", "Studio"]);
  for (const [space, title, column] of [["main", "Water the plants", "next"], ["main", "Pick a color", "you"], ["studio", "Approve the poster", "you"], ["studio", "Choose the paper", "you"]]) await b.ask("POST", "/api/cards?space=" + space, { title, column });
  await p.go(b.url);
  await p.until("cards", () => document.querySelector(".card"));
  await live(p);
  return { b, p };
}

test("one space: nothing new on the page, until there is a second one", async (t) => {
  const b = await board({ demo: false }), p = await browser.page();
  t.after(async () => { await p.close(); await b.close(); assert.deepEqual(p.problems, []); });
  await b.ask("POST", "/api/cards", { title: "Alone" });
  await p.go(b.url);
  await p.has(".card", "Alone");
  await live(p);
  assert.ok(await p.run(() => document.getElementById("spaces").hidden && !document.querySelector(".space, .space-pick")));
  await p.click("#new");
  assert.equal(await p.run(() => document.getElementById("field-space")), null);
  await p.key("Escape");
  await p.click(".card-open", "Alone");
  await p.click(".fold > summary", "About this card");
  assert.ok(!(await p.text(".facts")).includes("Space"));
  await p.key("Escape");
  b.command(["space", "new", "Studio"]);
  await p.has("#spaces", "Studio");
  assert.deepEqual(await picks(p), ["Everything *", "Main", "Studio"]);
  await p.has(".card .space", "Main");
  b.command(["space", "rename", "main", "Home"]);
  await p.has("#spaces", "Home");
  await p.has(".card .space", "Home");
});

test("pick a space, count what needs you, and find it again after a reload", async (t) => {
  const { b, p } = await two(t);
  assert.deepEqual(await picks(p), ["Everything 3 *", "Home 1", "Studio 2"]);
  assert.deepEqual(await cards(p), ["Approve the poster", "Choose the paper", "Pick a color", "Water the plants"]);
  assert.deepEqual(await p.run(() => [...document.querySelectorAll(".card")].map((c) => c.querySelector("h3").textContent + ": " + c.querySelector(".space").textContent).sort()), ["Approve the poster: Studio", "Choose the paper: Studio", "Pick a color: Home", "Water the plants: Home"]);
  await p.click(".space-pick", "Studio");
  await p.until("only the studio", () => document.querySelectorAll(".card").length === 2);
  assert.deepEqual([await cards(p), await p.run(() => document.querySelectorAll(".card .space").length)], [["Approve the poster", "Choose the paper"], 0]);
  // What happens elsewhere shows only in the number, and is not read aloud.
  await sleep(1500);
  await p.run(() => { window.said = []; new MutationObserver(() => window.said.push(document.getElementById("say").textContent)).observe(document.getElementById("say"), { childList: true, characterData: true, subtree: true }); });
  await b.ask("POST", "/api/cards", { title: "Call the plumber", column: "you" });
  await p.until("the numbers", () => /Everything\s*4/.test(document.querySelector('[data-space="all"]').innerText) && /Home\s*2/.test(document.querySelector('[data-space="main"]').innerText));
  assert.deepEqual([await cards(p), await p.run(() => window.said.filter(Boolean))], [["Approve the poster", "Choose the paper"], []]);
  await p.go(b.url);
  await p.until("the studio again", () => document.querySelector('[data-space="studio"]')?.getAttribute("aria-pressed") === "true" && document.querySelectorAll(".card").length === 2);
  // The example uses the same ids in both.
  for (const space of ["studio", "main"]) await b.ask("POST", "/api/demo?space=" + space, { on: true });
  await p.go(b.url);
  await p.has("#bar", "made-up agents");
  await p.click(".space-pick", "Everything");
  await p.until("both examples", () => [...document.querySelectorAll(".card h3")].filter((x) => x.textContent === "Export invoices as CSV").length === 2);
  await p.click(".space-pick", "Studio");
  await p.click("#bar button", "Start empty");
  await p.until("only its own example leaves", () => document.querySelectorAll(".card").length === 2);
  await p.click(".space-pick", "Home");
  await p.has(".card", "Export invoices as CSV");
});

test("a new card goes where the person is; with everything on the screen, the form asks", async (t) => {
  const { b, p } = await two(t);
  const add = async (title, space) => {
    await p.click("#new");
    await p.type("#field-title", title);
    if (space) await p.choose("#field-space", space);
    await p.click(".drawer .button.strong");
    await p.until("the panel closes", () => !document.getElementById("drawer").open);
  };
  await p.click("#new");
  assert.deepEqual(await p.run(() => { const s = document.getElementById("field-space"); return [s.value, document.querySelector('label[for="field-space"]').textContent, ...[...s.options].map((o) => o.text)]; }), ["main", "Space", "Home", "Studio"]);
  await p.key("Escape");
  await add("Cut the paper", "studio");
  assert.equal((await b.ask("GET", "/api/board?space=studio")).cards.at(-1).title, "Cut the paper");
  await p.click("#new");
  assert.equal(await p.run(() => document.getElementById("field-space").value), "studio", "the last one used is marked");
  await p.key("Escape");
  await p.click(".space-pick", "Home");
  await p.click("#new");
  assert.equal(await p.run(() => document.getElementById("field-space")), null);
  await p.key("Escape");
  await add("Buy soil");
  assert.equal((await b.ask("GET", "/api/board")).cards.at(-1).title, "Buy soil");
  // Editing, moving and deleting reach the right space.
  await p.click(".space-pick", "Everything");
  await p.click(".card-open", "Approve the poster");
  await p.click(".fold > summary", "About this card");
  await p.has(".facts", "Studio");
  await p.type("#field-title", "Approve the big poster");
  await p.click(".drawer .button.strong", "Save");
  await p.has(".card", "Approve the big poster");
  await p.rest();
  await p.run(() => [...document.querySelectorAll(".card")].find((c) => c.textContent.includes("big poster")).querySelector(".stamp").focus());
  await p.key("Enter");
  await p.has('.column[data-column="done"] .card', "Approve the big poster");
  await p.rest();
  await p.click(".card-open", "Choose the paper");
  await p.click(".drawer button", "Delete");
  await p.click(".drawer .danger", "Delete");
  await p.until("gone", () => ![...document.querySelectorAll(".card")].some((c) => c.textContent.includes("Choose the paper")));
  assert.deepEqual((await b.ask("GET", "/api/board?space=studio")).cards.map((c) => c.title + " " + c.column), ["Approve the big poster done", "Cut the paper next"]);
});

test("a space renamed while the page was not listening", async (t) => {
  const { b, p } = await two(t, { noisy: true });
  await b.stop();
  b.command(["space", "rename", "studio", "Print shop"]);
  await b.start();
  await p.has("#spaces", "Print shop");
});
test("a space deleted while it is on the screen", async (t) => {
  const { b, p } = await two(t, { noisy: true });
  await p.click(".space-pick", "Studio");
  await p.click("#new");
  await p.type("#field-title", "Too late");
  assert.ok(b.command(["space", "delete", "studio"], "studio\n").includes("Deleted the space Studio."));
  await p.has(".toast", "This space was deleted.");
  await p.until("only one space is left", () => document.getElementById("spaces").hidden);
  assert.equal(await p.run(() => document.getElementById("field-title").value), "Too late", "what was being typed is still there");
  await p.key("Escape");
  await p.has(".toast", "Your text is kept");
  assert.deepEqual(await cards(p), ["Pick a color", "Water the plants"]);
  await live(p);
  await b.ask("POST", "/api/cards", { title: "Still live" });
  await p.has(".card", "Still live");
});

test("keyboard: reach the picker, choose, and keep the focus while the numbers change", async (t) => {
  const { b, p } = await two(t);
  const on = () => p.run(() => document.activeElement.dataset.space ?? null);
  for (let i = 0; i < 12 && await on() !== "all"; i++) await p.key("Tab");
  assert.equal(await on(), "all");
  await p.key("Tab"); await p.key("Tab");
  await p.key("Enter");
  await p.until("chosen", () => document.querySelector('[data-space="studio"]').getAttribute("aria-pressed") === "true");
  assert.equal(await on(), "studio");
  await b.ask("POST", "/api/cards?space=studio", { title: "One more", column: "you" });
  await p.until("the number", () => document.querySelector('[data-space="studio"]').getAttribute("aria-label") === "Studio, 3 cards need you");
  assert.equal(await on(), "studio");
  await p.key("Tab", { shift: true });
  await p.key(" ");
  await p.until("chosen", () => document.querySelector('[data-space="main"]').getAttribute("aria-pressed") === "true");
});

for (const [language, dark] of [["en-US", false], ["pt-BR", true]]) test(`390 px in ${language}: the picker fits, and nothing spills`, async (t) => {
  const { b, p } = await two(t, { page: { width: 390, height: 844, touch: true, language, dark } });
  for (const name of ["Greenhouse", "A space with a rather long name", "Workshop"]) b.command(["space", "new", name]);
  await p.has("#spaces", "Studio");
  await p.until("all of them", () => document.querySelectorAll(".space-pick").length === 6);
  assert.deepEqual((await picks(p)).slice(0, 3), language === "pt-BR" ? ["Tudo 3 *", "Home 1", "Studio 2"] : ["Everything 3 *", "Home 1", "Studio 2"]);
  assert.ok(await p.run(() => document.documentElement.scrollWidth <= innerWidth && [...document.querySelectorAll(".space-pick")].every((b) => b.getBoundingClientRect().height >= 44)));
  await p.click(".space-pick", "Workshop");
  await p.until("in view", () => { const r = document.querySelector('[data-space="workshop"]').getBoundingClientRect(); return r.left >= 0 && r.right <= innerWidth; });
  await p.go(b.url);
  await p.until("in view after a reload", () => { const r = document.querySelector('[data-space="workshop"][aria-pressed="true"]')?.getBoundingClientRect(); return r && r.left >= 0 && r.right <= innerWidth; });
  await p.click(".space-pick", "Studio");
  await p.has(".card", "Approve the poster");
  await p.click(".space-pick", language === "pt-BR" ? "Tudo" : "Everything");
  await p.click("#new");
  await p.has(".drawer", language === "pt-BR" ? "Espaço" : "Space");
  assert.ok(await p.run(() => { const d = document.getElementById("drawer"); return d.scrollWidth <= d.clientWidth; }));
});

test("each T3 Code project goes to the space the person chooses", async (t) => {
  const t3 = await fakeT3([thread("a", "Prune the roses", "running"), thread("b", "Fold the leaflet", "running", { projectId: "p2" })]);
  t.after(() => t3.close());
  const { b, p } = await two(t, { t3: t3.origin });
  let url;
  for (let i = 0; i < 100 && !url; i++) url = await b.ask("POST", "/api/t3/connect").then((r) => r.url, () => sleep(50));
  await fetch(/href="([^"]+)"/.exec(await fetch(url).then((r) => r.text()))[1].replace(/&amp;/g, "&"));
  await p.has(".card", "Fold the leaflet");
  await p.click(".space-pick", "Studio");
  await p.click("#t3-open");
  await p.has("#t3-places", "Where each project goes");
  await p.has(".t3-text", "Showing 2 conversations.");
  assert.deepEqual(await p.run(() => [...document.querySelectorAll(".place")].map((x) => x.querySelector("label").textContent + ": " + x.querySelector("select").selectedOptions[0].text)), ["corner-shop: Home", "print-room: Home"]);
  await p.choose("#place-1", "studio");
  await p.has('.column[data-column="working"] .card', "Fold the leaflet");
  assert.deepEqual((await b.ask("GET", "/api/board")).cards.filter((c) => c.source === "t3").map((c) => c.title), ["Prune the roses"]);
  await p.key("Escape");
  await p.click(".space-pick", "Home");
  await p.until("it left", () => !document.querySelector("#board").textContent.includes("Fold the leaflet"));
});
