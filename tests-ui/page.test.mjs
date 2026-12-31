// The page as a person uses it, with the real program behind it and only made-up data.
import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { launch, sleep } from "./browser.mjs";
import { board } from "./board.mjs";

let browser;
before(async () => { browser = await launch(); });
after(() => browser.close());

/** A page on its own board. At the end the console must be clean, unless the test expects noise. */
async function scene(t, { page: how, noisy, ...setup } = {}) {
  const b = await board(setup), p = await browser.page(how);
  t.after(async () => { await p.close(); await b.close(); if (!noisy) assert.deepEqual(p.problems, [], "the console is clean"); });
  await p.go(b.url);
  await p.until("the board", () => document.querySelector(".column"));
  await p.until("live", () => document.getElementById("live").dataset.line === "live");
  return { b, p };
}
const where = (p, title) => p.run((x) => [...document.querySelectorAll(".card")].find((c) => c.querySelector("h3").innerText === x || c.querySelector("h3").textContent === x)?.closest(".column").dataset.column ?? null, title);
const lands = (p, title, column) => p.until(`"${title}" in ${column}`, (x, col) => [...document.querySelectorAll(".card")].find((c) => c.querySelector("h3").textContent === x)?.closest(".column").dataset.column === col, title, column);

test("opens on a living example, with a way out of it", async (t) => {
  const { b, p } = await scene(t);
  await p.has("#demo-tag", "Demo");
  await p.has("#bar", "made-up agents");
  assert.equal(await p.run(() => document.querySelectorAll(".column").length), 5);
  assert.ok(await p.run(() => document.querySelectorAll(".bl-seat > .bl").length >= 2), "pieces sit on the cards");
  await p.within(40, "the example moves by itself", () => document.querySelectorAll('.column[data-column="working"] .card').length === 3);
  await p.rest();
  await p.click("#bar button", "Start empty");
  await p.has("#bar", "The board is empty");
  assert.equal(await p.run(() => document.querySelectorAll(".card, .agent").length), 0);
  assert.ok(await p.run(() => document.getElementById("demo-tag").hidden));
  assert.equal((await b.ask("GET", "/api/board")).demo, false);
  await p.click("#bar button", "See the example");
  await p.has(".card", "Pick the welcome message");
});

test("add, edit, move, finish, undo, reopen and delete a card", async (t) => {
  const { b, p } = await scene(t, { demo: false });
  await p.click("#new");
  await p.click(".drawer .button.strong");
  await p.has("#problem-title", "Write a title.");
  await p.type("#field-title", "Water the plants");
  await p.click(".extra > summary");
  await p.type("#field-project", "home");
  await p.type("#field-link", "javascript:alert(1)");
  await p.click(".drawer .button.strong");
  await p.has("#problem-link", "http://");
  await p.type("#field-link", "https://example.com/plants");
  await p.click(".drawer .button.strong");
  await lands(p, "Water the plants", "next");
  await p.until("the panel closes", () => !document.getElementById("drawer").open);

  await p.click(".card-open", "Water");
  await p.type("#field-title", "Water the ferns");
  await p.choose("#field-column", "waiting");
  await p.click(".drawer .button.strong", "Save");
  await lands(p, "Water the ferns", "waiting");
  await p.rest();

  await p.click(".stamp");
  await lands(p, "Water the ferns", "done");
  await p.until("stamped", () => document.querySelector('.card[data-bl-outcome="done"] .bl-seal'));
  await p.rest();
  await p.click(".toast button", "Undo");
  await lands(p, "Water the ferns", "waiting");
  await p.rest();
  assert.equal(await p.run(() => document.querySelectorAll(".bl-seal").length), 0, "the stamp is gone");
  await p.click(".stamp");
  await lands(p, "Water the ferns", "done");
  await p.rest();
  await p.click(".card .act");
  await lands(p, "Water the ferns", "next");
  await p.rest();
  assert.equal((await b.ask("GET", "/api/board")).cards[0].column, "next");

  await p.click(".card-open", "Water");
  await p.click(".drawer button", "Delete");
  assert.equal(await p.run(() => document.activeElement.textContent), "Keep it", "the safe answer has the focus");
  await p.click(".drawer .danger", "Delete");
  await p.until("no cards", () => !document.querySelector(".card"));
  assert.equal((await b.ask("GET", "/api/board")).cards.length, 0);
});

