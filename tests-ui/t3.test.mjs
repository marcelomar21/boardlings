// The T3 Code panel in every situation, against a made-up T3 Code, and the access key page.
import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { languages } from "../web/strings.js";
import { launch, sleep } from "./browser.mjs";
import { board } from "./board.mjs";
import { approve, fakeT3, thread } from "./fake-t3.mjs";

let browser;
before(async () => { browser = await launch(); });
after(() => browser.close());

test("not found, then found at the address the person types; plain http to another computer is refused", async (t) => {
  const t3 = await fakeT3(), b = await board(), p = await browser.page();
  t.after(async () => { await p.close(); await b.close(); await t3.close(); });
  await p.go(b.url);
  await p.click("#bar button", "Connect T3 Code");
  await p.has("#t3-now", "T3 Code was not found");
  await p.has("#drawer", "Not affiliated with or endorsed by T3 Code.");
  await p.type("#t3-origin", "http://t3.example.com:3773");
  await p.click(".look button");
  await p.has("#t3-problem", "http only works for a T3 Code on this computer");
  for (const bad of ["t3.example.com", "ftp://t3.example.com", "https://user:x@t3.example.com"]) {
    await p.type("#t3-origin", bad);
    await p.click(".look button");
    await p.has("#t3-problem", "Use the address T3 Code shows");
  }
  await p.type("#t3-origin", t3.origin);
  await p.click(".look button");
  await p.has("#t3-now", "T3 Code is running");
  assert.deepEqual(p.problems, []);
});

for (const from of ["#t3-open", "#bar .strong"]) test(`390 px, the way in for someone new: the example, T3 Code found, one tap on ${from}, right after opening`, async (t) => {
  const t3 = await fakeT3(), b = await board({ t3: t3.origin });
  t.after(async () => { await b.close(); await t3.close(); });
  for (let i = 0; i < 6; i++) { // straight after loading, where the header used to jump
    const p = await browser.page({ width: 390, height: 844, touch: true, dark: i % 2 > 0 });
    await p.go(b.url);
    await p.until("the example", () => document.querySelector(".card"));
    await p.click(from);
    await p.has("#t3-now button.strong", "Connect T3 Code");
    assert.ok(await p.run(() => document.getElementById("drawer").open));
    assert.deepEqual(p.problems, []);
    await p.close();
  }
});

