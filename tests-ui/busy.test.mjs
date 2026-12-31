// A board as full as a real one: a hundred conversations, accounts with nicknames, long titles, several projects and spaces.
import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { localAgent, modelName } from "../web/said.js";
import { launch } from "./browser.mjs";
import { board } from "./board.mjs";
import { approve, busy, fakeT3, NICKNAMES, PROJECTS } from "./fake-t3.mjs";

let browser, t3, b;
before(async () => {
  [browser, t3] = await Promise.all([launch(), fakeT3(busy())]);
  t3.projects = PROJECTS;
  b = await board({ demo: false, t3: t3.origin });
  b.command(["space", "new", "Studio"]);
  b.command(["space", "new", "A space with a rather long name"]);
  await approve(b);
  for (let i = 0; i < 100 && (await b.ask("GET", "/api/t3/projects")).projects.length < PROJECTS.length; i++) await new Promise((ok) => setTimeout(ok, 50));
  await b.ask("POST", "/api/t3/projects", { id: "p3", space: "studio" });
});
after(async () => { await browser.close(); await b.close(); await t3.close(); });

/** What sticks out of its box, or is cut without an ellipsis. */
const outside = () => {
  const out = [], name = (e) => `${e.className || e.tagName}: ${e.textContent.slice(0, 50)}`;
  if (document.documentElement.scrollWidth > innerWidth) out.push(`the page is ${document.documentElement.scrollWidth} wide`);
  const cut = (e) => getComputedStyle(e).overflowX !== "visible";
  for (const box of document.querySelectorAll(".card, .agent, .filter, .column h2, .space-pick, .drawer")) {
    if (!box.getClientRects().length) continue;
    const edge = box.getBoundingClientRect();
    for (const e of box.querySelectorAll("*")) {
      if (!e.getClientRects().length || e.closest("svg, .sr, .bl-seat, .code-help")) continue;
      let up = e.parentElement;
      while (up !== box && !cut(up)) up = up.parentElement;
      const r = e.getBoundingClientRect();
      if (up === box && (r.right > edge.right + 1 || r.left < edge.left - 1)) out.push(name(e));
      if (cut(e) && e.scrollWidth > e.clientWidth + 1 && getComputedStyle(e).textOverflow !== "ellipsis" && !e.matches("select, input")) out.push("cut, " + name(e));
    }
  }
  for (const who of document.querySelectorAll(".card .who")) if (who.getClientRects().length && who.offsetHeight > 24) out.push("two lines, " + name(who));
  return [...new Set(out)];
};
const open = async (t, page) => {
  const p = await browser.page({ still: true, ...page });
  t.after(() => p.close());
  await p.go(b.url);
  await p.until("the conversations", () => document.querySelectorAll(".card").length > 60 && document.querySelectorAll(".agent").length > 60);
  return p;
};

for (const [width, height, touch] of [[360, 780, true], [390, 844, true], [768, 1024, true], [1000, 800], [1200, 800], [1320, 900], [1440, 900], [1920, 1080]]) test(`${width} px: nothing sticks out, and the nickname of an account is nowhere`, async (t) => {
  const p = await open(t, { width, height, touch });
  for (const view of ["next", "working", "ready", "done"]) {
    await p.run((v) => document.querySelector(`.tab[data-view="${v}"]`).click(), view);
    assert.deepEqual(await p.run(outside), [], view);
  }
  // Its last run failed, so it needs the person: with only those on the board it is in sight, in Working, however many are at work.
  await p.click("#needs");
  await p.run(() => document.querySelector('.tab[data-view="working"]').click());
  assert.deepEqual(await p.run(outside), [], "only what needs the person");
  await p.click(".card-open", "Averylongtitle");
  assert.deepEqual(await p.run(outside), [], "a conversation");
  const page = () => document.documentElement.outerHTML, private_ = async () => { const html = await p.run(page); return NICKNAMES.filter((x) => html.includes(x)); };
  assert.deepEqual(await private_(), []);
  await p.key("Escape");
  await p.click("#filter button");
  await p.until("everything again", () => document.getElementById("filter").hidden);
  await p.click("#t3-open");
  await p.until("the projects", () => document.querySelectorAll(".place").length === 5);
  assert.deepEqual(await p.run(outside), [], "the T3 Code panel");
  await p.key("Escape");
  await p.click(".agent.conversation");
  await p.until("the filter", () => !document.getElementById("filter").hidden);
  assert.deepEqual(await p.run(outside), [], "one conversation");
  assert.deepEqual(await private_(), []);
  assert.deepEqual(p.problems, []);
});