test("dragging a card moves it", async (t) => {
  const { b, p } = await scene(t, { demo: false });
  await b.ask("POST", "/api/cards", { title: "Drag me", column: "next" });
  await lands(p, "Drag me", "next");
  await p.rest();
  await p.drag(await p.spot(".card h3"), await p.spot('.column[data-column="working"] h2'));
  await lands(p, "Drag me", "working");
  await p.rest();
  assert.ok(await p.run(() => !document.getElementById("drawer").open && !document.querySelector("#stage > *, .lifted")), "nothing is left behind, and the card did not open");
  assert.equal((await b.ask("GET", "/api/board")).cards[0].column, "working");
});

test("events from outside carry the card, with its piece, and leave nothing behind", async (t) => {
  const { b, p } = await scene(t, { demo: false });
  const agent = b.agent("Juniper"), title = "Carried by its agent";
  const { id } = await b.ask("POST", "/api/cards", { title, column: "next" });
  await lands(p, title, "next");
  await p.rest();
  await agent("POST", `/api/cards/${id}/work`, { step: "Reading" });
  await p.until("on its way", () => document.querySelector(".card[data-bl-held]"));
  assert.deepEqual(await p.run(() => { const c = document.querySelector(".card[data-bl-held]"); return [getComputedStyle(c).position, !!document.querySelector(".bl-slot"), !!c.querySelector(".bl-seat > .bl")]; }), ["fixed", true, true]);
  await lands(p, title, "working");
  await p.rest();
  await p.has(".card .step", "Reading");
  assert.equal(await p.run(() => document.querySelector(".bl-seat > .bl").dataset.state), "working");
  await b.ask("PATCH", "/api/cards/" + id, { column: "done" });
  await lands(p, title, "done");
  await p.until("stamped, and the piece picked up", () => { const c = document.querySelector(".card"); return c.dataset.blOutcome === "done" && !c.querySelector(".bl") && !("blWorker" in c.dataset); });
  await p.rest();
});

test("a card that comes back from Done gets the return mark", async (t) => {
  const { b, p } = await scene(t, { demo: false });
  const { id } = await b.ask("POST", "/api/cards", { title: "Not so fast", column: "done" });
  await lands(p, "Not so fast", "done");
  await p.rest();
  await b.ask("PATCH", "/api/cards/" + id, { column: "you" });
  await lands(p, "Not so fast", "you");
  await p.until("marked", () => document.querySelector('.card[data-bl-outcome="returned"]'));
});

test("text from outside is only ever text, and only http links are links", async (t) => {
  const { b, p } = await scene(t, { demo: false });
  const bad = '<img src=x onerror="window.pwned=1"><script>window.pwned=1</script>';
  await b.ask("POST", "/api/cards", { title: bad, note: bad, project: "<b>p</b>", column: "you" });
  // The server refuses these; the page must not trust it. So they are put into the answer on its way.
  await p.cdp("Fetch.enable", { patterns: [{ urlPattern: "*/api/board*", requestStage: "Response" }] });
  const intercept = p.on("Fetch.requestPaused", async (m) => {
    const answer = await p.cdp("Fetch.getResponseBody", { requestId: m.requestId }).catch(() => null);
    if (!answer) return; // the page that asked is gone
    const { body, base64Encoded } = answer;
    const data = JSON.parse(base64Encoded ? Buffer.from(body, "base64").toString() : body), base = data.cards[0], now = new Date().toISOString();
    const agent = { id: "x", name: bad, kind: "codex", model: bad, state: "waiting", step: bad };
    data.cards.push({ ...base, id: "bad-1", title: "Bad link", link: "javascript:window.pwned=1", pulls: [{ url: "javascript:window.pwned=1", state: "open" }, { url: "data:text/html,x", state: null }], agent, reason: "input", updatedAt: now });
    data.cards.push({ ...base, id: "bad-2", title: "Good link", link: "https://example.com/a?b=<i>", pulls: [{ url: "https://example.com/r/pull/7", state: "merged" }], agent: null });
    data.agents = [{ ...agent, card: "bad-1", seenAt: now }];
    await p.cdp("Fetch.fulfillRequest", { requestId: m.requestId, responseCode: 200, responseHeaders: [{ name: "content-type", value: "application/json" }], body: Buffer.from(JSON.stringify(data)).toString("base64") }).catch(() => {}); // it may be gone by now too
  });
  t.after(intercept);
  await p.go(b.url);
  await p.has(".card h3", "<img src=x");
  await p.has(".card .step", "<script>");
  await p.has(".agent-name", "<img src=x");
  const safe = (area) => p.run((sel) => { const root = document.querySelector(sel); return { made: root.querySelectorAll("img, script, b, i, iframe").length, links: [...root.querySelectorAll("a")].map((a) => [new URL(a.href).protocol, a.rel, a.target].join(" ")) }; }, area);
  assert.deepEqual(await safe("#board"), { made: 0, links: Array(2).fill("https: noopener noreferrer _blank") });
  await p.click(".card-open", "Bad link");
  assert.deepEqual(await safe("#drawer"), { made: 0, links: [] });
  await p.key("Escape");
  await p.click(".card-open", "<img");
  assert.equal(await p.run(() => document.getElementById("field-title").value), bad);
  await sleep(200);
  assert.equal(await p.run(() => window.pwned), undefined);
});

