// What stays with a card: comments, its history, what shows that it is done, and the archive.
import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { launch } from "./browser.mjs";
import { PHONE, scenes, open, closed, column, lands, fits, mcp } from "./scene.mjs";

let browser;
before(async () => { browser = await launch(); });
after(() => browser.close());
const scene = scenes(() => browser);
const said = (p) => p.run(() => [...document.querySelectorAll(".talk .said > li")].map((x) => x.querySelector("strong").textContent + ": " + x.querySelector(".note").textContent));
const look = (p, view) => p.run((v) => document.querySelector(`.tab[data-view="${v}"]`).click(), view); // on a phone one column shows at a time
const focus = (p) => p.run(() => document.activeElement.id || document.activeElement.textContent);

for (const [size, page] of [["a computer", {}], ["a phone", PHONE]]) test(`the person and an agent talk on a card, on ${size}`, async (t) => {
  const { b, p } = await scene(t, { page });
  const agent = mcp(b, "Juniper"), bad = '<img src=x onerror="window.pwned=1">\nand a second line';
  const { id } = await b.ask("POST", "/api/cards", { title: "Paint the wall", column: "you" });
  await p.click(".card-open");
  assert.equal(await p.run(() => document.querySelector(".talk").open), false, "nothing was said: it stays folded");
  await p.click(".talk > summary");
  await p.has(".talk", "No comments yet.");
  await p.click(".talk .button", "Comment");
  await p.has("#problem-comment", "Write the comment.");
  await p.type("#field-comment", "Which color?");
  await p.click(".talk .button", "Comment");
  await p.until("it is there", () => document.querySelectorAll(".talk .said > li").length === 1);
  assert.deepEqual([await said(p), await p.run(() => document.getElementById("field-comment").value), await focus(p)], [["You: Which color?"], "", "field-comment"]);
  // The answer arrives while the person is writing in two places. Nothing typed is lost.
  await p.type("#field-title", "Paint the back wall");
  await p.type("#field-comment", "I think");
  await agent("comment_add", { id, text: bad });
  await p.until("the answer", () => document.querySelectorAll(".talk .said > li").length === 2);
  assert.deepEqual(await said(p), ["You: Which color?", "Juniper: " + bad]);
  assert.deepEqual(await p.run(() => [document.getElementById("field-title").value, document.getElementById("field-comment").value, document.querySelector(".form .notice").textContent, document.querySelectorAll("#drawer img").length, window.pwned ?? null]), ["Paint the back wall", "I think", "", 0, null]);
  assert.deepEqual(await fits(p), []);
  await p.until("a screen reader hears it", () => document.getElementById("say").textContent === "Juniper commented on Paint the wall");
  // Saving the card keeps it open while a comment waits to be sent.
  await p.click(".form .button.strong", "Save");
  await p.has(".toast", "Saved.");
  assert.deepEqual([await p.run(() => document.getElementById("drawer").open), await focus(p), await p.run(() => document.getElementById("field-comment").value)], [true, "field-comment", "I think"]);
  await p.key("Escape");
  await p.has(".question", "Close without saving?");
  await p.click(".drawer button", "Discard changes");
  await closed(p);
  await p.until("how many", () => document.querySelector(".card .talked")?.innerText.includes("2"));
  await p.click(".card-open");
  await p.click(".jump", "2 comments");
  await p.until("the last one in view", () => { const r = document.querySelector(".talk .said > li:last-child").getBoundingClientRect(); return r.top > 0 && r.top < innerHeight; });
  // Deleting asks, and the safe answer has the focus.
  await p.click('.talk button[aria-label="Delete the comment by Juniper"]');
  await p.has(".talk .question", "It cannot be undone");
  assert.equal(await focus(p), "Keep it");
  await p.click(".talk .danger", "Delete");
  await p.until("one left", () => document.querySelectorAll(".talk .said > li").length === 1);
  assert.deepEqual((await agent("card_read", { id })).comments.map((c) => c.text), ["Which color?"]);
});

