// What of T3 Code stays off the board, as the person chooses it on the page.
import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { launch } from "./browser.mjs";
import { board } from "./board.mjs";
import { approve, fakeT3, thread } from "./fake-t3.mjs";

let browser;
before(async () => { browser = await launch(); });
after(() => browser.close());

const settled = { settled: true, settledAt: new Date().toISOString() };
const titles = (p) => p.run(() => [...document.querySelectorAll(".card h3")].map((x) => x.textContent).sort());
const open = async (p) => { await p.click("#t3-open"); await p.until("the rule", () => document.querySelector("#field-leave")?.disabled === false); };
const rule = async (b) => { const { titles, onlyLive } = (await b.ask("GET", "/api/t3/projects")).leaveOut; return { titles, onlyLive }; };

test("chosen before connecting, it holds from the first reading, and a change holds without another connection", async (t) => {
  const t3 = await fakeT3([thread("a", "Prune the roses", "running"), thread("b", "[Privé] Fold the leaflet", "running"), thread("c", "Mow the lawn", "completed", settled), thread("d", "Sweep the yard", "completed"), thread("e", "Oil the hinges", "running", { projectId: "p2" })]);
  const b = await board({ demo: false, t3: t3.origin }), p = await browser.page();
  t.after(async () => { await p.close(); await b.close(); await t3.close(); });
  await p.go(b.url);
  await open(p);
  assert.equal(await p.run(() => document.getElementById("leave-now").hidden), true);
  await p.type("#field-leave", "[prive]\n\n  mow   the\n");
  await p.click("#t3-leave .check input");
  await p.click("#t3-leave .button", "Save");
  await p.has(".toast", "Saved.");
  assert.deepEqual(await rule(b), { titles: ["[prive]", "mow the"], onlyLive: true });
  await approve(b);
  await p.has("#t3-now", "Showing 2 conversations.");
  await p.has("#leave-now", "3 conversations are left out now.");
  assert.deepEqual(await titles(p), ["Oil the hinges", "Prune the roses"]);
  assert.equal(await p.run(() => document.querySelector("#resting .count")?.textContent || "0"), "0");

  // A project, with only one space.
  await p.until("the projects", () => document.querySelectorAll("#t3-places .place").length === 2);
  assert.deepEqual(await p.run(() => [...document.querySelectorAll("#place-1 option")].map((o) => o.textContent)), ["On the board", "Left out"]);
  await p.choose("#place-1", "-");
  await p.has("#t3-now", "Showing 1 conversation.");
  await p.has("#leave-now", "4 conversations are left out now.");
  assert.equal(await p.run(() => document.activeElement.id), "place-1", "the keyboard stays");
  await p.choose("#place-1", "main");
  await p.has("#t3-now", "Showing 2 conversations.");

  // Changing one part leaves the other alone, also when the terminal changed it meanwhile.
  await p.type("#field-leave", "");
  await p.click("#t3-leave .button", "Save");
  await p.has("#t3-now", "Showing 3 conversations.");
  assert.deepEqual(await rule(b), { titles: [], onlyLive: true });
  b.command(["t3", "leave-out", "--title", "Prune"]);
  await p.has("#t3-now", "Showing 2 conversations.");
  await p.click("#t3-leave .check input");
  await p.click("#t3-leave .button", "Save");
  await p.has("#t3-now", "Showing 4 conversations.");
  assert.deepEqual(await rule(b), { titles: ["Prune"], onlyLive: false });
  await p.until("what the terminal wrote", () => document.getElementById("field-leave").value === "Prune");
  await p.key("Escape");
  await p.until("closed", () => !document.getElementById("drawer").open);
  assert.deepEqual(p.problems, []);
});

test("what was typed is not lost, a mistake is said, and it fits on a phone", async (t) => {
  const b = await board({ demo: false }), p = await browser.page({ width: 390, height: 844, touch: true, dark: true, language: "pt-BR" });
  t.after(async () => { await p.close(); await b.close(); });
  await p.go(b.url);
  await open(p);
  await p.type("#field-leave", "x".repeat(101));
  await p.click("#t3-leave .button", "Salvar");
  await p.has("#t3-leave .problem", "até 100 letras");
  assert.equal(await p.run(() => document.activeElement.id), "field-leave");
  await p.key("Escape");
  await p.has("#t3-leave .question", "Fechar sem salvar?");
  assert.equal(await p.run(() => document.getElementById("drawer").open), true);
  await p.key("Enter"); // the safe answer has the keyboard
  await p.until("back in the text", () => document.activeElement.id === "field-leave" && document.activeElement.value.length === 101);
  assert.ok(await p.run(() => { const d = document.getElementById("drawer"); return d.scrollWidth <= d.clientWidth; }), "spills sideways");
  await p.key("Escape");
  await p.click("#t3-leave .danger");
  await p.until("closed", () => !document.getElementById("drawer").open);
  assert.deepEqual(await rule(b), { titles: [], onlyLive: false });
  assert.deepEqual(p.problems, []);
});
