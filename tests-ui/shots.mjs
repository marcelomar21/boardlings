// Pictures of the page in its main situations, with made-up data: node tests-ui/shots.mjs <folder> [part of a name]
import { mkdirSync } from "node:fs";
import { join } from "node:path";
import { launch, sleep } from "./browser.mjs";
import { board } from "./board.mjs";
import { fakeT3, thread } from "./fake-t3.mjs";
import { enterAs, fakeProvider, signedBoard } from "./signin.mjs";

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
const accounts = await fakeProvider(["ana@example.com", "bo@example.com", "dee@example.com", "eve@example.com"]);
const fill = async (b) => {
  b.command(["space", "rename", "main", "Home"]);
  b.command(["space", "new", "Studio"]);
  b.command(["space", "new", "Garden"]);
  b.command(["people", "owner", "ana@example.com"]);
  b.command(["people", "add", "bo@example.com", "--space", "studio"]);
  b.command(["people", "add", "cy@example.com", "--space", "studio,garden", "--with-t3"]);
  b.command(["people", "add", "eve@example.com", "--space", "garden"]);
  for (const [space, title, column] of [["main", "Pick a color for the hallway", "you"], ["main", "Buy soil for the balcony", "next"], ["studio", "Approve the autumn poster", "you"], ["studio", "Choose the paper", "you"], ["studio", "Write the release notes", "next"], ["garden", "Draw the beds by season", "you"]]) await b.ask("POST", "/api/cards?space=" + space, { title, column });
};
const [signed, spare] = await Promise.all([signedBoard(accounts, { fill }), signedBoard(accounts, { spareKey: true })]);
const as = (email) => (p) => enterAs(p, email), bottom = (p) => p.run(() => scrollTo(0, document.body.scrollHeight)), people = async (p) => { await p.click("#people"); await p.until("the list", () => document.querySelector(".person")); };
const pick = (name) => async (p) => { await p.click(".space-pick", name); await cards(p); };
// She came in once, and has another account with the same address now.
if ("signin-unlink-panel signin-other-account signin-people-panel".includes(only)) {
  const p = await browser.page({ anyCertificate: true });
  await p.go(signed.url);
  await enterAs(p, "eve@example.com");
  await p.close();
  accounts.renewed.add("eve@example.com");
}
// A card of hers, which he changed.
const BY = "Order the frames";
if ("signin-by-panel".includes(only)) {
  accounts.names["ana@example.com"] = "Ana Souza";
  accounts.names["bo@example.com"] = "Bo Lima";
  const write = (method, path, body) => fetch(path, { method, headers: { "X-Boardlings": "1", "Content-Type": "application/json" }, body: JSON.stringify(body) }).then((r) => r.json());
  let id;
  for (const [email, ask] of [["ana@example.com", () => ["POST", "/api/cards?space=studio", { title: BY, note: "Three of 30 by 40.", column: "you" }]], ["bo@example.com", () => ["PATCH", `/api/cards/${id}?space=studio`, { note: "Three of 30 by 40, in oak." }]], ["ana@example.com", null]]) {
    const p = await browser.page({ anyCertificate: true });
    await p.go(signed.url);
    await enterAs(p, email);
    if (ask) id = (await p.run(write, ...ask())).id;
    await p.close();
  }
}
const wrong = [];
async function shoot(name, b, how, steps = []) {
  if (!name.includes(only)) return;
  const p = await browser.page(how);
  await p.go(b.url);
  await p.until("content", () => document.querySelector(".column, #form, #account"));
  for (const step of steps) await step(p);
  await sleep(700);
  // A picture of a panel without the panel is worse than none.
  const panelOpen = await p.run(() => !!document.getElementById("drawer")?.open);
  if (panelOpen !== /panel|address|not-found|expired|-card-|portuguese/.test(name)) throw new Error(`${name}: the panel is ${panelOpen ? "open" : "closed"}`);
  await p.shot(join(out, name + ".png"));
  // The refusal of an account comes with a 403, and the console says so.
  wrong.push(...p.problems.filter((x) => !(/not-listed|other-account/.test(name) && x.includes("status of 403"))).map((x) => name + ": " + x));
  await p.close();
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
    await shoot(`machines-you-${look}`, group, page, [cards, tab("you")]);
    await shoot(`machines-panel-${look}`, group, page, [panel, (p) => p.until("the machines", () => document.querySelector(".machine-group .place")), (p) => p.run(() => document.getElementById("t3-places").scrollIntoView())]);
    const door = { ...page, anyCertificate: true, language: "pt-BR" };
    await shoot(`signin-enter-${look}`, signed, door);
    await shoot(`signin-people-panel-${look}`, signed, door, [as("ana@example.com"), people]);
    await shoot(`signin-guest-${look}`, signed, door, [as("bo@example.com"), cards]);
    if (dark) return;
    await shoot(`signin-enter-english-${look}`, signed, { ...door, language: "en-US" });
    await shoot(`signin-enter-spare-${look}`, spare, door);
    await shoot(`signin-owner-${look}`, signed, door, [as("ana@example.com"), cards, bottom]);
    await shoot(`signin-not-listed-${look}`, signed, door, [(p) => p.click("#account-go"), (p) => p.click("a", "dee@"), (p) => p.until("the refusal", () => document.querySelector(".after"))]);
    await shoot(`signin-change-panel-${look}`, signed, door, [as("ana@example.com"), people, (p) => p.click(".person:nth-child(3) .button"), (p) => p.run(() => document.querySelector("#person-email").closest("form").scrollIntoView())]);
    await shoot(`signin-remove-panel-${look}`, signed, door, [as("ana@example.com"), people, (p) => p.click(".person:nth-child(2) .button.danger", "Tirar")]);
    await shoot(`signin-unlink-panel-${look}`, signed, door, [as("ana@example.com"), people, (p) => p.click(".person:nth-child(4) .button.danger", "Desvincular")]);
    await shoot(`signin-by-panel-${look}`, signed, door, [as("bo@example.com"), (p) => p.click(".card-open", BY)]);
    await shoot(`signin-other-account-${look}`, signed, door, [(p) => p.click("#account-go"), (p) => p.click("a", "eve@"), (p) => p.until("the refusal", () => document.querySelector(".after"))]);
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
  if (!only) {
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
} finally {
  await browser.close();
  await Promise.all([demo, empty, linked, found, locked, shared, group, signed, spare].map((b) => b.close()));
  await Promise.all([t3.close(), several.close(), accounts.close()]);
}
console.log(wrong.length ? wrong.join("\n") : "The console was clean in every picture.");
process.exit(wrong.length ? 1 : 0);
