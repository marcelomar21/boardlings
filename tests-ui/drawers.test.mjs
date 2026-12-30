// Two drawers on one board: what was done and put away, and the conversations that stopped. Each has only its own.
import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { launch } from "./browser.mjs";
import { board } from "./board.mjs";
import { approve, fakeT3, thread } from "./fake-t3.mjs";
import { PHONE, closed, fits, lands, open } from "./scene.mjs";

let browser;
before(async () => { browser = await launch(); });
after(() => browser.close());

const ago = (minutes) => new Date(Date.now() - minutes * 6e4).toISOString();
const settled = (minutes) => ({ settled: true, settledAt: ago(minutes) });
async function scene(t, page, threads) {
  const t3 = await fakeT3(threads), b = await board({ demo: false, t3: t3.origin }), p = await browser.page(page);
  t.after(async () => { await p.close(); await b.close(); await t3.close(); assert.deepEqual(p.problems, [], "the console is clean"); });
  await approve(b);
  for (let i = 0; i < 200 && (await b.ask("GET", "/api/board")).cards.length < threads.length; i++) await new Promise((ok) => setTimeout(ok, 50));
  const change = (id, status, more) => { const i = t3.threads.findIndex((x) => x.threadId === id); t3.threads[i] = thread(id, t3.threads[i].title, status, more); };
  const look = async (view) => { if (page.touch) await p.click(`.tab[data-view="${view}"]`); };
  return { t3, b, p, change, look };
}
const count = (p) => p.run(() => [document.querySelector("#resting .count")?.textContent, document.querySelector("#column-done .count").textContent].map(Number));
const titles = (p, selector) => p.run((s) => [...document.querySelectorAll(s)].map((x) => x.textContent), selector);
const shut = async (p) => { await p.click(".drawer-top button"); await closed(p); };

for (const [size, page] of [["a computer", {}], ["a phone", PHONE]]) test(`what is done, what was put away and what stopped are three things, on ${size}`, async (t) => {
  const { t3, b, p, look } = await scene(t, { ...page, still: true }, [
    ...[1, 2, 3].map((n) => thread("rest-" + n, "Stopped " + n, "completed", { updatedAt: ago(n) })), ...[1, 2].map((n) => thread("settled-" + n, "Settled " + n, "completed", settled(60 * n))),
  ]);
  await b.ask("PATCH", "/api/rules", { proof: true });
  for (let n = 1; n <= 12; n++) {
    await b.ask("POST", "/api/cards", { title: "Mine " + n, column: "done", proof: "Seen " + n });
    await new Promise((ok) => setTimeout(ok, 3)); // two of the same millisecond have no order
  }
  await open(b, p);
  await look("done");
  await p.has("#column-done .more", "See all (14)");
  assert.deepEqual(await count(p), [3, 14], "what stopped is not done");
  assert.deepEqual(await titles(p, "#column-done h3"), Array.from({ length: 10 }, (_, i) => "Mine " + (12 - i)));
  assert.equal((await titles(p, "#column-done .card .step"))[0], "Proof: Seen 12");
  await p.click("#column-done .more");
  assert.deepEqual((await titles(p, "#column-done h3")).slice(10), ["Mine 2", "Mine 1", "Settled 1", "Settled 2"]);

  // What stopped was not finished: nothing to prove, to comment on, to look back at or to put away.
  await p.click("#resting");
  await p.has("#drawer h2", "Resting");
  assert.deepEqual(await titles(p, "#drawer .stored-title"), ["Stopped 1", "Stopped 2", "Stopped 3"]);
  await p.click(".stored summary", "Stopped 1");
  await p.has(".stored-body .facts", "Stopped");
  assert.doesNotMatch(await p.text("#drawer"), /Finished|Proof|Comment|History|archive every|Bring back/i);
  assert.equal(await p.run(() => document.querySelectorAll("#drawer .talk, #drawer .fold, #drawer textarea").length), 0);
  await shut(p);

  // The archive takes only the cards of the board.
  await p.click("#column-done .stored-open", "Archive");
  await p.has("#drawer h2", "Archive");
  await p.click(".drawer .button", "Archive everything done");
  await p.has(".question", "Put the 12 cards that are done in the archive?");
  await p.click(".drawer .actions .button", "Archive everything done");
  await p.has("#drawer", "12 cards in here");
  await p.until("twelve rows", () => document.querySelectorAll(".stored > li").length === 12);
  assert.ok((await titles(p, "#drawer .stored-title")).every((x) => x.startsWith("Mine ")));
  assert.deepEqual([await count(p), await fits(p)], [[3, 2], []]);
  await shut(p);

  // Ten more end later. One that comes back is in sight, although it was finished before all of them.
  await open(b, p);
  t3.threads.push(...Array.from({ length: 10 }, (_, i) => thread("later-" + i, "Later " + i, "completed", settled(-60))));
  await p.until("ten more", () => document.querySelector("#column-done .count").textContent === "12");
  await look("done");
  await p.click("#column-done .stored-open", "Archive");
  await p.click(".stored summary", "Mine 1");
  await p.click(".stored-body .button", "Bring back");
  await p.has(".toast", "It is back in Done.");
  await p.has("#drawer", "11 cards in here");
  await shut(p);
  const back = (await b.ask("GET", "/api/board")).cards.find((c) => c.source === "you").title;
  await lands(p, back, "done");
  assert.deepEqual(await count(p), [3, 13]);
});

