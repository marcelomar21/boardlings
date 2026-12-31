// More than one machine behind the made-up T3 Code. Their ids repeat, and one of them stops answering.
import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { networkInterfaces } from "node:os";
import { launch, sleep } from "./browser.mjs";
import { board } from "./board.mjs";
import { fakeT3, thread } from "./fake-t3.mjs";
import { languages } from "../web/strings.js";

let browser;
before(async () => { browser = await launch(); });
after(() => browser.close());

const ATTIC = "Attic <b>one</b>", BARN = "Barn, the one at the end of the long road behind the mill";
const fake = async () => {
  const t3 = await fakeT3([thread("a", "Prune the roses", "running"), thread("b", "Fold the leaflet", "completed", { projectId: "p2", settled: true, settledAt: new Date().toISOString() })]);
  t3.machines = [
    { id: "made-up-attic", label: ATTIC, projects: { p1: "attic-lamp", p2: "attic-roof" }, threads: [thread("a", "Which bulb fits?", "running", { waitingForInput: true }), thread("b", "Rewire the lamp", "running", { projectId: "p2" })] },
    { id: "made-up-barn", label: BARN, projects: { p1: "barn-door" }, threads: [thread("a", "Oil the hinges", "running")] },
  ];
  return t3;
};
async function connect(b) {
  let url;
  for (let i = 0; i < 100 && !url; i++) url = await b.ask("POST", "/api/t3/connect").then((r) => r.url, () => sleep(50));
  await fetch(/href="([^"]+)"/.exec(await fetch(url).then((r) => r.text()))[1].replace(/&amp;/g, "&"));
}
const shown = (p, selector) => p.run((s) => [...document.querySelectorAll(s)].filter((e) => e.getClientRects().length).map((e) => e.innerText.replace(/\s+/g, " ").trim()), selector);

test("a machine is named only when there is another one", async (t) => {
  const t3 = await fakeT3([thread("a", "Prune the roses", "running")]), b = await board({ demo: false, t3: t3.origin }), p = await browser.page();
  t.after(async () => { await p.close(); await b.close(); await t3.close(); });
  await connect(b);
  await p.go(b.url);
  await p.has(".card", "Prune the roses");
  await p.click("#t3-open");
  await p.has("#t3-now", "Connected");
  await p.until("its projects", () => document.querySelectorAll("#t3-places .place").length === 2);
  assert.deepEqual(await shown(p, "#t3-places h3, #t3-places h4"), ["Projects"]);
  assert.equal(await p.run(() => document.querySelectorAll(".machine, .machine-group, .machine-state").length), 0);
  // In the crew, the machine of an agent is in its tip and in what a screen reader hears. Neither names one here.
  assert.deepEqual(await p.run(() => [...document.querySelectorAll(".agent")].map((a) => [a.title, a.getAttribute("aria-label")].join(" | ")).filter((x) => x.includes("This computer"))), []);
  await p.key("Escape");
  await p.type("#search", "this computer");
  await p.has(".column .quiet", "No match here.");
  assert.deepEqual(p.problems, []);
});

test("a conversation has nothing to write in, from whichever machine, also with the rules of the space on", async (t) => {
  const t3 = await fake(), b = await board({ demo: false, t3: t3.origin }), p = await browser.page();
  t3.machines[0].threads.push(thread("c", "Sweep the attic", "completed"));
  t.after(async () => { await p.close(); await b.close(); await t3.close(); });
  await b.ask("PATCH", "/api/rules", { owner: "Ana", personTag: "needs-ana", proof: true });
  await connect(b);
  await p.go(b.url);
  await p.until("all the cards", () => document.querySelectorAll(".card").length === 5 && document.querySelector("#resting .count")?.textContent === "1");
  assert.deepEqual(await p.run(() => [document.querySelectorAll(".card .machine").length, document.querySelectorAll('.card.movable:not([data-column="ready"]), .card .stamp, .card .act, .card .due, .card-more').length]), [5, 0]); // out of Ready a conversation goes like any card: that is the approval
  for (const [title, machine] of [["Prune the roses", "This computer"], ["Oil the hinges", BARN], ["Fold the leaflet", "This computer"], ["Sweep the attic", ATTIC]]) {
    const rests = title === "Sweep the attic"; // it stopped, and that is not done
    if (rests) await p.click("#resting");
    await p.click(rests ? ".stored summary" : ".card-open", title);
    await p.has("#drawer .facts", machine);
    assert.equal(await p.run(() => document.querySelectorAll("#drawer form, #drawer .talk, #drawer .why, #drawer textarea, #drawer .danger").length), 0, title);
    await p.key("Escape");
    await p.until("closed", () => !document.getElementById("drawer").open);
  }
  // What is done over there is not for this archive.
  await p.click("#column-done .stored-open");
  await p.has("#drawer", "The archive is empty.");
  assert.equal(await p.run(() => document.querySelectorAll("#drawer .actions .button").length), 0);
  assert.deepEqual(p.problems, []);
});

