// Cards that serve to get work done: made on the page for an agent, kept while they are a draft, and what only the person settles.
import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { launch } from "./browser.mjs";
import { board } from "./board.mjs";

let browser;
before(async () => { browser = await launch(); });
after(() => browser.close());

const PHONE = { width: 390, height: 844, touch: true };
async function scene(t, { page: how, ...setup } = {}) {
  const b = await board({ demo: false, ...setup }), p = await browser.page(how);
  t.after(async () => { await p.close(); await b.close(); assert.deepEqual(p.problems, [], "the console is clean"); });
  await open(b, p);
  return { b, p };
}
async function open(b, p) {
  await p.go(b.url);
  await p.until("live", () => document.querySelector(".column") && document.getElementById("live").dataset.line === "live");
}
const closed = (p) => p.until("the panel closes", () => !document.getElementById("drawer").open);
const column = (p, title) => p.run((x) => [...document.querySelectorAll(".card")].find((c) => c.querySelector("h3").textContent === x)?.closest(".column").dataset.column ?? null, title);
const lands = (p, title, where) => p.until(`"${title}" in ${where}`, (x, col) => [...document.querySelectorAll(".card")].find((c) => c.querySelector("h3").textContent === x)?.closest(".column").dataset.column === col, title, where);
const marks = (p) => p.run(() => [...document.querySelectorAll(".mark")].filter((m) => m.getClientRects().length).map((m) => m.dataset.ask + ": " + m.innerText.trim()));
const go = (p) => p.text(".drawer .button.strong");
/** Nothing sticks out, and everything a finger reaches is big enough. */
const fits = (p) => p.run(() => {
  const d = document.getElementById("drawer"), out = [];
  if (d.scrollWidth > d.clientWidth || document.documentElement.scrollWidth > innerWidth) out.push("spills sideways");
  for (const e of d.querySelectorAll("button, a, input, select, textarea, summary, .choice, .check")) { const r = e.getBoundingClientRect(); if (r.width && r.height < 36 && !e.matches('[type="radio"], [type="checkbox"]')) out.push(`${e.tagName} ${e.id} ${e.className}: ${r.height}`); }
  return out;
});
/** An agent, as it talks to the board over MCP. */
function mcp(b, name) {
  const key = b.command(["key", "new", name]);
  return async (tool, args = {}) => {
    const r = await fetch(b.url + "/mcp", { method: "POST", headers: { Authorization: "Bearer " + key, "Content-Type": "application/json" }, body: JSON.stringify({ jsonrpc: "2.0", id: 1, method: "tools/call", params: { name: tool, arguments: args } }) });
    const { result } = await r.json();
    assert.ok(result && !result.isError, JSON.stringify(result));
    return result.structuredContent;
  };
}

for (const [size, page] of [["a computer", {}], ["a phone", PHONE]]) test(`from end to end on ${size}: the person asks, an agent takes it and finishes`, async (t) => {
  const { b, p } = await scene(t, { page });
  const agent = mcp(b, "Juniper"), title = "Put the opening hours on the page";
  assert.deepEqual(await agent("queue_take"), { card: null });
  await p.click("#new");
  await p.has(".audience", "Who is it for?");
  await p.type("#field-title", title);
  await p.click(".choice", "For an agent");
  await p.has(".standing", "Still missing: What to deliver.");
  assert.deepEqual([await marks(p), await go(p)], [["deliver: missing"], "Save as a draft"]);
  assert.deepEqual(await fits(p), []);
  await p.click(".drawer .button.strong");
  await closed(p);
  await p.has(".toast", "Draft saved");
  // On a phone, the person looks at one column at a time.
  const look = (view) => page.touch && p.click(`.tab[data-view="${view}"]`);
  await look("you");
  await lands(p, title, "you");
  await p.has(".card .reason", "Draft. Missing: What to deliver");
  assert.deepEqual(await agent("queue_take"), { card: null }, "a draft is not in the queue");

  await p.click(".card-open", "Put the opening");
  await p.has(".why", "Draft. Missing: What to deliver");
  assert.deepEqual(await fits(p), []);
  await p.type("#field-ask-deliver", "A page with the hours of the seven days");
  await p.has(".standing", "It is complete");
  assert.deepEqual(await marks(p), ["deliver: ready"]);
  await p.click(".drawer .button.strong", "Save");
  await closed(p);
  await look("next");
  await lands(p, title, "next");
  await p.rest();

  const { card } = await agent("queue_take", { step: "Reading the page" });
  assert.deepEqual([card.title, card.brief], [title, { deliver: "A page with the hours of the seven days" }]);
  await look("working");
  await lands(p, title, "working");
  await p.has(".card .step", "Reading the page");
  await agent("card_done", { id: card.id });
  await look("done");
  await lands(p, title, "done");
  await p.rest();
});