test("connect, watch, lose, find again, expire, connect again, disconnect", async (t) => {
  const t3 = await fakeT3([
    thread("a", "Fix the flaky sign-in", "running"), thread("b", "Which color for the button?", "running", { waitingForInput: true }),
    thread("c", "<img src=x onerror=alert(1)>", "running"),
  ]);
  const b = await board({ t3: t3.origin }), p = await browser.page();
  t.after(async () => { await p.close(); await b.close(); await t3.close(); });
  await b.ask("POST", "/api/cards", { title: "My own card" });
  await p.go(b.url);
  await p.click("#t3-open");
  await p.has("#t3-now", "T3 Code is running");
  await p.has(".code-help", "If T3 Code asks for a code");

  const approve = async () => {
    const n = p.opened.length;
    await p.click("#t3-now button", "Connect");
    await p.has("#t3-now", "Approve in T3 Code");
    await p.has(".code-help code", "t3 auth pairing create --scope orchestration:read");
    for (let i = 0; i < 100 && !p.opened[n]?.url.includes("/oauth/authorize"); i++) await new Promise((ok) => setTimeout(ok, 50));
    assert.ok(p.opened[n].url.startsWith(t3.origin + "/oauth/authorize"), "the approval page opened in a new tab");
    const page = await fetch(p.opened[n].url).then((r) => r.text()), back = /href="([^"]+)"/.exec(page)[1].replace(/&amp;/g, "&");
    assert.equal((await fetch(back)).status, 200);
    await p.cdp("Page.bringToFront"); // the person comes back from the approval tab, which had hidden this one
    await p.has("#t3-now", "Connected");
  };
  await approve();
  await p.has(".t3-text", "Showing 3 conversations.");
  await p.key("Escape");
  await p.has('.column[data-column="working"] .card', "Fix the flaky sign-in");
  await p.has('.column[data-column="working"] .card:has(.flag)', "Waiting for your answer"); // it stays where the work is, and calls
  await p.has(".card h3", "<img src=x");
  assert.ok(await p.run(() => document.getElementById("demo-tag").hidden && !document.querySelector(".card img")), "the example is gone");

  // A mirror: a link to the conversation, and nothing to edit.
  await p.click(".card-open", "Fix the flaky");
  await p.has("#drawer", "mirrors a conversation");
  assert.deepEqual(await p.run(() => [document.querySelectorAll("#drawer input, #drawer textarea").length, document.querySelector("#drawer .button[href]").getAttribute("href")]), [0, "http://127.0.0.1:3773/t/a"]);
  await p.key("Escape");
  assert.equal(await p.run(() => [...document.querySelectorAll(".card")].filter((c) => c.querySelector(".stamp")).length), 1, "only the person's own card can be finished here");

  t3.threads[0] = thread("a", "Fix the flaky sign-in", "completed", { settled: true, settledAt: new Date().toISOString() });
  // It ended: it waits in Ready for the person to look, and approving it is not a change to the conversation.
  await p.has('.column[data-column="ready"] .card', "Fix the flaky sign-in");
  await p.rest();
  await p.click('.column[data-column="ready"] .card .approve');
  await p.has(".toast", "1 card approved");
  await p.has('.column[data-column="done"] .card', "Fix the flaky sign-in");
  await p.rest();

  t3.up = false;
  await p.has("#bar", "stopped answering");
  await p.click("#bar button", "Details");
  await p.has("#t3-now", "T3 Code is not answering");
  t3.up = true;
  // By itself it could take up to a minute. The answer to the click ("still lost") is held until the news is on the page: it must not undo it.
  let answer;
  const stop = p.on("Fetch.requestPaused", (m) => { answer = m.requestId; });
  await p.cdp("Fetch.enable", { patterns: [{ urlPattern: "*/api/t3/find", requestStage: "Response" }] });
  await p.click("#t3-now button", "Look again");
  await p.has(".t3-state", "Connected");
  for (let i = 0; i < 100 && !answer; i++) await new Promise((ok) => setTimeout(ok, 50));
  await p.cdp("Fetch.continueRequest", { requestId: answer });
  await p.until("the answer to be read", () => !document.querySelector("#t3-now button:disabled"));
  await p.cdp("Fetch.disable");
  stop();
  await p.has("#t3-now", "Connected");

  t3.tokens.clear();
  await p.has("#t3-now", "The approval expired");
  await approve();

  await p.click("#t3-now button", "Disconnect");
  await p.has(".question", "Disconnect T3 Code?");
  assert.equal(await p.run(() => document.activeElement.textContent), "Stay connected");
  await p.click("#t3-now .danger", "Disconnect");
  await p.has("#t3-now", "T3 Code is running");
  await p.has(".toast", "removed from T3 Code");
  assert.equal(t3.revoked, 2, "once after the 401, once now");
  await p.key("Escape");
  await p.until("only the person's card is left", () => [...document.querySelectorAll(".card h3")].map((x) => x.textContent).join() === "My own card");
  assert.deepEqual([...t3.calls].sort(), ["t3_environment_links", "t3_project_list", "t3_thread_list"], "no conversation was opened");
  assert.deepEqual(p.problems, []);
});

// The page opens the approval tab by itself, so a blocker of pop-ups has to be on for this to prove anything.
test("the approval tab opens with a real click, and when it is blocked there is a button for it", async (t) => {
  const t3 = await fakeT3(), b = await board({ t3: t3.origin }), p = await browser.page({ language: "pt-BR" });
  t.after(async () => { await p.close(); await b.close(); await t3.close(); });
  await p.go(b.url);
  await p.has("#bar button", "Conectar o T3 Code");
  const blocks = await p.run(() => { const tab = window.open("about:blank", "_blank"); tab?.close(); return tab === null; }); // nobody clicked anything yet
  if (!blocks && !process.env.CI) return t.skip("this browser has no blocker of pop-ups; set BOARDLINGS_CHROME to a whole one");
  assert.ok(blocks, "the blocker is on");
  p.opened.length = 0;
  const approval = async (n) => { for (let i = 0; i < 100 && !p.opened[n]?.url.includes("/oauth/authorize"); i++) await sleep(50); assert.ok(p.opened[n]?.url.startsWith(t3.origin + "/oauth/authorize")); await p.cdp("Page.bringToFront"); };

  // A click made by a program is not a person's: the browser blocks the tab.
  await p.run(() => document.getElementById("t3-open").click());
  await p.has("#t3-now button.strong", "Conectar o T3 Code");
  await p.run(() => document.querySelector("#t3-now button.strong").click());
  await p.has("#t3-problem", "O navegador não abriu a aba do T3 Code");
  await p.has("#t3-now a.strong", "Abrir a página de aprovação");
  assert.equal(p.opened.length, 0, "it was blocked");
  await p.click("#t3-now a.strong");
  await approval(0);

  // A person's click, through the mouse.
  await p.click("#t3-now button", "Começar de novo");
  await approval(1);
  await p.has("#t3-now a.strong", "Abrir a página de aprovação");
  await p.until("no complaint", () => !document.getElementById("t3-problem").textContent);
  assert.deepEqual(p.opened.length, 2);
});