test("a search says what is in each of the two, and leads to it", async (t) => {
  const { b, p, change } = await scene(t, { still: true }, [thread("a", "Rewire the lamp", "completed"), thread("b", "Sweep the floor", "completed"), thread("c", "Test the lamp", "running")]);
  b.command(["space", "new", "Studio"]);
  const stored = async (space, title) => { const { id } = await b.ask("POST", "/api/cards?space=" + space, { title, column: "done" }); await b.ask("POST", `/api/cards/${id}/archive?space=${space}`); };
  for (const [space, title] of [["main", "Buy a lamp"], ["main", "Lamp shade"], ["main", "Buy a brush"], ["studio", "Lamp of the studio"]]) await stored(space, title);
  await open(b, p);
  await p.has("#spaces", "Studio");
  const lines = () => titles(p, "#archive-found:not([hidden]) .filter > span");
  await p.type("#search", "lamp");
  await p.has("#resting-found", "1 conversation found in Resting");
  await p.has("#archive-found", "2 cards found in the archive");
  assert.deepEqual(await lines(), ["Main · 2 cards found in the archive", "Studio · 1 card found in the archive"]);
  await p.click("#archive-found .filter:last-child button", "See it there");
  await p.has("#drawer h2", "Archive");
  await p.has("#drawer .stored-title", "Lamp of the studio");
  assert.deepEqual(await p.run(() => [document.getElementById("field-space").value, document.getElementById("archive-search").value, document.querySelectorAll(".stored > li").length]), ["studio", "lamp", 1]);
  await shut(p);
  await p.click("#resting-found button");
  await p.has("#drawer h2", "Resting");
  assert.deepEqual(await titles(p, "#drawer .stored-title"), ["Rewire the lamp"]);
  await shut(p);

  // One more is put away meanwhile: what was found stays until the new answer. One space alone says only what is its own.
  await p.run(() => { const el = document.getElementById("archive-found"); window.gone = 0; new MutationObserver(() => { if (el.hidden) window.gone++; }).observe(el, { attributes: true, attributeFilter: ["hidden"] }); });
  await stored("main", "Lamp oil");
  await p.has("#archive-found", "Main · 3 cards found in the archive");
  assert.equal(await p.run(() => window.gone), 0);
  await p.click('.space-pick[data-space="studio"]');
  await p.until("only that one", () => document.getElementById("archive-found").innerText.startsWith("1 card found in the archive"));
  assert.deepEqual([await lines(), await p.run(() => document.getElementById("resting-found").hidden)], [["1 card found in the archive"], true]);
  await p.click('.space-pick[data-space="all"]');
  await p.has("#archive-found", "Main · 3 cards found in the archive");

  // Only one conversation was asked for: no card of the archive is of it, and once it stops it is found in the other drawer.
  await p.click('.agent[data-agent$="t3-c"]');
  await p.until("neither", () => document.getElementById("resting-found").hidden && document.getElementById("archive-found").hidden);
  change("c", "completed");
  await p.has("#resting-found", "1 conversation found in Resting");
  assert.deepEqual(await lines(), []);
  await p.click("#filter button", "Show all");
  await p.has("#resting-found", "2 conversations found in Resting");
  await p.has("#archive-found", "Main · 3 cards found in the archive");
  await p.type("#search", "");
  await p.until("nothing is looked for", () => document.getElementById("resting-found").hidden && document.getElementById("archive-found").hidden);
});