test("several machines: names, search, projects by machine, and one that stops answering", async (t) => {
  const t3 = await fake(), b = await board({ demo: false, t3: t3.origin }), p = await browser.page();
  const small = await browser.page({ width: 390, height: 844, touch: true, dark: true, language: "pt-BR" });
  t.after(async () => { await p.close(); await small.close(); await b.close(); await t3.close(); });
  b.command(["space", "new", "Studio"]);
  await connect(b);
  await Promise.all([p, small].map(async (x) => { await x.go(b.url); await x.until("all the cards", () => document.querySelectorAll(".card").length === 5); }));
  // The names, as text, on the cards, in the list of agents and in the details.
  await p.has(".card .machine", "This computer");
  await p.has(".card .machine", ATTIC);
  await p.until("the machine, in the tip of its agent", (name) => [...document.querySelectorAll(".agent")].some((a) => a.title.split(" · ")[1] === name), BARN);
  assert.equal(await p.run(() => document.querySelectorAll(".machine b, .agent b").length), 0);
  assert.ok(await p.run((name) => [...document.querySelectorAll(".agent")].some((a) => a.getAttribute("aria-label").includes(name)), ATTIC));
  await small.has(".card .machine", ATTIC);
  await p.click(".card-open", "Oil the hinges");
  await p.has("#drawer .facts", BARN);
  await p.key("Escape");
  await p.type("#search", "attic one");
  await p.until("only those of the attic", () => [...document.querySelectorAll(".card h3")].map((x) => x.textContent).sort().join() === "Rewire the lamp,Which bulb fits?");
  await p.type("#search", "this computer");
  await p.until("only those of this computer", () => document.querySelectorAll(".card").length === 2);
  await p.type("#search", "");

  // Each project goes on its own, though the ids repeat.
  await p.click("#t3-open");
  await p.until("the machines", () => document.querySelectorAll(".machine-group .place").length === 5);
  assert.deepEqual(await shown(p, ".machine-group h4"), ["This computer", ATTIC, BARN]);
  assert.deepEqual(await p.run(() => [...document.querySelectorAll(".machine-group")].map((g) => [...g.querySelectorAll("label")].map((l) => l.textContent).join())), ["corner-shop,print-room", "attic-lamp,attic-roof", "barn-door"]);
  const at = await p.run(() => [...document.querySelectorAll(".place")].find((x) => x.textContent.includes("attic-lamp")).querySelector("select").id);
  await p.choose("#" + at, "studio");
  await p.has(".card .space", "Studio");
  assert.deepEqual((await b.ask("GET", "/api/board?space=studio")).cards.map((c) => c.title), ["Which bulb fits?"]);
  await p.until("the choice is done", (id) => document.activeElement.id === id && !document.activeElement.disabled, at);

  // It stops answering. Its cards stay, marked, and count for nobody. The keyboard stays where it was, though the list is drawn again.
  t3.machines[0].up = false;
  await p.within(60, "no contact", () => /No contact since/.test(document.querySelectorAll(".machine-state")[1]?.textContent));
  assert.equal(await p.run(() => document.activeElement.id), at);
  await p.key("Escape");
  await p.has('.card.lost .reason', "No contact since");
  const now = () => [...document.querySelectorAll(".column")].map((c) => [c.dataset.column, c.querySelector(".count").textContent, c.querySelectorAll(".card.lost").length].join(" "));
  // The one that asked is in Working too, and without contact it asks nobody: it counts in no number, and no flag is on it.
  assert.deepEqual(await p.run(now), ["next 0 0", "working 2 2", "ready 1 0", "done 0 0"]);
  assert.deepEqual(await p.run(() => [...document.querySelectorAll('.column[data-column="working"] .card')].map((c) => c.classList.contains("lost"))), [false, false, true, true], "at the end");
  assert.deepEqual(await p.run(() => [document.querySelectorAll(".card .flag").length, document.querySelector("#needs .stat-n").textContent, document.getElementById("crew-calls").hidden]), [0, "0", true]);
  assert.deepEqual(await p.run(() => [document.querySelectorAll(".space-needs, .agent.alert").length, [...document.querySelectorAll(".agent")].slice(-2).every((a) => /No contact/.test(a.textContent))]), [0, true]);
  await p.click(".card-open", "Which bulb fits?");
  await p.has("#drawer", "a machine that stopped answering");
  await p.key("Escape");
  // On a phone, in Portuguese.
  await small.click('.tab[data-view="working"]');
  await small.has(".card.lost .reason", "Sem contato desde");
  assert.deepEqual(await small.run(() => [document.querySelector('.tab[data-view="working"] .tab-count').textContent, document.querySelector('.tab[data-view="working"]').dataset.calls, document.querySelector("#needs .stat-n").textContent]), ["2", "false", "0"]);
  await small.click("#t3-open");
  await small.has(".machine-state", "Sem contato desde");
  await small.has(".machine-group h4", languages.pt.machineHere);
  assert.ok(await small.run(() => { const d = document.getElementById("drawer"); return d.scrollWidth <= d.clientWidth && document.documentElement.scrollWidth <= innerWidth; }), "spills sideways");

  t3.machines[0].up = true;
  t3.machines[1] = { id: "made-up-cellar", label: "Cellar", up: false };
  await p.within(60, "one back, one unlinked", () => !document.querySelector(".card.lost") && document.querySelectorAll(".card").length === 4 && !document.querySelector("#board").textContent.includes("Oil the hinges"));
  assert.deepEqual(await p.run(() => [document.querySelector("#needs .stat-n").textContent, document.querySelectorAll('.column[data-column="working"] .card .flag').length]), ["1", 1]);
  // One that never answered has no last time to show.
  await p.click("#t3-open");
  await p.within(60, "no contact, and no time", () => [...document.querySelectorAll(".machine-state")].some((x) => /No contact$/.test(x.textContent)));
  for (const x of [p, small]) assert.deepEqual(x.problems, []);
});