test("what is being written survives closing, reloading and changing one's mind", async (t) => {
  const { b, p } = await scene(t);
  const values = () => p.run(() => [document.getElementById("field-title").value, document.querySelector(".audience input:checked").value, document.getElementById("field-ask-deliver")?.value, document.getElementById("field-due").value]);
  await p.click("#new");
  assert.equal(await p.run(() => document.querySelector(".back")), null);
  await p.key("Escape");
  await closed(p);
  assert.equal(await p.run(() => document.querySelector(".toast")), null, "nothing written, nothing said");
  await p.click("#new");
  await p.click(".choice", "For an agent");
  await p.type("#field-title", "Half a thought");
  await p.type("#field-ask-deliver", "Something with <b>bold</b>");
  await p.click(".extra > summary");
  await p.run(() => { const e = document.getElementById("field-due"); e.value = "2027-02-03"; e.dispatchEvent(new Event("input", { bubbles: true })); });
  await p.key("Escape");
  await closed(p);
  await p.has(".toast", "Your text is kept");
  await p.click("#new");
  const all = ["Half a thought", "agent", "Something with <b>bold</b>", "2027-02-03"];
  assert.deepEqual(await values(), all);
  await p.has(".back", "This is what you were writing.");
  // Reloaded with the panel open: nobody had the chance to close it.
  await open(b, p);
  assert.equal((await b.ask("GET", "/api/board")).cards.length, 0);
  await p.click("#new");
  assert.deepEqual(await values(), all);
  // For me, and then for an agent after all.
  await p.click(".choice", "For me");
  assert.equal(await go(p), "Add card");
  await p.key("Escape");
  await p.click("#new");
  await p.click(".choice", "For an agent");
  assert.deepEqual(await values(), all);
  // The server says no: the text stays, on the screen and for later.
  await p.cdp("Fetch.enable", { patterns: [{ urlPattern: "*/api/cards*" }] });
  const stop = p.on("Fetch.requestPaused", (m) => p.cdp("Fetch.fulfillRequest", { requestId: m.requestId, responseCode: 503, responseHeaders: [{ name: "content-type", value: "application/json" }], body: Buffer.from("{}").toString("base64") }));
  await p.click(".drawer .button.strong");
  await p.until("a word about it", () => document.querySelector(".notice").textContent);
  assert.deepEqual(await values(), all);
  stop();
  await p.cdp("Fetch.disable");
  p.problems.length = 0; // the browser complains about the 503
  await open(b, p);
  await p.click("#new");
  assert.deepEqual(await values(), all);
  await p.click(".drawer .button.strong", "Add to the queue");
  await closed(p);
  await lands(p, "Half a thought", "next");
  await p.click("#new");
  assert.deepEqual([await p.run(() => document.querySelector(".back")), (await values())[0]], [null, ""], "once added, it is a card and not a draft");
  await p.type("#field-title", "Another");
  await p.key("Escape");
  await p.click("#new");
  await p.click(".back button", "Start over");
  await p.key("Escape");
  await p.click("#new");
  assert.equal((await values())[0], "");
});

