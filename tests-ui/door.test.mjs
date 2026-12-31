// The doors on the page: making and revoking one, the cards that come through it, and what was left out.
import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { launch, sleep } from "./browser.mjs";
import { PHONE, scenes, closed, column, lands, fits } from "./scene.mjs";

let browser;
before(async () => { browser = await launch(); });
after(() => browser.close());
const scene = scenes(() => browser);
const knock = (b, password, body) => fetch(b.url + "/door/errors", { method: "POST", headers: { Authorization: "Bearer " + password, "Content-Type": "application/json" }, body: JSON.stringify({ fingerprint: body.title, ...body }) }).then((r) => r.status);
const doors = (p) => p.run(() => [...document.querySelectorAll(".doors li strong")].map((x) => x.textContent));
const open = async (p) => { await p.click("#settings"); await p.click(".drawer button", "See the doors"); await p.until("the doors", () => document.querySelector(".door-view .doors li, .door-view .quiet:not([hidden])")); };

for (const [size, page] of [["a computer", {}], ["a phone", PHONE]]) test(`the person makes a door and revokes it, on ${size}`, async (t) => {
  const { b, p } = await scene(t, { page });
  await b.ask("PATCH", "/api/rules", { asks: [] }); // or the card would be a draft
  await open(p);
  await p.has(".door-view", "No doors yet.");
  await p.click(".drawer button", "Create door");
  await p.has("#problem-doorName", "Use letters");
  await p.type("#field-doorName", "shop");
  // What was typed is not lost by accident.
  await p.key("Escape");
  await p.has(".question", "Close without saving?");
  await p.click(".drawer button", "Keep editing");
  await p.click(".drawer button", "Create door");
  await p.until("the password", () => document.querySelector(".fresh code"));
  await p.until("the focus on what is new", () => document.activeElement.textContent === "The door shop is ready");
  const [password, curl] = await p.run(() => [...document.querySelectorAll(".fresh code")].map((x) => x.textContent));
  assert.match(password, /^bd_[\w-]{40,}$/);
  assert.ok(curl.includes(b.url + "/door/errors") && curl.includes(password));
  assert.deepEqual([await doors(p), await fits(p)], [["shop"], []]);
  assert.equal(await knock(b, password, { title: "It broke" }), 202);
  await lands(p, "It broke", "next");
  // The password was on the screen once.
  await p.key("Escape");
  await closed(p);
  await open(p);
  assert.equal(await p.run((x) => document.documentElement.outerHTML.includes(x) || Object.values(localStorage).join().includes(x), password), false);
  await p.click(".doors button", "Revoke");
  await p.has(".question", "Revoke the door shop?");
  assert.equal(await p.run(() => document.activeElement.textContent), "Keep it", "the safe answer has the focus");
  await p.click(".doors .danger");
  await p.until("it is gone", () => !document.querySelector(".doors li"));
  assert.equal(await p.run(() => document.activeElement.textContent), "Doors of this space");
  assert.equal(await knock(b, password, { title: "It broke" }), 401);
});

test("a card says that it came through a door, and its text stays text", async (t) => {
  const { b, p } = await scene(t, {});
  await b.ask("PATCH", "/api/rules", { asks: [] });
  const password = b.command(["door", "new", "shop"]), bad = '<img src=x onerror="window.pwned=1"><b>bold</b>';
  assert.equal(await knock(b, password, { title: bad, detail: bad + "\nmail " + ["ana", "example.com"].join("@"), project: bad }), 202);
  await lands(p, bad, "next");
  assert.deepEqual(await p.run(() => [document.querySelector(".card .from-door").textContent, document.querySelectorAll(".card img, .card b").length, window.pwned ?? null]), ["Came through the door shop1 time", 0, null]);
  await p.click(".card-open");
  await p.has(".outside", "A program sent this through the door shop. Nobody checked the text.");
  assert.deepEqual(await p.run(() => [document.querySelectorAll(".drawer img, .drawer b").length, document.getElementById("field-note").value.endsWith("mail [removed: email]")]), [0, true]);
  // One more time while the person writes: the count changes, and nothing is asked of whoever is writing.
  await p.type("#field-title", "A better title");
  assert.equal(await knock(b, password, { title: bad, times: 4 }), 202);
  await p.until("the new count", () => [...document.querySelectorAll(".facts dt")].some((x) => x.textContent === "Times" && x.nextElementSibling.textContent === "5"));
  assert.deepEqual(await p.run(() => [document.getElementById("field-title").value, document.querySelector(".form .notice").textContent]), ["A better title", ""]);
  await p.click(".form .button.strong", "Save");
  await closed(p);
  await lands(p, "A better title", "next");
  await p.click(".card-open");
  await p.click(".fold > summary", "History");
  await p.until("who made it", () => [...document.querySelectorAll(".said strong")].some((x) => x.textContent === "Door shop"));
  await p.key("Escape");
  await closed(p);
  // The search finds it by its door.
  await p.type("#search", "shop");
  assert.equal(await column(p, "A better title"), "next");
});