test("a conversation is told by its title, and its agent and model have readable names", async (t) => {
  // An agent with a key keeps the name of the key.
  const work = b.agent("builder"), card = await work("POST", "/api/cards", { title: "Rebuild the index" });
  await work("POST", `/api/cards/${card.id}/work`, { step: "Reading the logs" });
  const p = await open(t, {});
  const agent = (id) => p.run((id) => { const e = document.querySelector(`[data-agent$="${id}"]`); return [".agent-name", ".agent-doing"].map((s) => e.querySelector(s).textContent).concat(e.getAttribute("aria-label")); }, id);
  const title = "Make the importer resume after a crash (1)";
  const [name, doing, label] = await agent("t3-busy-0"), start = title + ", Working", end = ". Show only this conversation. Claude · Opus 5.6";
  assert.deepEqual([name, doing], [title, "Claude · Opus 5.6"]);
  // Between the state and the rest, the label says for how long it has been at it, and nothing else.
  assert.ok(label.startsWith(start) && label.endsWith(end) && /^(, (Just started|Working for \d+ [a-z]+))?$/.test(label.slice(start.length, -end.length)), label);
  assert.equal((await agent("t3-busy-9"))[1], "Codex · GPT-5.1 Codex Max");
  assert.equal((await agent("t3-busy-4"))[1], "Some New · model-x");
  assert.deepEqual((await agent("builder")).slice(0, 2), ["builder", "Reading the logs"]);
  const names = await p.run(() => [...document.querySelectorAll(".agent.conversation .agent-name")].map((e) => e.textContent));
  assert.equal(new Set(names).size, names.length, "no two look the same");
  assert.equal(await p.run(() => document.querySelector('.card[data-id$="t3-busy-0"] .who').textContent), "Claude Opus 5.6"); // the style draws the dot between them

  await p.click(".agent", title);
  await p.has("#filter", "Only this conversation: " + title);
  assert.equal(await p.run(() => document.querySelectorAll(".card").length), 1);
  await p.click("#filter button");
  for (const words of ["importer resume crash (1)", "opus 5.6 (1)", "claude-opus-5-6 (1)"]) {
    await p.type("#search", words);
    await p.until(words, () => { const all = [...document.querySelectorAll(".card h3")]; return all.length > 0 && all.length < 30 && all.some((e) => e.textContent.endsWith("(1)")); });
  }
  await p.type("#search", NICKNAMES[0]);
  await p.until("no match for a nickname", () => !document.querySelector(".card"));
});

test("a folder of the version before, opened with T3 Code closed: no nickname on the page", async (t) => {
  const { DatabaseSync } = await import("node:sqlite").catch((error) => { if (process.env.CI) throw error; return {}; });
  if (!DatabaseSync) return t.skip("this Node.js has no node:sqlite");
  const t3 = await fakeT3(busy(20)), b = await board({ demo: false, t3: t3.origin }), p = await browser.page();
  t.after(async () => { await p.close(); await b.close(); await t3.close(); });
  await approve(b);
  for (let i = 0; i < 100 && (await b.ask("GET", "/api/board")).cards.length < 20; i++) await new Promise((ok) => setTimeout(ok, 50));
  await b.stop();
  t3.up = false;
  const file = new DatabaseSync(b.data + "/board.db"); // as 0.2.0 wrote it
  for (const [table, field, at] of [["cards", "data", "$.agent"], ["agents", "data", "$"], ["events", "body", "$.agent"], ["events", "body", "$.card.agent"]]) file.exec(`UPDATE ${table} SET ${field}=json_set(${field},'${at}.name',${field}->>'${at}.kind') WHERE source='t3' AND ${field}->>'${at}.kind' LIKE '%\\_%' ESCAPE '\\'`);
  assert.ok(file.prepare("SELECT count(*) n FROM cards WHERE data->>'$.agent.name' LIKE '%corner_desk'").get().n > 0);
  file.close();
  await b.start();
  await p.go(b.url);
  await p.until("the conversations", () => document.querySelectorAll(".card").length === 18 && document.querySelector("#resting .count").textContent === "2" && document.querySelector(".agent.conversation"));
  const html = await p.run(() => document.documentElement.outerHTML);
  assert.deepEqual(NICKNAMES.filter((x) => html.includes(x)), []);
  assert.ok(html.includes("Claude"));
  await p.type("#search", NICKNAMES[0]);
  await p.until("no match for a nickname", () => !document.querySelector(".card"));
});

test("the name of a model", () => {
  for (const [id, name] of [
    ["claude-opus-5-6", "Opus 5.6"], ["claude-opus-5", "Opus 5"], ["claude-fable-5-2[1m]", "Fable 5.2 (1M)"], ["claude-sonnet-4-5-20250929", "Sonnet 4.5"], ["claude-opus-4-20250514", "Opus 4"], ["claude-3-5-haiku-20241022", "Haiku 3.5"], ["claude-3-7-sonnet-latest", "Sonnet 3.7"],
    ["gpt-5.1-codex-max", "GPT-5.1 Codex Max"], ["gpt-6", "GPT-6"], ["model-x", "model-x"], ["opus", "opus"], ["claude-", "claude-"], ["a-provider/claude-opus-5-6", "a-provider/claude-opus-5-6"], [null, null], ["", ""],
  ]) assert.equal(modelName(id), name);
});
test("an agent T3 Code gave no kind to has a name in the language of the page", () => {
  const named = (id, kind) => localAgent({ id, kind, name: "from the server", model: null, step: "" }).name;
  for (const kind of ["", "_", "_corner_desk", "Agent", "agent_corner_desk"]) assert.equal(named("t3-a", kind), "Agent", kind); // t("agent"), here in English
  for (const kind of ["codex", "agents_corner_desk", "agentic"]) assert.equal(named("t3-a", kind), "from the server", kind);
  assert.equal(named("agent-builder", "agent"), "from the server", "a key keeps its name");
});