test("saving sends only what the person changed, and keeps what an agent did meanwhile", async (t) => {
  const { b, p } = await scene(t);
  const agent = mcp(b, "Juniper");
  const { id } = await b.ask("POST", "/api/cards", { title: "Buy the paint", for: "agent", brief: { deliver: "Two cans" }, tags: ["paint"] });
  await p.click(".card-open", "Buy the paint");
  await p.type("#field-note", "The green one");
  await agent("queue_take", { id, step: "Comparing prices" });
  await agent("card_update", { id, nextStep: "Ask for a price", tags: ["paint", "shop"], brief: { deliver: "Two cans and a brush" }, due: "2027-03-04" });
  await p.has(".notice", "This card changed while you were editing");
  await p.click(".drawer .button.strong", "Save");
  await closed(p);
  const [card] = (await b.ask("GET", "/api/board")).cards;
  assert.deepEqual([card.note, card.nextStep, card.tags, card.brief, card.due, card.column, card.agent?.name], ["The green one", "Ask for a price", ["paint", "shop"], { deliver: "Two cans and a brush" }, "2027-03-04", "working", "Juniper"]);
  // What the person did change is sent, also when it is taken away.
  await p.click(".card-open", "Buy the paint");
  await p.type("#field-ask-deliver", "Three cans");
  await p.type("#field-nextStep", "");
  await p.click(".drawer .button.strong", "Save");
  await closed(p);
  const [now] = (await b.ask("GET", "/api/board")).cards;
  assert.deepEqual([now.brief, now.nextStep, now.note, now.tags], [{ deliver: "Three cans" }, undefined, "The green one", ["paint", "shop"]]);
});

test("a card that is in the queue is not called a draft, and no answer is lost on the way", async (t) => {
  const { b, p } = await scene(t);
  const agent = mcp(b, "Juniper");
  await agent("card_add", { title: "From an agent" });
  assert.equal((await agent("queue_read")).cards.length, 1);
  await lands(p, "From an agent", "next");
  await p.click(".card-open", "From an agent");
  await p.has(".drawer", "What to deliver");
  assert.deepEqual([await marks(p), await p.run(() => document.querySelector(".standing").innerText.trim())], [[], ""]);
  await p.key("Escape");
  await closed(p);
  // For an agent, and then for me after all: the answer is in sight, and goes with the card.
  await p.click("#new");
  await p.type("#field-title", "Paint the door");
  await p.click(".choice", "For an agent");
  await p.type("#field-ask-deliver", "A green door");
  await p.click(".choice", "For me");
  assert.ok(await p.run(() => document.getElementById("field-ask-deliver").getClientRects().length), "still in sight");
  assert.deepEqual(await marks(p), []);
  await p.click(".drawer .button.strong", "Add card");
  await closed(p);
  await lands(p, "Paint the door", "next");
  const card = (await b.ask("GET", "/api/board")).cards.find((c) => c.title === "Paint the door");
  assert.deepEqual([card.for, card.brief], ["you", { deliver: "A green door" }]);
});

test("only the person settles it: said on the card, and out of the queue", async (t) => {
  const { b, p } = await scene(t);
  const agent = mcp(b, "Juniper");
  await b.ask("PATCH", "/api/rules", { owner: "Ana", personTag: "needs-ana" });
  const { id } = await agent("card_add", { title: "Sign the lease", tags: ["needs-ana"] });
  await lands(p, "Sign the lease", "next");
  await p.click(".card-open", "Sign the lease");
  await p.click(".extra > summary");
  assert.equal(await p.run(() => document.getElementById("field-tags").value), "needs-ana");
  await p.type("#field-assignee", "Ana");
  await p.click(".drawer .button.strong", "Save");
  await lands(p, "Sign the lease", "you");
  await p.has(".card .reason", "Only you can settle this");
  assert.deepEqual(await agent("queue_take"), { card: null });
  await p.rest();
  // By hand it goes to the agents all the same.
  await p.drag(await p.spot(".card h3"), await p.spot('.column[data-column="next"] h2'));
  await lands(p, "Sign the lease", "next");
  await p.rest();
  assert.equal(await p.run(() => document.querySelector(".card .reason")), null);
  assert.equal((await agent("queue_take")).card.id, id);
  // A card that waits says for whom, or that nobody said it.
  await b.ask("POST", "/api/cards", { title: "The paper", waitingFor: "Rui" });
  await b.ask("POST", "/api/cards", { title: "The ink", column: "waiting" });
  await p.has('.column[data-column="waiting"] .card', "Waiting for Rui");
  await p.has('.column[data-column="waiting"] .card', "Say who it is waiting for");
  await b.ask("PATCH", "/api/rules", { owner: null });
  await p.until("without the rule, not a word", () => !document.querySelector('[data-reason="unknown"]'));
});