test("an agent of another machine: its conversation, readable names, its machine, and no nickname of an account", async (t) => {
  const t3 = await fake(), nickname = "corner_desk", b = await board({ demo: false, t3: t3.origin }), p = await browser.page();
  t.after(async () => { await p.close(); await b.close(); await t3.close(); });
  const as = (it, kind, model) => Object.assign(it, { providerInstanceId: `${kind}_${nickname}`, model });
  as(t3.threads[0], "codex", "gpt-5.1-codex"); as(t3.machines[0].threads[1], "claudeAgent", "claude-opus-5-6"); as(t3.machines[1].threads[0], "", "claude-opus-5-6");
  await connect(b);
  await p.go(b.url);
  await p.until("all the cards", () => document.querySelectorAll(".card").length === 5);
  const agent = (title) => p.run((title) => { const e = [...document.querySelectorAll(".agent")].find((a) => a.querySelector(".agent-name").textContent === title); return [e.querySelector(".agent-doing").textContent, e.title.split(" · ")[1], e.getAttribute("aria-label")]; }, title); // who is in it, its machine as the tip says it, and what is read aloud
  const [doing, machine, label] = await agent("Rewire the lamp"), start = `Rewire the lamp, ${ATTIC}, Working`, end = ". Show only this conversation. Claude · Opus 5.6";
  assert.deepEqual([doing, machine], ["Claude · Opus 5.6", ATTIC]);
  // Between the state and the rest, the label says for how long it has been at it, and nothing else.
  assert.ok(label.startsWith(start) && label.endsWith(end) && /^(, (Just started|Working for \d+ [a-z]+))?$/.test(label.slice(start.length, -end.length)), label);
  assert.deepEqual((await agent("Oil the hinges")).slice(0, 2), ["Agent · Opus 5.6", BARN]);
  assert.deepEqual((await agent("Prune the roses")).slice(0, 2), ["Codex · GPT-5.1 Codex", "This computer"]);
  await p.click(".card-open", "Rewire the lamp");
  await p.has("#drawer .facts", "Opus 5.6");
  await p.has("#drawer .facts", ATTIC);
  assert.ok(!(await p.run(() => document.documentElement.outerHTML)).includes(nickname));
  await p.key("Escape");
  await p.type("#search", "opus 5.6 attic");
  await p.until("by model and machine", () => [...document.querySelectorAll(".card h3")].map((x) => x.textContent).join() === "Rewire the lamp");
  // The list of agents is narrow, and the name of a machine may be long.
  const wide = () => [...document.querySelectorAll(".agent")].filter((a) => a.scrollWidth > a.clientWidth || [...a.querySelectorAll("*")].some((e) => e.getBoundingClientRect().right > a.getBoundingClientRect().right + 1)).map((a) => a.textContent);
  assert.deepEqual(await p.run(wide), []);
  await p.type("#search", "");
  // The ring is the sign of the state: it stays beside the name, or above it, and never over the words.
  assert.ok(await p.run(() => [...document.querySelectorAll(".agent")].every((a) => { const ring = a.querySelector(".ring").getBoundingClientRect(); return [".agent-name", ".agent-state"].every((part) => { const r = a.querySelector(part).getBoundingClientRect(); return r.width > 0 && (ring.right <= r.left + 1 || ring.bottom <= r.top + 1); }); })), "the sign stays next to its words");
  assert.deepEqual(p.problems, []);
});