test("what a search found leads to its own space, also after another one comes or goes", async (t) => {
  const { b, p } = await scene(t, { still: true }, []);
  b.command(["space", "new", "Studio"]);
  const stored = async (space, title) => { const { id } = await b.ask("POST", "/api/cards?space=" + space, { title, column: "done" }); await b.ask("POST", `/api/cards/${id}/archive?space=${space}`); return id; };
  const leads = async (row, space, title) => {
    await p.click(`#archive-found .filter:${row}-child button`, "See it there");
    await p.has("#drawer .stored-title", title);
    assert.equal(await p.run(() => document.getElementById("field-space").value), space);
    await shut(p);
  };
  await stored("studio", "Lamp of the studio");
  await open(b, p);
  await p.has("#spaces", "Studio");
  await p.type("#search", "lamp");
  await p.has("#archive-found", "Studio · 1 card found in the archive");
  const id = await stored("main", "Lamp oil");
  await p.has("#archive-found", "Main · 1 card found in the archive");
  await leads("first", "main", "Lamp oil");
  await leads("last", "studio", "Lamp of the studio");
  await b.ask("DELETE", `/api/cards/${id}/archive?space=main`);
  await p.until("only the studio", () => document.querySelectorAll("#archive-found .filter").length === 1);
  await leads("last", "studio", "Lamp of the studio");
});

test("what a search found stays when a space does not answer", async (t) => {
  const { b, p } = await scene(t, { still: true }, []);
  b.command(["space", "new", "Studio"]);
  const stored = async (space, title) => { const { id } = await b.ask("POST", "/api/cards?space=" + space, { title, column: "done" }); await b.ask("POST", `/api/cards/${id}/archive?space=${space}`); };
  const lines = () => titles(p, "#archive-found:not([hidden]) .filter > span");
  await stored("main", "Lamp oil");
  await stored("studio", "Lamp of the studio");
  await open(b, p);
  await p.has("#spaces", "Studio");
  await p.type("#search", "lamp");
  await p.has("#archive-found", "Studio · 1 card found in the archive");

  // The network fails for the first space only, and the same is asked again.
  await p.run(() => {
    window.failed = 0; window.answers = window.fetch;
    window.fetch = (url, more) => /archive.*space=main/.test(String(url)) ? (window.failed++, Promise.reject(new TypeError("Failed to fetch"))) : window.answers(url, more);
  });
  await stored("studio", "Lamp shade");
  await p.has("#archive-found", "Studio · 2 cards found in the archive");
  assert.ok(await p.run(() => window.failed) > 0, "the first space was asked");
  assert.deepEqual(await lines(), ["Main · 1 card found in the archive", "Studio · 2 cards found in the archive"]);

  await p.run(() => { window.fetch = window.answers; });
  await stored("main", "Lamp wick");
  await p.has("#archive-found", "Main · 2 cards found in the archive");
});

test("a late failure of an older search does not take what the same search found since", async (t) => {
  const { b, p } = await scene(t, { still: true }, []);
  const { id } = await b.ask("POST", "/api/cards?space=main", { title: "Lamp oil", column: "done" });
  await b.ask("POST", `/api/cards/${id}/archive?space=main`);
  await open(b, p);

  // The first search for the lamp hangs; everything after it answers.
  await p.run(() => {
    const answers = window.fetch;
    window.fetch = (url, more) => !window.late && /archive.*search=lamp/.test(String(url)) ? new Promise((_, fail) => { window.late = fail; }) : answers(url, more);
  });
  await p.type("#search", "lamp");
  await p.until("the first search to hang", () => !!window.late);
  await p.type("#search", "chair");
  await p.type("#search", "lamp");
  await p.has("#archive-found", "1 card found in the archive");
  await p.run(async () => { window.late(new TypeError("Failed to fetch")); await new Promise((done) => setTimeout(done, 100)); });
  assert.deepEqual(await titles(p, "#archive-found:not([hidden]) .filter > span"), ["1 card found in the archive"]);
});

test("a conversation that stops is not finished, whatever the space asks of its cards", async (t) => {
  const { b, p, change } = await scene(t, {}, [thread("a", "Rewire the lamp", "running")]);
  await b.ask("PATCH", "/api/rules", { owner: "Ana", personTag: "needs-ana", asks: ["deliver", "check"], proof: true });
  await open(b, p);
  await p.click(".card-open", "Rewire the lamp");
  change("a", "completed");
  await p.has("#drawer .facts", "Stopped");
  assert.match(await p.text("#drawer .facts"), /Column\s+Resting/);
  assert.doesNotMatch(await p.text("#drawer"), /Finished|Proof|Draft|Only you|Comment|History/);
  await p.until("a screen reader hears where it went", () => document.getElementById("say").textContent === "Rewire the lamp moved to Resting");
  await shut(p);
  await p.rest();
  assert.deepEqual([await count(p), await p.run(() => document.querySelectorAll('.card, [data-bl-outcome="done"]').length)], [[1, 0], 0]);
  change("a", "running");
  await lands(p, "Rewire the lamp", "working");
  assert.equal(await p.run(() => document.querySelectorAll(".card .reason, .card .stamp, .card .step").length), 0);
});