test("what is typed while a comment is on its way is not lost", async (t) => {
  const { b, p } = await scene(t);
  const { id } = await b.ask("POST", "/api/cards", { title: "Paint the wall" });
  await p.click(".card-open");
  await p.click(".talk > summary");
  await p.cdp("Fetch.enable", { patterns: [{ urlPattern: "*/comments*" }] });
  let held = null;
  const go = (m) => p.cdp("Fetch.continueRequest", { requestId: m.requestId }), stop = p.on("Fetch.requestPaused", (m) => { if (m.request.method === "POST") held = m; else go(m); });
  await p.type("#field-comment", "The first");
  await p.click(".talk .button", "Comment");
  while (!held) await new Promise((ok) => setTimeout(ok, 20));
  await p.run(() => { const e = document.getElementById("field-comment"); e.focus(); e.setSelectionRange(e.value.length, e.value.length); });
  await p.cdp("Input.insertText", { text: " and the second" });
  await go(held);
  await p.until("the first is there", () => document.querySelectorAll(".talk .said > li").length === 1);
  assert.deepEqual([await said(p), await p.run(() => document.getElementById("field-comment").value)], [["You: The first"], "and the second"]);
  await p.cdp("Fetch.disable");
  stop();
  await p.click(".talk .button", "Comment");
  await p.until("both are there", () => document.querySelectorAll(".talk .said > li").length === 2);
  assert.deepEqual([(await b.ask("GET", `/api/cards/${id}/comments`)).comments.map((c) => c.text), await p.run(() => document.getElementById("field-comment").value)], [["The first", "and the second"], ""]);
});

test("somebody finishes the card while the person writes the proof: it says so and keeps the text", async (t) => {
  const { b, p } = await scene(t);
  const agent = mcp(b, "Juniper");
  await b.ask("PATCH", "/api/rules", { proof: true });
  const { id } = await b.ask("POST", "/api/cards", { title: "Paint the wall" });
  await p.click(".stamp");
  await p.type("#field-proof", "Seen from the street");
  const proof = "https://example.com/run/1 all green, and checked by hand at https://example.com/wall.";
  await agent("card_done", { id, proof });
  await p.has("#problem-proof", "Someone else already finished this card.");
  await p.click(".drawer .button.strong", "Mark as done");
  await p.has("#problem-proof", "Someone else already finished this card.");
  assert.deepEqual(await p.run(() => [document.getElementById("drawer").open, document.getElementById("field-proof").value]), [true, "Seen from the street"]);
  assert.equal((await b.ask("GET", "/api/board")).cards[0].proof, proof);
  await p.key("Escape");
  await p.click(".drawer button", "Discard changes");
  await closed(p);
  await p.rest();
  // An address with words around it: all the words, and a link to the address only.
  const link = () => p.run(() => document.querySelector('.card a[aria-label^="Open the proof"]')?.href);
  await p.has(".card .step", "Proof: " + proof);
  assert.equal(await link(), "https://example.com/run/1");
  await b.ask("PATCH", "/api/cards/" + id, { proof: "Looks right (see https://example.com/wall)." });
  await p.has(".card .step", "Looks right (see https://example.com/wall).");
  for (const [n, around] of ["(https://example.com/N)", "Seen (https://example.com/N).", "All green ([https://example.com/N], by hand)", "Seen(https://example.com/N)"].entries()) {
    const words = around.replace("N", "in/" + n);
    await b.ask("PATCH", "/api/cards/" + id, { proof: words });
    await p.has(".card .step", words);
    assert.equal(await link(), "https://example.com/in/" + n, words);
  }
  await b.ask("PATCH", "/api/cards/" + id, { proof: "It is right: https://example.com/wall." });
  await p.has(".card .step", "It is right");
  assert.equal(await link(), "https://example.com/wall");
  await b.ask("POST", `/api/cards/${id}/archive`);
  await p.until("the notice of an empty board, which moves the columns", () => !document.getElementById("bar").hidden);
  await p.rest();
  await p.click(".stored-open");
  await p.click(".stored summary", "Paint the wall");
  await p.has(".stored-body .facts", "It is right: https://example.com/wall.");
  assert.equal(await p.run(() => [...document.querySelectorAll(".stored-body a")].map((a) => a.href).join()), "https://example.com/wall");
});