test("another address: said first, and the old access given back before the new one begins", async (t) => {
  const old = await fakeT3([thread("a", "Prune the roses", "running")]), other = await fakeT3([thread("z", "Mow the lawn", "running")]);
  const b = await board({ demo: false, t3: old.origin }), p = await browser.page({ width: 390, height: 844, touch: true });
  t.after(async () => { await p.close(); await b.close(); await old.close(); await other.close(); });
  await connect(b);
  await p.go(b.url);
  await p.until("connected", () => document.getElementById("t3-open").dataset.state === "connected");
  await p.click("#t3-open");
  const ask = async (address) => { await p.run(() => { document.querySelector(".elsewhere").open = true; }); await p.type("#t3-origin", address); await p.click(".look button"); };
  await ask("http://t3.example.com");
  await p.has("#t3-problem", "http only works for a T3 Code on this computer");
  await ask(other.origin + "/mcp");
  await p.has(".look .question", `Change to ${other.origin}?`);
  await p.has(".look .question", `the access to ${old.origin}`);
  assert.equal(await p.run(() => document.activeElement.textContent), "Stay connected", "the safe answer has the keyboard");
  await p.key("Enter");
  await p.until("nothing changed", () => document.activeElement.tagName === "SUMMARY" && !document.querySelector(".look .question"));
  assert.equal(old.revoked, 0);
  // Nobody answers there: the connection there is stays.
  await ask("http://localhost:9");
  await p.click(".look .danger", "Change the address");
  await p.has("#t3-problem", "No T3 Code answered at this address.");
  assert.deepEqual([old.revoked, (await b.ask("GET", "/api/board")).t3.state], [0, "connected"]);
  await ask(other.origin);
  await p.click(".look .danger", "Change the address");
  await p.has("#t3-now", "T3 Code is running");
  await p.has("#t3-now", other.origin);
  assert.deepEqual([old.revoked, other.tokens.size], [1, 0]);
  await connect(b);
  await p.has("#t3-now", "Showing 1 conversation.");
  // Closed now, so its access cannot be given back.
  other.up = false;
  await ask(old.origin);
  await p.click(".look .danger", "Change the address");
  await p.has("#t3-problem", `could not give back the access to ${other.origin}`);
  assert.deepEqual(p.problems.filter((x) => !/503/.test(x)), []);
});

test("in a browser on another computer, it says where the approval has to be finished", async (t) => {
  const t3 = await fakeT3([thread("a", "Prune the roses", "running")]), b = await board({ demo: false, t3: t3.origin }), p = await browser.page();
  t.after(async () => { await p.close(); await b.close(); await t3.close(); });
  await p.go(b.url);
  await p.click("#t3-open");
  await p.click("#t3-now button", "Connect");
  await p.has("#t3-now", "Approve in T3 Code");
  await p.cdp("Page.bringToFront");
  assert.ok(!(await p.text("#t3-now")).includes(languages.en.t3ApproveThere), "not on this one");

  const outside = Object.values(networkInterfaces()).flat().find((x) => x.family === "IPv4" && !x.internal)?.address;
  if (!outside) return t.diagnostic("no network here, so nobody can come from outside");
  const open = await board({ t3: t3.origin, host: "0.0.0.0" }), q = await browser.page();
  t.after(async () => { await q.close(); await open.close(); });
  await q.go(`http://${outside}:${open.port}`);
  await q.type("#key", await open.key());
  await q.key("Enter");
  await q.until("the board", () => location.pathname === "/" && document.querySelector(".column"));
  await q.click("#t3-open");
  await q.click("#t3-now button", "Connect");
  await q.has("#t3-now", languages.en.t3ApproveThere);
});