for (const [scope, head, told] of [["orchestration:read", "t3ConnectedHead", null], ["orchestration:read orchestration:operate", "t3FoundHead", "t3_not_read_only"]]) test(`the word about a blocked tab goes when the approval is over: ${told || "connected"}`, async (t) => {
  const t3 = await fakeT3(), b = await board({ t3: t3.origin }), p = await browser.page({ language: "pt-BR" }), say = languages.pt;
  t.after(async () => { await p.close(); await b.close(); await t3.close(); });
  t3.scope = scope;
  await p.go(b.url);
  await p.run(() => { window.open = () => null; });
  await p.click("#t3-open");
  await p.click("#t3-now button.strong", say.connectT3);
  await p.has("#t3-problem", say.t3Blocked);
  const url = await p.run(() => document.querySelector("#t3-now a.strong").href);
  await fetch(/href="([^"]+)"/.exec(await fetch(url).then((r) => r.text()))[1].replace(/&amp;/g, "&"));
  await p.has("#t3-now h3", say[head]);
  if (told) await p.has("#t3-now .told", say[told]);
  assert.deepEqual(await p.run(() => [document.getElementById("t3-problem").textContent, document.querySelectorAll("#t3-now a.strong").length]), ["", 0]);
});

test("the button for the approval page is there even when the news that it waits comes late", async (t) => {
  const t3 = await fakeT3(), b = await board({ t3: t3.origin }), p = await browser.page();
  t.after(async () => { await p.close(); await b.close(); await t3.close(); });
  await p.go(b.url);
  await p.click("#t3-open");
  await p.has("#t3-now button.strong", "Connect T3 Code");
  await p.run(async () => { const { Source } = await import("/data.js"), { deliver } = Source.prototype; window.open = () => null; Source.prototype.deliver = function (event) { setTimeout(() => deliver.call(this, event), 1500); }; });
  await p.click("#t3-now button.strong");
  await p.has("#t3-problem", "did not open");
  await sleep(2000);
  await p.has("#t3-now a.strong", "Open the approval page");
});

test("an approval that gives more than Read only is refused, given back, and the panel says what to do", async (t) => {
  const t3 = await fakeT3([thread("a", "One", "running")]), b = await board({ demo: false, t3: t3.origin }), p = await browser.page();
  t.after(async () => { await p.close(); await b.close(); await t3.close(); });
  t3.scope = "orchestration:read orchestration:operate";
  await approve(b);
  await p.go(b.url);
  await p.click("#t3-open");
  await p.has("#t3-now .told", "Connect again. Right before you approve, check that “Read only” is still chosen");
  assert.deepEqual([t3.tokens.size, t3.revoked, t3.calls.size], [0, 1, 0]);
  t3.scope = "orchestration:read";
  await approve(b);
  await p.has("#t3-now", "Showing 1 conversation.");
});