test("a long archive stays as it is while the board moves", async (t) => {
  const { b, p } = await scene(t);
  await Promise.all(Array.from({ length: 4 }, async (_, k) => { for (let n = k; n < 70; n += 4) await b.ask("POST", "/api/cards", { title: "Old " + n, column: "done", note: "Note " + n }); }));
  await b.ask("POST", "/api/archive");
  await p.until("the column is empty", () => document.querySelector("#column-done .count").textContent === "0"); // a column that empties under the pointer moves what was about to be clicked
  const rows = () => p.run(() => document.querySelectorAll(".stored > li").length);
  await p.click(".stored-open");
  await p.has("#drawer", "70 cards in here");
  assert.equal(await rows(), 50);
  await p.click(".drawer .button", "Show 20 more");
  await p.until("all of them", () => document.querySelectorAll(".stored > li").length === 70);
  const spot = await p.run(() => { const s = document.querySelectorAll(".stored summary")[65]; s.focus(); s.click(); return s.querySelector(".stored-title").textContent; });
  await p.has(".stored-body .note", spot.replace("Old", "Note"));
  // One more goes in, so the list is read again. Nothing else on it changes.
  const { id } = await b.ask("POST", "/api/cards", { title: "The new one", column: "done" });
  await b.ask("POST", `/api/cards/${id}/archive`);
  await p.has("#drawer", "71 cards in here");
  const now = () => p.run(() => [document.querySelectorAll(".stored > li").length, document.querySelector(".stored .stored-title").textContent, document.querySelector(".stored details[open] .stored-title")?.textContent, document.activeElement.querySelector(".stored-title")?.textContent]);
  assert.deepEqual(await now(), [71, "The new one", spot, spot]);
  // The one that is open leaves: the focus goes to the search, and the rest stays.
  const gone = (await b.ask("GET", "/api/archive?search=" + encodeURIComponent(spot))).cards.find((c) => c.title === spot);
  await b.ask("DELETE", `/api/cards/${gone.id}/archive`);
  await p.has("#drawer", "70 cards in here");
  assert.deepEqual([await rows(), await focus(p)], [70, "archive-search"]);
});

test("the history of a card says what changed, who changed it and when", async (t) => {
  const { b, p } = await scene(t);
  const agent = mcp(b, "Juniper"), { id } = await b.ask("POST", "/api/cards", { title: "Paint the wall", note: "White.", column: "next" });
  await agent("card_update", { id, title: "<b>Paint</b> the wall", tags: ["paper", "home"], due: "2099-04-12", note: "Blue." });
  await agent("work_start", { id, step: "Looking for the brush" });
  await p.until("the card in its new place", () => document.querySelector('.column[data-column="working"] .card'));
  await p.rest(); // a click on a card that is still on its way is lost
  await p.click(".card-open");
  assert.equal(await p.run(() => document.querySelectorAll(".said p").length), 0, "read only when somebody opens it");
  await p.click(".fold > summary", "History");
  const lines = () => p.run(() => [...document.querySelectorAll("ol.said > li")].map((x) => [x.querySelector("strong").textContent, !!Date.parse(x.querySelector("time").dateTime), ...[...x.querySelectorAll("p")].map((y) => y.textContent)]));
  await p.until("the lines", () => document.querySelectorAll("ol.said > li").length === 3);
  assert.deepEqual(await lines(), [
    ["Juniper", true, "Agent: Juniper", "Column: from Up next to Working"],
    ["Juniper", true, "Due date: Apr 12, 2099", "Note: Blue.", "Tags: paper and home", "Title: from Paint the wall to <b>Paint</b> the wall"],
    ["You", true, "Created the card."],
  ]);
  await b.ask("PATCH", "/api/cards/" + id, { due: null });
  await p.until("a new one, while it is open", () => document.querySelector("ol.said > li p")?.textContent === "Due date: removed. It was Apr 12, 2099");
});