test("the policy is closed: inline script and style do nothing", async (t) => {
  const { p } = await scene(t, { demo: false, noisy: true });
  await p.run(() => { const s = document.createElement("script"); s.textContent = "window.pwned = 1"; document.body.append(s); document.body.insertAdjacentHTML("beforeend", '<p id="z" style="position:fixed">z</p>'); });
  assert.equal(await p.run(() => window.pwned), undefined);
  assert.equal(await p.run(() => getComputedStyle(document.getElementById("z")).position), "static");
  assert.ok(p.problems.length >= 2);
});

test("keyboard: open, focus stays inside, close, walk between cards", async (t) => {
  const { b, p } = await scene(t, { demo: false });
  for (const [title, column] of [["One", "next"], ["Two", "next"], ["Three", "done"]]) await b.ask("POST", "/api/cards", { title, column });
  await lands(p, "Three", "done");
  await p.rest();
  await p.key("Tab");
  assert.equal(await p.run(() => document.activeElement.className), "skip", "the first stop is the skip link");
  const on = () => p.run(() => document.activeElement.closest(".card")?.querySelector("h3").textContent);
  await p.run(() => document.querySelector(".card-open").focus());
  await p.key("ArrowDown"); assert.equal(await on(), "Two");
  await p.key("ArrowRight"); assert.equal(await on(), "Three", "empty columns are skipped");
  await p.key("ArrowLeft"); await p.key("ArrowUp"); assert.equal(await on(), "One");
  await p.key("Enter");
  await p.until("open", () => document.getElementById("drawer").open);
  // The browser's own bar is a stop too, so focus may leave the page for one step; it never lands behind the panel.
  for (let i = 0; i < 15; i++) { await p.key("Tab"); assert.ok(await p.run(() => document.activeElement === document.body || document.getElementById("drawer").contains(document.activeElement)), "focus left the panel"); }
  await p.key("Escape");
  await p.until("closed", () => !document.getElementById("drawer").open);
  assert.equal(await on(), "One", "focus is back on the card");
  // Redrawing the card someone is on does not lose the focus.
  const one = (await b.ask("GET", "/api/board")).cards.find((c) => c.title === "One");
  await b.ask("PATCH", "/api/cards/" + one.id, { title: "One, edited" });
  await lands(p, "One, edited", "next");
  assert.equal(await on(), "One, edited");
  // Finishing from the keyboard keeps it too.
  await p.run(() => document.querySelector(".stamp").focus());
  await p.key("Enter");
  await lands(p, "One, edited", "done");
  await p.rest();
  assert.equal(await on(), "One, edited");
});

test("unsaved text survives Escape and changes from outside", async (t) => {
  const { b, p } = await scene(t, { demo: false });
  const { id } = await b.ask("POST", "/api/cards", { title: "Shared card" });
  await lands(p, "Shared card", "next");
  await p.click(".card-open");
  await p.type("#field-note", "my long text");
  await p.key("Escape");
  await p.has(".question", "Close without saving?");
  await p.click(".drawer button", "Keep editing");
  await b.ask("PATCH", "/api/cards/" + id, { title: "Shared card, from outside" });
  await p.has(".notice", "Your text is still here");
  assert.equal(await p.run(() => document.getElementById("field-note").value), "my long text");
  await p.click(".drawer .button.strong", "Save");
  await p.until("saved", () => !document.getElementById("drawer").open);
  assert.equal((await b.ask("GET", "/api/board")).cards[0].note, "my long text");
});