test("the fields show only when they are filled, and a date that passed says so", async (t) => {
  const { b, p } = await scene(t);
  await b.ask("POST", "/api/cards", { title: "Plain" });
  await lands(p, "Plain", "next");
  assert.equal(await p.run(() => document.querySelector(".card .card-more, .card .reason, .card .step")), null);
  const bad = "<img src=x onerror=window.pwned=1>";
  await b.ask("POST", "/api/cards", { title: "Full", due: "2020-01-02", nextStep: bad, assignee: bad, tags: [bad.slice(0, 30)], for: "agent", brief: { deliver: bad } });
  await p.has(".card", "Overdue: ");
  assert.ok(await p.run(() => document.querySelector('.due[data-late="true"] svg') && !document.querySelector("#board img")), "a sign and words, not only a color");
  await p.click(".card-open", "Full");
  assert.deepEqual(await p.run((x) => [document.querySelectorAll("#drawer img").length, document.getElementById("field-nextStep").value === x, document.getElementById("field-ask-deliver").value === x, document.querySelector(".extra").open, document.querySelector(".facts").closest("details").open], bad), [0, true, true, false, false]);
  await p.has(".extra > summary", "Jan 2, 2020");
  // A wrong link inside the closed part opens it.
  await p.run(() => { document.getElementById("field-link").value = "nope"; });
  await p.click(".drawer .button.strong", "Save");
  await p.has("#problem-link", "http://");
  await p.type("#field-link", "");
  await p.click(".drawer .button.strong", "Save");
  await closed(p);
  await p.type("#search", "onerror full");
  await p.until("found by a field", () => document.querySelectorAll(".card").length === 1);
  assert.equal(await p.run(() => window.pwned), undefined);
});

test("the settings of the space: what to ask, and what only the person settles", async (t) => {
  const { b, p } = await scene(t);
  await b.ask("POST", "/api/cards", { title: "Ready", for: "agent", brief: { deliver: "x" } });
  await p.click("#settings");
  const checked = () => p.run(() => [...document.querySelectorAll(".check input")].map((x) => x.value + (x.checked ? " *" : "")));
  assert.deepEqual(await checked(), ["context", "deliver *", "check"]);
  await p.click(".check", "Context");
  await p.click(".drawer button", "Add a question");
  assert.equal(await p.run(() => document.activeElement.getAttribute("aria-label")), "Question 1");
  await p.type(".own-like", "Up to 200");
  await p.click(".drawer .button.strong", "Save");
  await p.has(".problem", "Write the question, or remove it.");
  await p.type(".own-name", "Budget");
  await p.type("#field-owner", "Ana");
  await p.click(".drawer .button.strong", "Save");
  await p.has("#problem-personTag", "Fill in both");
  await p.type("#field-personTag", "needs-ana");
  await p.key("Escape");
  await p.has(".question", "Close without saving?");
  await p.click(".drawer button", "Keep editing");
  await p.click(".drawer .button.strong", "Save");
  await closed(p);
  assert.deepEqual(await b.ask("GET", "/api/rules").then((r) => [r.owner, r.personTag, r.asks.map((a) => a.id)]), ["Ana", "needs-ana", ["context", "deliver", "budget"]]);
  await p.has(".card .reason", "Draft. Missing: Context and Budget");
  // The form asks the new questions, and shows the example of each.
  await p.click("#new");
  await p.click(".choice", "For an agent");
  assert.deepEqual(await marks(p), ["context: missing", "deliver: missing", "budget: missing"]);
  await p.has("#hint-ask-budget", "For example: Up to 200");
  await p.type("#field-ask-budget", "150");
  // Meanwhile the question goes away, by the command: the answer is still in front of the person.
  b.command(["space", "set", "main", "--ask", "deliver"]);
  await p.until("asked no more", () => !document.getElementById("field-ask-budget"));
  assert.equal(await p.run(() => document.getElementById("field-note").value), "Budget: 150");
  await p.key("Escape");
  await p.click("#settings");
  assert.deepEqual([await checked(), await p.run(() => document.querySelectorAll(".own li").length)], [["context", "deliver *", "check"], 0]);
  await p.key("Escape");
  await closed(p);
});

