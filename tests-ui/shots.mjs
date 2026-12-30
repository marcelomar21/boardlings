// Pictures of the page in its main situations, with made-up data: node tests-ui/shots.mjs <folder> [part of a name]
import { mkdirSync } from "node:fs";
import { join } from "node:path";
import { launch, sleep } from "./browser.mjs";
import { board } from "./board.mjs";
import { fakeT3, thread } from "./fake-t3.mjs";

const out = process.argv[2], only = process.argv[3] || "";
if (!out) throw new Error("Give the folder for the pictures.");
mkdirSync(out, { recursive: true });
const sizes = { computer: { width: 1440, height: 900, scale: 2 }, "390": { width: 390, height: 844, scale: 2, touch: true } };
const threads = [
  thread("t-1", "Make the importer resume after a crash", "running", { pullRequests: [{ url: "https://example.com/corner-shop/pull/41", state: "open" }] }),
  thread("t-2", "Rename the settings page?", "running", { waitingForInput: true, providerInstanceId: "atelier", model: "model-y" }),
  thread("t-3", "Speed up the product list", "running", { providerInstanceId: "atelier", model: "model-y" }),
  thread("t-4", "Nightly backup check", "failed"),
  thread("t-5", "Tidy the test folder", "completed", { pullRequests: [{ url: "https://example.com/corner-shop/pull/39", state: "merged" }] }),
];
const browser = await launch(), t3 = await fakeT3(threads);
const several = await fakeT3([threads[0], threads[2], threads[4]]);
several.machines = [
  { id: "made-up-attic", label: "Attic workstation", projects: { p1: "garden-planner", p2: "seed-catalog" }, threads: [thread("t-1", "Draw the beds by season", "running"), thread("t-2", "Which units for the spacing?", "running", { waitingForInput: true, providerInstanceId: "atelier", model: "model-y" }), thread("t-3", "Import the seed list", "completed", { projectId: "p2" })] },
  { id: "made-up-barn", label: "Barn", projects: { p1: "print-queue" }, threads: [thread("t-1", "Retry the jobs that jam", "running", { providerInstanceId: "atelier", model: "model-y" }), thread("t-2", "Pick the paper size", "running", { waitingForInput: true })] },
];
const demo = await board(), empty = await board({ demo: false }), linked = await board({ t3: t3.origin, demo: false }), found = await board({ t3: t3.origin }), locked = await board({ host: "0.0.0.0" }), group = await board({ t3: several.origin, demo: false });
const connect = async (b) => {
  let url;
  for (let i = 0; i < 100 && !url; i++) url = await b.ask("POST", "/api/t3/connect").then((r) => r.url, () => sleep(100));
  await fetch(/href="([^"]+)"/.exec(await fetch(url).then((r) => r.text()))[1].replace(/&amp;/g, "&"));
};
await connect(linked);
await linked.ask("POST", "/api/cards", { title: "Call the printer shop", note: "Ask about the matte paper.", project: "home", column: "next" });
const shared = await board({ demo: false });
shared.command(["space", "rename", "main", "Home"]);
shared.command(["space", "new", "Studio"]);
for (const [space, title, column] of [["main", "Pick a color for the hallway", "you"], ["main", "Buy soil for the balcony", "next"], ["studio", "Approve the autumn poster", "you"], ["studio", "Choose the paper", "you"], ["studio", "Write the release notes", "next"]]) await shared.ask("POST", "/api/cards?space=" + space, { title, column });
const work = await board({ demo: false });
await work.ask("PATCH", "/api/rules", { owner: "Ana", personTag: "needs-ana", asks: ["context", "deliver", { name: "Budget", example: "Up to 200, with the delivery." }] });
const brief = { context: "The door has no sign, and people ask next door.", deliver: "A sign with the name and the hours.", budget: "Up to 200." };
for (const c of [
  { title: "Sign the lease of the workshop", for: "agent", brief, tags: ["needs-ana", "paper"], assignee: "Ana", due: "2026-02-03", nextStep: "Read the second page again", note: "The owner of the building wants it back this week." },
  { title: "Make a sign for the door", for: "agent", brief: { context: brief.context } },
  { title: "Compare three printers", for: "agent", brief, due: "2099-04-12", assignee: "Rui", tags: ["paper"] },
  { title: "Water the ferns" },
  { title: "Pick the paper", waitingFor: "Rui", nextStep: "Ask for a sample" },
  { title: "Call the electrician", column: "waiting" },
]) await work.ask("POST", "/api/cards", c);
// The same board, later: things were said, one card needs proof and some are put away.
const later = await board({ demo: false });
await later.ask("PATCH", "/api/rules", { proof: true });
const builder = later.agent("Juniper"), made = [];
for (const c of [
  { title: "Make a sign for the door", for: "agent", brief: { deliver: "A sign with the name and the hours." }, tags: ["paper"] },
  { title: "Compare three printers", column: "done", proof: "https://example.com/printers" }, { title: "Pick the paper", column: "done", proof: "The sample is on the table, matte, 200 g." },
  { title: "Paint the back wall", column: "done", proof: "Seen from the street.", project: "workshop" }, { title: "Order the ink", column: "done", proof: "It arrived on Monday." },
]) made.push((await later.ask("POST", "/api/cards", c)).id);
await builder("POST", `/api/cards/${made[0]}/comments`, { text: "Should the hours of the holidays be on it?" });
await later.ask("POST", `/api/cards/${made[0]}/comments`, { text: "No. Only the seven days of a normal week." });
await builder("PATCH", "/api/cards/" + made[0], { nextStep: "Print a draft", due: "2099-04-12" });
await builder("POST", `/api/cards/${made[0]}/work`, { step: "Drawing the letters" });
await later.ask("POST", `/api/cards/${made[3]}/comments`, { text: "It took two coats." });
for (const id of made.slice(3)) await later.ask("POST", `/api/cards/${id}/archive`);
// Areas, and agents with a name.
const parts = await board({ demo: false });
for (const [name, color, state] of [["Shop window", "teal", "The first coat is dry, the second goes on tomorrow"], ["Menu", "amber", "Two soups to go"], ["Workshop", "purple", "Waiting for the key"], ["Garden", "green", ""], ["Old website", "slate", ""]]) await parts.ask("POST", "/api/areas", { name, color, state });
const [painter, writer] = [parts.agent("painter"), parts.agent("writer")];
for (const x of [{ name: "Bia", role: "Signs and paint", figure: "bell", key: "painter" }, { name: "Rui", role: "Words and prices", figure: "goblet", key: "writer" }, { name: "Nina", role: "Plants", figure: "spool", conversation: "Water the ferns" }]) await parts.ask("POST", "/api/agents", x);
const placed = [];
for (const c of [
  { title: "Paint the frame", area: "shop-window", column: "next" }, { title: "List the soups", area: "menu", column: "next" }, { title: "Pick a color for the door", area: "shop-window", column: "you" }, { title: "Approve the prices", area: "menu", column: "you" },
  { title: "Call the bank", column: "you" }, { title: "Sharpen the saws", area: "workshop", column: "next" }, { title: "Move the domain", area: "old-website", column: "you" },
]) placed.push((await parts.ask("POST", "/api/cards", c)).id);
await parts.ask("PATCH", "/api/areas/old-website", { archived: true });
await painter("POST", `/api/cards/${placed[0]}/work`, { step: "First coat" });
await writer("POST", `/api/cards/${placed[1]}/work`, { step: "Asking the kitchen" });
const list = (name) => [(p) => p.click("#settings"), (p) => p.click(".drawer .actions .button", name)];
const pick = (name) => async (p) => { await p.click(".space-pick", name); await cards(p); };
const wrong = [];
async function shoot(name, b, how, steps = []) {
  if (!name.includes(only)) return;
  const p = await browser.page(how);
  await p.go(b.url);
  await p.until("content", () => document.querySelector(".column, #form"));
  for (const step of steps) await step(p);
  await sleep(700);
  // A picture of a panel without the panel is worse than none.
  const panelOpen = await p.run(() => !!document.getElementById("drawer")?.open);
  if (panelOpen !== /panel|address|not-found|expired|-card-|portuguese|settings/.test(name)) throw new Error(`${name}: the panel is ${panelOpen ? "open" : "closed"}`);
  await p.shot(join(out, name + ".png"));
  wrong.push(...p.problems.map((x) => name + ": " + x));
  await p.close();
}
async function rest() {
  const p = await browser.page({ ...sizes.computer, scale: 1 });
  await p.go(demo.url);
  await p.within(60, "a card on its way", () => document.querySelector(".card[data-bl-held]"));
  await sleep(450);
  await p.shot(join(out, "moving-computer-light.png"));
  await p.close();
  t3.tokens.clear();
  await linked.ask("GET", "/api/board");
  await sleep(4000);
  for (const [size, how] of Object.entries(sizes)) await shoot(`t3-expired-${size}-light`, linked, how, [panel]);
}
const tab = (view) => (p) => p.run((v) => document.querySelector(`.tab[data-view="${v}"]`).click(), view), panel = (p) => p.click("#t3-open"), cards = (p) => p.until("cards", () => document.querySelector(".card"));
// One machine stops answering. Two silences in a row take it out of the count.
group.command(["space", "new", "Studio"]);
await connect(group);
const until = async (what) => { for (let i = 0; !(await group.ask("GET", "/api/board?space=all")).cards.some(what); i++) { if (i > 600) throw new Error("The machines are not ready."); await sleep(200); } };
await until((c) => c.title === "Pick the paper size" && c.project);
several.machines[1].up = false;
await until((c) => c.lostSince);
const move = async (p) => { await p.run(() => { document.querySelector(".elsewhere").open = true; }); await p.type("#t3-origin", "https://t3.example.com/mcp"); await p.click(".look button"); };
try {
  await Promise.all(Object.entries(sizes).flatMap(([size, how]) => [false, true].map(async (dark) => {
    const look = `${size}-${dark ? "dark" : "light"}`, page = { ...how, dark };
    await shoot(`board-${look}`, demo, page, [cards, tab("working")]);
    await shoot(`t3-panel-${look}`, found, page, [panel]);
    await shoot(`t3-connected-${look}`, linked, page, [cards, tab("you")]);
    await shoot(`t3-connected-panel-${look}`, linked, page, [panel]);
    await shoot(`spaces-everything-${look}`, shared, page, [cards]);
    await shoot(`work-board-${look}`, work, page, [cards, tab("you")]);
    await shoot(`work-open-card-${look}`, work, page, [cards, tab("next"), (p) => p.click(".card-open", "Compare three")]);
    await shoot(`work-only-you-card-${look}`, work, page, [cards, tab("you"), (p) => p.click(".card-open", "Sign the lease")]);
    await shoot(`work-draft-card-${look}`, work, page, [cards, tab("you"), (p) => p.click(".card-open", "Make a sign")]);
    await shoot(`work-missing-card-${look}`, work, page, [(p) => p.click("#new"), (p) => p.click(".choice", "For an agent"), (p) => p.type("#field-title", "Paint the back wall"), (p) => p.type("#field-ask-context", "The paint is peeling next to the window.")]);
    await shoot(`work-settings-${look}`, work, page, [cards, (p) => p.click("#settings")]);
    await shoot(`work-portuguese-card-${look}`, work, { ...page, language: "pt-BR" }, [(p) => p.click("#new"), (p) => p.click(".choice", "Para um agente"), (p) => p.type("#field-title", "Pintar a parede dos fundos")]);
    await shoot(`later-comments-card-${look}`, later, page, [cards, tab("working"), (p) => p.click(".card-open", "Make a sign"), (p) => p.click(".jump"), (p) => p.click(".fold > summary", "History"), (p) => p.run(() => document.querySelector(".talk").scrollIntoView())]);
    await shoot(`later-finish-card-${look}`, later, page, [cards, tab("working"), (p) => p.click(".stamp")]);
    await shoot(`later-done-${look}`, later, page, [cards, tab("done")]);
    await shoot(`later-archive-panel-${look}`, later, page, [cards, tab("done"), (p) => p.click(".stored-open"), (p) => p.click(".stored summary", "Paint the back wall")]);
    await shoot(`areas-board-${look}`, parts, page, [cards, tab("you")]);
    await shoot(`areas-working-${look}`, parts, page, [cards, tab("working")]);
    await shoot(`areas-chosen-${look}`, parts, page, [cards, tab("you"), (p) => p.click(".area-pick", "Shop window")]);
    await shoot(`areas-panel-${look}`, parts, page, [cards, ...list("Areas"), (p) => p.click(".stored summary", "Shop window")]);
    await shoot(`areas-open-card-${look}`, parts, page, [cards, tab("you"), (p) => p.click(".card-open", "Pick a color"), (p) => p.click(".extra > summary")]);
    await shoot(`agents-panel-${look}`, parts, page, [cards, ...list("Agents with a name"), (p) => p.click(".stored summary", "Bia")]);
    await shoot(`areas-portuguese-panel-${look}`, parts, { ...page, language: "pt-BR" }, [cards, ...list("Frentes"), (p) => p.click(".fold > summary", "Nova frente")]);
    await shoot(`machines-you-${look}`, group, page, [cards, tab("you")]);
    await shoot(`machines-panel-${look}`, group, page, [panel, (p) => p.until("the machines", () => document.querySelector(".machine-group .place")), (p) => p.run(() => document.getElementById("t3-places").scrollIntoView())]);
    if (dark) return;
    await shoot(`machines-working-${look}`, group, page, [cards, tab("working")]);
    await shoot(`machines-card-${look}`, group, page, [(p) => p.click(".card-open", "Which units")]);
    await shoot(`machines-lost-card-${look}`, group, { ...page, language: "pt-BR" }, [(p) => p.click(".card-open", "Pick the paper")]);
    await shoot(`machines-address-${look}`, group, page, [panel, move]);
    await shoot(`machines-not-found-pt-${look}`, demo, { ...page, language: "pt-BR" }, [panel]);
    await shoot(`machines-portuguese-panel-${look}`, group, { ...page, language: "pt-BR" }, [panel, (p) => p.until("the machines", () => document.querySelector(".machine-group .place")), (p) => p.run(() => document.getElementById("t3-places").scrollIntoView())]);
    await shoot(`t3-not-found-${look}`, demo, page, [panel]);
    await shoot(`empty-${look}`, empty, page);
    await shoot(`new-card-${look}`, empty, page, [(p) => p.click("#new")]);
    await shoot(`mirror-card-${look}`, linked, page, [(p) => p.click(".card-open", "Rename")]);
    await shoot(`own-card-${look}`, linked, page, [cards, tab("next"), (p) => p.click(".card-open", "Call the printer")]);
    await shoot(`spaces-studio-${look}`, shared, page, [pick("Studio")]);
    await shoot(`spaces-new-card-${look}`, shared, page, [(p) => p.click("#new")]);
    await shoot(`enter-${look}`, locked, page);
    await shoot(`portuguese-${look}`, linked, { ...page, language: "pt-BR" }, [cards, panel]);
  })));
  await shoot("small-window-1024", demo, { width: 1024, height: 768, scale: 2 }, [cards]);
  if (!only) await rest();
} finally {
  await browser.close();
  await Promise.all([demo, empty, linked, found, locked, shared, work, later, group, parts].map((b) => b.close()));
  await Promise.all([t3.close(), several.close()]);
}
console.log(wrong.length ? wrong.join("\n") : "The console was clean in every picture.");
process.exit(wrong.length ? 1 : 0);