test("a card of a door that is done is in Done and not in the drawer, and one that comes back leaves the count of the archive", async (t) => {
  const { b, p } = await scene(t, {});
  await b.ask("PATCH", "/api/rules", { asks: [] });
  const password = b.command(["door", "new", "shop"]);
  assert.equal(await knock(b, password, { title: "It broke" }), 202);
  await lands(p, "It broke", "next");
  const [{ id }] = (await b.ask("GET", "/api/board")).cards;
  await b.ask("PATCH", "/api/cards/" + id, { column: "done" });
  await lands(p, "It broke", "done");
  assert.equal(await p.run(() => document.getElementById("resting").hidden), true, "only conversations rest");
  await b.ask("POST", `/api/cards/${id}/archive`);
  await p.type("#search", "shop");
  await p.has("#archive-found", "1 card found in the archive");
  assert.equal(await column(p, "It broke"), null);
  await sleep(1100); // the date of what is done has whole seconds, and what came before it only adds to the card
  assert.equal(await knock(b, password, { title: "It broke", last: new Date().toISOString() }), 202);
  await lands(p, "It broke", "next");
  await p.until("the archive has it no more", () => document.getElementById("archive-found").hidden);
});

test("what a door left out is told until the person has read it", async (t) => {
  const { b, p } = await scene(t, {});
  const password = b.command(["door", "new", "shop", "--per-hour", "1"]);
  const first = await knock(b, password, { title: "One" });
  assert.deepEqual([first, await knock(b, password, { title: "Two" })], [202, 429]);
  await p.until("the notice", () => /^1 error from the door shop was left out since .+: it passed 1 an hour\./.test(document.getElementById("bar").textContent));
  await p.until("a screen reader hears it", () => document.getElementById("say").textContent === "Errors from the door shop are being left out");
  await p.click("#bar button", "Got it");
  await p.until("it goes", () => document.getElementById("bar").hidden);
  assert.deepEqual((await b.ask("GET", "/api/board")).leftOut, []);
  assert.equal(await p.run(() => document.activeElement.id), "board");
});

test("two doors left something out: each notice has its own button, and the focus goes from one to the other", async (t) => {
  const { b, p } = await scene(t, {});
  for (const door of ["shop", "site"]) {
    const password = b.command(["door", "new", door, "--per-hour", "1"]);
    assert.deepEqual([await knock(b, password, { title: "One" }), await knock(b, password, { title: "Two" })], [202, 429]);
  }
  const notice = () => p.until("a notice", () => /from the door (shop|site) was left out/.exec(document.getElementById("bar").textContent)?.[1]);
  const first = await notice();
  await p.click("#bar button", "Got it");
  await p.until("the other notice", (first) => { const x = document.getElementById("bar").textContent; return x.includes("from the door ") && !x.includes("the door " + first); }, first);
  assert.equal(await p.run(() => document.getElementById("bar").contains(document.activeElement)), true);
  await p.click("#bar button", "Got it");
  await p.until("both go", () => document.getElementById("bar").hidden);
  assert.deepEqual((await b.ask("GET", "/api/board")).leftOut, []);
});

test("a door with too many cards says so, and what an agent finished does not repeat its text", async (t) => {
  const { b, p } = await scene(t, {});
  await b.ask("PATCH", "/api/rules", { asks: [] });
  const password = b.command(["door", "new", "shop", "--per-hour", "1000"]), key = b.command(["key", "new", "builder"]);
  let n = 0;
  await Promise.all([1, 2, 3, 4].map(async () => { while (n < 202) assert.equal(await knock(b, password, { title: "Error " + ++n }), 202); }));
  await p.until("the notice", () => /^\d errors? from the door shop (was|were) left out since .+ Doors have as many cards here as they may/.test(document.getElementById("bar").textContent));
  const agent = (path, body, method = "POST") => fetch(b.url + path, { method, headers: { Authorization: "Bearer " + key, "Content-Type": "application/json" }, body: JSON.stringify(body) }).then((r) => r.json());
  const { card } = await agent("/api/queue/take", { step: "Reading" });
  assert.match(card.title, /^Error /);
  assert.equal((await agent("/api/cards/" + card.id, { column: "done" }, "PATCH")).column, "done");
  await p.until("what it finished", () => [...document.querySelectorAll(".agent-step")].some((x) => x.textContent === "Finished a card from the door shop"));
});