for (const [size, page] of [["a computer", {}], ["a phone", PHONE]]) test(`a space that asks for proof, on ${size}`, async (t) => {
  const { b, p } = await scene(t, { page });
  const phone = !!page.touch;
  await b.ask("POST", "/api/cards", { title: "Paint the wall", column: "you" });
  await p.click(".stamp");
  await p.until("without the rule nothing is asked", () => document.querySelector('.column[data-column="done"] .card'));
  await p.click(".toast button", "Undo");
  await lands(p, "Paint the wall", "you");
  await p.click("#settings");
  await p.click(".check", "Ask for proof");
  await p.click(".drawer .button.strong", "Save");
  await closed(p);
  assert.equal((await b.ask("GET", "/api/rules")).proof, true);
  await p.rest();

  await p.click(".stamp");
  await p.has("#drawer h2", "Finish the card");
  assert.deepEqual([await focus(p), await column(p, "Paint the wall"), await fits(p)], ["field-proof", "you", []]);
  await p.click(".drawer .button.strong", "Mark as done");
  await p.has("#problem-proof", "This space asks for proof");
  await p.type("#field-proof", "Seen from the street");
  await p.key("Escape");
  await p.has(".question", "Close without saving?");
  await p.click(".drawer button", "Keep editing");
  await p.click(".drawer .button.strong", "Mark as done");
  await closed(p);
  await lands(p, "Paint the wall", "done");
  if (phone) await look(p, "done");
  await p.has(".card .result", "Seen from the street"); // the proof is what came out of it, in a few words
  await p.click(".toast button", "Undo");
  await lands(p, "Paint the wall", "you");
  if (phone) await look(p, "next");

  // The form of the card asks too, and a link becomes a link.
  await p.rest();
  await p.click(".card-open");
  await p.choose("#field-column", "done");
  await p.click(".drawer .button.strong", "Save");
  await p.has("#problem-proof", "This space asks for proof");
  await p.type("#field-proof", "https://example.com/wall.jpg");
  await p.click(".drawer .button.strong", "Save");
  await closed(p);
  await lands(p, "Paint the wall", "done");
  if (phone) await look(p, "done");
  assert.deepEqual(await p.run(() => { const a = document.querySelector('.card a[aria-label^="Open the proof"]'); return [a.href, a.rel, a.innerText.trim()]; }), ["https://example.com/wall.jpg", "noopener noreferrer", "Proof"]);
});

test("dragging to Done also asks for proof, and so does a rule that is newer than the page", async (t) => {
  const { b, p } = await scene(t);
  const { id } = await b.ask("POST", "/api/cards", { title: "Paint the wall", column: "you" });
  await lands(p, "Paint the wall", "you");
  await b.ask("PATCH", "/api/rules", { proof: true });
  // The page has heard of it. Then it is made to forget, as if the news were still on the way.
  await p.until("the new rule", async () => { const { S } = await import("/board.js"); return S.rules.main.proof; });
  await p.run(async () => { const { S } = await import("/board.js"); S.rules.main.proof = false; });
  await p.rest();
  await p.drag(await p.spot(".card h3"), await p.spot("#head-done"));
  await p.has("#drawer h2", "Finish the card");
  assert.equal((await b.ask("GET", "/api/board")).cards.find((c) => c.id === id).column, "you");
  await p.key("Escape");
  await closed(p);
  await lands(p, "Paint the wall", "you");
  await p.rest();
  await p.drag(await p.spot(".card h3"), await p.spot("#head-done"));
  await p.has("#drawer h2", "Finish the card");
  p.problems.length = 0; // the browser writes down the refusal
});