test("search and the agent filter", async (t) => {
  const { p } = await scene(t);
  await p.type("#search", "ACENTOS zzz");
  await p.has(".column .quiet", "No match here.");
  await p.type("#search", "show délivery");
  await p.until("one match", () => document.querySelectorAll(".card").length === 1);
  await p.type("#search", "");
  await p.click(".agent", "Comet");
  await p.has("#filter", "Only cards by Comet");
  assert.ok(await p.run(() => [...document.querySelectorAll(".card .who-name")].every((x) => x.textContent === "Comet")));
  await p.click("#filter button");
  await p.until("all back", () => document.querySelectorAll(".card").length === 10);
});

test("the line comes back by itself after the program restarts", async (t) => {
  const { b, p } = await scene(t, { demo: false, noisy: true });
  await b.stop();
  await p.has("#live", "Reconnecting");
  await p.click("#new");
  await p.type("#field-title", "Written offline");
  await p.click(".drawer .button.strong");
  await p.has(".notice", "Is it still running?");
  await b.start();
  await p.until("live again", () => document.getElementById("live").dataset.line === "live");
  await p.click(".drawer .button.strong");
  await lands(p, "Written offline", "next");
});

test("seven tabs at once: the hidden ones let go of their line, and come back up to date", async (t) => {
  const b = await board({ demo: false });
  const gone = await b.ask("POST", "/api/cards", { title: "Goes away", column: "next" });
  const tabs = [await browser.page()];
  t.after(async () => { await tabs[0].close(); await b.close(); });
  while (tabs.length < 7) tabs.push(await browser.page({ beside: tabs[0] }));
  // Without a window every tab counts as visible, so who is hidden is made up. The connections are real.
  const hide = (hidden) => { window.tabHidden = hidden; document.dispatchEvent(new Event("visibilitychange")); };
  const live = () => document.getElementById("live").dataset.line === "live";
  for (const [i, p] of tabs.entries()) {
    await p.cdp("Page.addScriptToEvaluateOnNewDocument", { source: `window.tabHidden = ${i < 6}; Object.defineProperty(document, "hidden", { get: () => window.tabHidden });` });
    p.cdp("Page.navigate", { url: b.url });
  }
  const seen = tabs[6], back = tabs[2];
  await seen.within(20, "the seventh tab to be live", live);
  await lands(back, "Goes away", "next");
  await sleep(6000);
  await seen.click("#new");
  await seen.type("#field-title", "Made in the visible tab");
  await seen.click(".drawer .button.strong");
  await lands(seen, "Made in the visible tab", "next");
  await b.ask("DELETE", "/api/cards/" + gone.id);
  await b.ask("POST", "/api/cards", { title: "Made elsewhere", column: "waiting" });
  await sleep(300);
  assert.equal(await where(back, "Made in the visible tab"), null, "a hidden tab has no line");
  await back.run(hide, false);
  await lands(back, "Made in the visible tab", "next");
  await lands(back, "Made elsewhere", "waiting");
  assert.equal(await where(back, "Goes away"), null, "nothing was missed");
  await back.until("live again", live);
});

test("says so when the board does not open, and tries again", async (t) => {
  const { b, p } = await scene(t, { demo: false, noisy: true });
  await p.cdp("Network.enable");
  await p.cdp("Network.setBlockedURLs", { urls: ["*/api/board*"] });
  await p.go(b.url);
  await p.has(".failed", "The board did not open");
  await p.cdp("Network.setBlockedURLs", { urls: [] });
  await p.click(".failed button", "Try again");
  await p.has("#bar", "The board is empty");
});

test("theme: follows the system, turns, and is remembered", async (t) => {
  const { b, p } = await scene(t, { page: { dark: true } });
  const theme = () => p.run(() => [document.documentElement.dataset.theme, getComputedStyle(document.body).backgroundColor]);
  assert.deepEqual(await theme(), ["dark", "rgb(25, 24, 21)"]);
  await p.click("#theme");
  await p.until("light", () => document.documentElement.dataset.theme === "light");
  await p.rest();
  await p.go(b.url);
  assert.deepEqual(await theme(), ["light", "rgb(243, 240, 234)"]);
});