test("each space has its own questions", async (t) => {
  const { b, p } = await scene(t);
  b.command(["space", "new", "Studio"]);
  await p.has("#spaces", "Studio");
  b.command(["space", "set", "studio", "--ask", "Paper: Matte, 200 g"]);
  await p.click("#new");
  await p.click(".choice", "For an agent");
  await p.type("#field-title", "Print the leaflet");
  await p.type("#field-ask-deliver", "Fifty copies");
  await p.choose("#field-space", "studio");
  await p.until("the question of the studio", () => document.getElementById("field-ask-paper"));
  assert.equal(await p.run(() => document.getElementById("field-note").value), "What to deliver: Fifty copies");
  await p.type("#field-ask-paper", "Matte");
  await p.click(".drawer .button.strong", "Add to the queue");
  await closed(p);
  const { cards } = await b.ask("GET", "/api/board?space=studio");
  assert.deepEqual([cards[0].column, cards[0].brief], ["next", { paper: "Matte" }]);
  await p.click("#settings");
  assert.equal(await p.run(() => document.querySelectorAll(".own li").length), 1, "the last one used");
  await p.choose("#field-space", "main");
  await p.until("the main one", () => !document.querySelector(".own li"));
});

test("by keyboard and by ear", async (t) => {
  const { b, p } = await scene(t);
  await b.ask("PATCH", "/api/rules", { asks: ["context", "deliver"] });
  await p.click("#new");
  assert.equal(await p.run(() => document.activeElement.id), "field-title");
  await p.key("Tab", { shift: true });
  await p.key("ArrowDown");
  await p.until("for an agent", () => document.querySelector(".audience input:checked").value === "agent");
  const said = await p.run(() => ["field-ask-context", "field-ask-deliver"].map((id) => { const e = document.getElementById(id); return [e.labels[0].innerText.replace(/\s+/g, " "), e.getAttribute("aria-describedby").split(" ").map((x) => document.getElementById(x).textContent).join("").startsWith("For example: ")]; }));
  assert.deepEqual(said, [["Context missing", true], ["What to deliver missing", true]]);
  assert.equal(await p.run(() => document.querySelector(".standing").getAttribute("role")), "status");
  const { nodes } = await p.cdp("Accessibility.getFullAXTree");
  for (const role of ["button", "textbox", "radio", "combobox", "radiogroup", "group", "DisclosureTriangle"]) assert.ok(nodes.filter((n) => !n.ignored && n.role?.value === role).every((n) => role === "group" || n.name?.value), role + " without a name");
  await p.key("Escape");
  await p.click("#settings");
  assert.ok((await p.cdp("Accessibility.getFullAXTree")).nodes.filter((n) => !n.ignored && ["button", "textbox", "checkbox"].includes(n.role?.value)).every((n) => n.name?.value));
});

for (const [language, dark] of [["en-US", true], ["pt-BR", false]]) test(`390 px in ${language}: the settings and a full card fit`, async (t) => {
  const { b, p } = await scene(t, { page: { ...PHONE, language, dark } });
  await b.ask("PATCH", "/api/rules", { owner: "Ana", personTag: "needs-ana", asks: ["context", "deliver", "check", { name: "A question with a rather long name", example: "An example. ".repeat(16) }] });
  await b.ask("POST", "/api/cards", { title: "Everything filled in", for: "agent", due: "2020-01-02", assignee: "Ana", tags: ["needs-ana", "a-tag-without-a-single-space-x", "paper"], nextStep: "Compare the three offers", column: "you" });
  await p.click('.tab[data-view="you"]');
  await p.has(".card", language === "pt-BR" ? "Só você resolve" : "Only you can settle this");
  assert.ok(await p.run(() => document.documentElement.scrollWidth <= innerWidth));
  await p.click(".card-open", "Everything");
  assert.notEqual(await p.run(() => document.activeElement.id), "field-title", "the keyboard of the phone stays down");
  await p.click(".extra > summary");
  assert.deepEqual(await fits(p), []);
  await p.key("Escape");
  await p.click("#settings");
  await p.has("#drawer", language === "pt-BR" ? "O que só você resolve" : "What only you can settle");
  assert.deepEqual(await fits(p), []);
});