for (const [size, page] of [["a computer", {}], ["a phone", PHONE]]) test(`cards that are done go to the archive, are found there and come back, on ${size}`, async (t) => {
  const { b, p } = await scene(t, { page });
  const phone = !!page.touch, agent = mcp(b, "Juniper");
  const made = {};
  for (const [title, column] of [["Paint the wall", "done"], ["Buy the brush", "done"], ["Café menu", "done"], ["Water the ferns", "next"]]) made[title] = (await b.ask("POST", "/api/cards", { title, column, note: "About " + title })).id;
  await b.ask("POST", `/api/cards/${made["Café menu"]}/comments`, { text: "Printed on Monday" });
  if (phone) await look(p, "done");
  await lands(p, "Café menu", "done");
  await p.rest();
  await p.click(".card-open", "Café menu");
  await p.type("#field-title", "Café menus");
  await p.click(".drawer .button", "Put in the archive");
  await p.has(".form .notice", "Save what you changed first.");
  await p.type("#field-title", "Café menu");
  await p.click(".drawer .button", "Put in the archive");
  await closed(p);
  await p.until("it left the board", () => ![...document.querySelectorAll(".card h3")].some((x) => x.textContent === "Café menu"));
  await p.click(".toast button", "Undo");
  await lands(p, "Café menu", "done");
  await p.rest();

  await p.click(".stored-open", "Archive");
  await p.has("#drawer", "The archive is empty.");
  await p.click(".drawer .button", "Archive everything done");
  await p.has(".question", "Put the 3 cards that are done in the archive?");
  assert.equal(await focus(p), "Not now");
  await p.click(".drawer .actions .button", "Archive everything done");
  await p.has("#drawer", "3 cards in here");
  assert.equal(await p.run(() => document.querySelectorAll(".card").length), 1);
  assert.deepEqual((await agent("archive_read", { search: "cafe" })).cards.map((c) => c.title), ["Café menu"]);
  await p.type("#archive-search", "cafe");
  await p.has("#drawer", "1 card in here");
  await p.click(".stored summary", "Café menu");
  await p.has(".stored-body .note", "About Café menu");
  await p.has(".stored-body .talk", "Printed on Monday");
  assert.deepEqual([await fits(p), await p.run(() => document.querySelectorAll(".stored-body textarea, .stored-body .talk button").length)], [[], 0], "here it is only read");
  await p.click(".stored-body .button", "Bring back");
  await p.has(".toast", "It is back in Done.");
  await p.has("#drawer", "0 cards in here");
  assert.equal(await focus(p), "archive-search");
  await lands(p, "Café menu", "done");
  await p.key("Escape");
  await p.key("Escape");
  await closed(p);
  // It is still there after the page is read again, with everything it had.
  await open(b, p);
  if (phone) await look(p, "done");
  await p.click(".card-open", "Café menu");
  await p.has(".talk", "Printed on Monday");
});

test("a card that goes to the archive while somebody writes on it takes nothing away", async (t) => {
  const { b, p } = await scene(t);
  const { id } = await b.ask("POST", "/api/cards", { title: "Paint the wall", column: "done" });
  await p.click(".card-open");
  await p.type("#field-note", "Two coats");
  await b.ask("POST", `/api/cards/${id}/archive`);
  await p.has(".form .notice", "This card went to the archive.");
  assert.equal(await p.run(() => document.getElementById("field-note").value), "Two coats");
});

test("the archive, the comments and the history stay in their space", async (t) => {
  const { b, p } = await scene(t);
  b.command(["space", "new", "Studio"]);
  await p.has("#spaces", "Studio");
  for (const [space, title] of [["main", "Paint the wall"], ["studio", "Print the leaflet"]]) { const { id } = await b.ask("POST", "/api/cards?space=" + space, { title, column: "done" }); await b.ask("POST", `/api/cards/${id}/archive?space=${space}`); }
  await p.click(".stored-open");
  await p.has(".stored", "Paint the wall");
  assert.deepEqual(await p.run(() => [...document.querySelectorAll(".stored-title")].map((x) => x.textContent)), ["Paint the wall"]);
  await p.choose("#field-space", "studio");
  await p.has(".stored", "Print the leaflet");
  assert.deepEqual(await p.run(() => [...document.querySelectorAll(".stored-title")].map((x) => x.textContent)), ["Print the leaflet"]);
});