test("reduced motion: the same facts, with no trip", async (t) => {
  const { b, p } = await scene(t, { demo: false, page: { still: true } });
  const { id } = await b.ask("POST", "/api/cards", { title: "Still", column: "next" });
  await lands(p, "Still", "next");
  await p.run(() => { window.moved = 0; new MutationObserver(() => { if (document.querySelector("[data-bl-moving], .bl-slot")) window.moved++; }).observe(document.body, { subtree: true, childList: true, attributes: true }); });
  await b.ask("PATCH", "/api/cards/" + id, { column: "done" });
  await lands(p, "Still", "done");
  await p.until("stamped", () => document.querySelector('.card[data-bl-outcome="done"]'));
  assert.equal(await p.run(() => window.moved), 0);
  assert.equal(await p.run(() => document.getAnimations().filter((a) => a.playState === "running").length), 0);
});

for (const language of ["en-US", "pt-BR"]) test(`390 px in ${language}: one column at a time, nothing spills, targets are big enough`, async (t) => {
  const { p } = await scene(t, { page: { width: 390, height: 844, touch: true, language } });
  await p.until("cards", () => document.querySelector(".card"));
  assert.equal(await p.run(() => document.documentElement.lang), language === "pt-BR" ? "pt-BR" : "en");
  for (const view of ["next", "working", "ready", "done"]) {
    await p.click(`.tab[data-view="${view}"]`);
    assert.deepEqual(await p.run(() => [...document.querySelectorAll(".column")].filter((c) => c.getClientRects().length).map((c) => c.dataset.column)), [view]);
    assert.ok(await p.run(() => document.documentElement.scrollWidth <= innerWidth), "spills sideways in " + view);
  }
  const small = await p.run(() => [...document.querySelectorAll("button, a, input")].filter((e) => { const r = e.getBoundingClientRect(); return r.width && r.top >= 0 && r.bottom < innerHeight && r.height < 36 && !e.matches(".card-open, .skip"); }).map((e) => e.className + " " + e.textContent.slice(0, 20)));
  assert.deepEqual(small, []);
  await p.click("#t3-open");
  await p.has("#drawer", language === "pt-BR" ? "não envia nada para fora" : "Boardlings sends nothing out.");
  assert.ok(await p.run(() => { const d = document.getElementById("drawer"); return d.scrollWidth <= d.clientWidth && d.clientWidth === innerWidth; }));
});

test("390 px: the header stays put while the line connects, drops and comes back", async (t) => {
  const { b, p } = await scene(t, { noisy: true, page: { width: 390, height: 844, touch: true } });
  await p.cdp("Network.enable");
  await p.cdp("Network.setBlockedURLs", { urls: ["*/api/live*"] });
  const top = () => p.run(() => ["#new", "#theme", "#t3-open", "#search"].map((s) => { const r = document.querySelector(s).getBoundingClientRect(); return [r.left, r.top].map(Math.round).join(); }).join(" "));
  const live = await top();
  await p.cdp("Page.addScriptToEvaluateOnNewDocument", { source: `window.EventSource = class extends EventTarget { constructor() { super(); window.line = this; } close() {} };` });
  await p.go(b.url);
  await p.until("the board, still connecting", () => document.querySelector(".card") && document.getElementById("live").dataset.line === "starting");
  assert.equal(await top(), live, "connecting");
  await p.run(() => window.line.onerror());
  await p.has("#live span", "Reconnecting");
  assert.equal(await top(), live, "reconnecting");
});