test("disconnecting while T3 Code is closed says what is left to do", async (t) => {
  const t3 = await fakeT3([thread("a", "One", "running")]), b = await board({ t3: t3.origin }), p = await browser.page();
  t.after(async () => { await p.close(); await b.close(); await t3.close(); });
  await b.ask("GET", "/api/board");
  let url;
  for (let i = 0; i < 100 && !url; i++) url = await b.ask("POST", "/api/t3/connect").then((r) => r.url, () => new Promise((ok) => setTimeout(ok, 50)));
  const back = /href="([^"]+)"/.exec(await fetch(url).then((r) => r.text()))[1].replace(/&amp;/g, "&");
  await fetch(back);
  await p.go(b.url);
  await p.has(".t3-state", "Connected");
  t3.up = false;
  await p.click("#t3-open");
  await p.click("#t3-now button", "Disconnect");
  await p.click("#t3-now .danger", "Disconnect");
  await p.has("#t3-problem", "Settings → Sharing & access");
  // Still there for whoever comes back later, after the board looked for T3 Code by itself.
  await p.has("#t3-now", "T3 Code was not found");
  await p.key("Escape");
  await p.click("#t3-open");
  await p.has("#t3-now", "Revoke Boardlings there");
});


test("sign out: only where a key was asked for", async (t) => {
  const open = await board(), b = await board({ host: "0.0.0.0" }), p = await browser.page(), q = await browser.page({ width: 390, height: 844, touch: true });
  t.after(async () => { await p.close(); await q.close(); await open.close(); await b.close(); });
  await p.go(open.url);
  await p.until("the board", () => document.querySelector(".card"));
  assert.ok(await p.run(() => document.getElementById("leave").hidden), "no key, no button");
  await q.go(b.url);
  await q.type("#key", await b.key());
  await q.key("Enter");
  await q.until("the board", () => document.querySelector(".card"));
  const cookie = "boardlings_session=" + (await q.cdp("Network.getCookies", { urls: [b.url] })).cookies.find((c) => c.name === "boardlings_session").value;
  const read = () => fetch(b.url + "/api/board", { headers: { Cookie: cookie } }).then((r) => r.status);
  assert.equal(await read(), 200);
  let busy = 503;
  const seen = [];
  t.after(q.on("Fetch.requestPaused", async (m) => { seen.push([m.request.method, m.request.headers["X-Boardlings"], m.request.headers["Content-Type"]].join(" ")); await (busy ? q.cdp("Fetch.fulfillRequest", { requestId: m.requestId, responseCode: busy }) : q.cdp("Fetch.continueRequest", { requestId: m.requestId })); }));
  await q.cdp("Fetch.enable", { patterns: [{ urlPattern: "*/api/leave" }] });
  await q.click("#leave");
  await q.has(".toast.bad", "still signed in");
  assert.equal(await q.run(() => location.pathname), "/");
  busy = 401; // "you are out", when the board still opens
  await q.until("no toast", () => { document.querySelector(".toast.bad")?.remove(); return !document.querySelector(".toast.bad"); });
  await q.click("#leave");
  await q.has(".toast.bad", "still signed in");
  assert.equal(await q.run(() => location.pathname), "/");
  busy = 0;
  await q.click("#leave");
  await q.until("the key page", () => location.pathname === "/enter");
  assert.deepEqual(seen, Array(3).fill("POST 1 application/json"));
  assert.equal(await read(), 401, "a copy of the cookie is worth nothing");
});

test("the access key page", async (t) => {
  const b = await board({ host: "0.0.0.0" }), p = await browser.page({ width: 390, height: 844, touch: true, language: "pt-BR", dark: true });
  t.after(async () => { await p.close(); await b.close(); });
  const key = await b.key();
  await p.go(b.url);
  await p.has("h1", "Digite a chave de acesso");
  await p.has("main", "só quem tem a chave"); // true with --host, --public-url and --require-key
  assert.equal(await p.run(() => location.pathname), "/enter");
  assert.deepEqual(p.problems, [], "everything the page needs opens without the key");
  await p.click("#go");
  await p.has("#problem", "Digite a chave.");
  await p.type("#key", "wrong");
  await p.key("Enter");
  await p.has("#problem", "não funcionou");
  assert.equal(await p.run(() => document.activeElement.id), "key");
  p.problems.length = 0; // the browser logs the 401 of the wrong key by itself
  await p.type("#key", key);
  await p.key("Enter");
  await p.until("the board", () => location.pathname === "/" && document.querySelector(".card"));
  assert.deepEqual(p.problems, []);
  await p.cdp("Network.clearBrowserCookies");
  await b.stop();
  await b.start();
  await p.until("back to the key when the access is gone", () => location.pathname === "/enter");
});