test("the agents list says what the card says", async (t) => {
  for (const [width, touch] of [[1440, false], [390, true]]) {
    const { p } = await scene(t, { page: { width, height: 844, touch } });
    // Who works goes first, so the one that asks is further along. In its place there is room for two words, in the color of the
    // card; what is read aloud has the words of the card, whole.
    await p.has(".agent.alert", "Asks you");
    await p.has(".card.alert .reason", "Waiting for your answer");
    const first = await p.run(() => { const a = document.querySelector(".agent.alert"), s = a.querySelector(".agent-state"), r = document.createElement("p"); r.className = "reason"; r.dataset.reason = "input"; document.body.append(r); const same = getComputedStyle(s).color === getComputedStyle(r).color; r.remove(); return { asks: document.querySelectorAll(".agent.alert").length, same, label: a.getAttribute("aria-label"), calls: document.querySelector("#crew-calls .crew-calls-text").textContent }; });
    assert.ok(first.asks >= 1 && first.same && first.label.includes("Waiting for your answer") && first.calls === (first.asks === 1 ? "1 needs you" : first.asks + " need you"), JSON.stringify(first));
    if (touch) assert.ok(await p.run(() => [...document.querySelectorAll(".agent")].some((a) => { const r = a.getBoundingClientRect(); return r.left < innerWidth - 40 && r.right > innerWidth; })), "the next one is cut by the edge");
  }
});

test("titles are whole at every width", async (t) => {
  const b = await board();
  t.after(() => b.close());
  await b.ask("POST", "/api/cards", { title: "A long title that goes on ".repeat(7).trim(), column: "you" });
  for (const width of [360, 390, 1000, 1200, 1320, 1440, 1920]) {
    const p = await browser.page({ width, height: 900, still: true });
    await p.go(b.url);
    await p.until("cards", () => document.querySelector(".card .bl"));
    for (const view of ["next", "working", "ready"]) {
      await p.run((v) => document.querySelector(`.tab[data-view="${v}"]`).click(), view);
      const bad = await p.run(() => [...document.querySelectorAll(".card")].filter((c) => c.getClientRects().length).flatMap((c) => {
        const open = c.querySelector(".card-open"), range = document.createRange(), out = [];
        range.selectNodeContents(open);
        const lines = [...range.getClientRects()], card = c.getBoundingClientRect(), hits = (el) => { const r = el?.getBoundingClientRect(); return r && lines.some((l) => l.right > r.left + 1 && l.left < r.right - 1 && l.bottom > r.top + 1 && l.top < r.bottom - 1); };
        if (open.scrollHeight > open.clientHeight + 2 || lines.some((l) => l.right > card.right || l.bottom > card.bottom)) out.push("cut: " + open.textContent);
        const small = [...c.querySelectorAll(".project, .who, .step, .reason, .chip")].filter((e) => { const r = e.getBoundingClientRect(), s = c.querySelector(".stamp")?.getBoundingClientRect(); return r.right > card.right || (s && r.right > s.left + 1 && r.left < s.right && r.bottom > s.top + 1 && r.top < s.bottom - 1); });
        if (small.length) out.push("small print: " + small.map((e) => e.className));
        if (hits(c.querySelector(".stamp")) || hits(c.querySelector(".bl-seat"))) out.push("covered: " + open.textContent);
        if (innerWidth >= 1000 && open.getBoundingClientRect().width > 0 && c.querySelector("h3").getBoundingClientRect().width < card.width - 32) out.push("narrow: " + open.textContent);
        return out;
      }));
      assert.deepEqual(bad, [], width + " " + view);
    }
    await p.close();
  }
});

test("what a screen reader gets", async (t) => {
  const { b, p } = await scene(t);
  const { nodes } = await p.cdp("Accessibility.getFullAXTree");
  const named = (role) => nodes.filter((n) => !n.ignored && n.role?.value === role).map((n) => n.name?.value ?? "");
  for (const role of ["button", "link", "searchbox", "region", "navigation", "heading"]) assert.ok(named(role).every(Boolean), "a " + role + " has no name");
  assert.ok(["To do", "Working", "Ready", "Shipped"].every((name) => named("region").some((r) => r.startsWith(name))));
  assert.ok(named("button").some((n) => n.includes("Needs you")), "what needs the person is a button to press, not a place");
  assert.ok(named("button").some((n) => n.startsWith("Mark as done: ")));
  assert.equal(named("image").filter((n) => ["peg", "bell", "barrel", "cone"].includes(n)).length, 0, "pieces stay quiet");
  await b.ask("POST", "/api/cards", { title: "Say it", column: "next" });
  await p.until("moves are announced", () => /moved to|Done:|New card/.test(document.getElementById("say").textContent));
  assert.equal(b.output.includes("panicked"), false);
});
