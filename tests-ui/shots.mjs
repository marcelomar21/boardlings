// Pictures of the page in its main situations, with made-up data: node tests-ui/shots.mjs <folder>
import { mkdirSync } from "node:fs";
import { join } from "node:path";
import { launch, sleep } from "./browser.mjs";
import { board } from "./board.mjs";
import { fakeT3, thread } from "./fake-t3.mjs";

const out = process.argv[2];
if (!out) throw new Error("Give the folder for the pictures.");
mkdirSync(out, { recursive: true });
const sizes = { computer: { width: 1440, height: 900, scale: 2 }, "390": { width: 390, height: 844, scale: 2, touch: true } };
const threads = [
  thread("t-1", "Make the importer resume after a crash", "running", { pullRequests: [{ url: "https://example.com/corner-shop/pull/41", state: "open" }] }),
  thread("t-2", "Rename the settings page?", "running", { waitingForInput: true, providerInstanceId: "atelier", model: "model-y" }),
  thread("t-3", "Speed up the product list", "running", { providerInstanceId: "atelier", model: "model-y" }),
  thread("t-4", "Nightly backup check", "failed"),
  thread("t-5", "Tidy the test folder", "completed", { settled: true, settledAt: new Date().toISOString(), pullRequests: [{ url: "https://example.com/corner-shop/pull/39", state: "merged" }] }),
  thread("t-6", "Compare two ways to cache the product list", "completed"),
];
const browser = await launch(), t3 = await fakeT3(threads);
const demo = await board(), empty = await board({ demo: false }), linked = await board({ t3: t3.origin, demo: false }), found = await board({ t3: t3.origin }), locked = await board({ host: "0.0.0.0" });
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
const pick = (name) => async (p) => { await p.click(".space-pick", name); await cards(p); };
const wrong = [];
async function shoot(name, b, how, steps = []) {
  const p = await browser.page(how);
  await p.go(b.url);
  await p.until("content", () => document.querySelector(".column, #form"));
  for (const step of steps) await step(p);
  await sleep(700);
  // A picture of a panel without the panel is worse than none.
  const panelOpen = await p.run(() => !!document.getElementById("drawer")?.open);
  if (panelOpen !== /panel|not-found|expired|-card-|portuguese|resting/.test(name)) throw new Error(`${name}: the panel is ${panelOpen ? "open" : "closed"}`);
  await p.shot(join(out, name + ".png"));
  wrong.push(...p.problems.map((x) => name + ": " + x));
  await p.close();
}
const tab = (view) => (p) => p.run((v) => document.querySelector(`.tab[data-view="${v}"]`).click(), view), panel = (p) => p.click("#t3-open"), cards = (p) => p.until("cards", () => document.querySelector(".card"));
try {
  await Promise.all(Object.entries(sizes).flatMap(([size, how]) => [false, true].map(async (dark) => {
    const look = `${size}-${dark ? "dark" : "light"}`, page = { ...how, dark };
    await shoot(`board-${look}`, demo, page, [cards, tab("working")]);
    await shoot(`t3-panel-${look}`, found, page, [panel]);
    await shoot(`t3-connected-${look}`, linked, page, [cards, tab("you")]);
    await shoot(`t3-connected-panel-${look}`, linked, page, [panel]);
    await shoot(`resting-${look}`, linked, page, [cards, (p) => p.click("#resting"), (p) => p.click(".stored summary")]);
    await shoot(`spaces-everything-${look}`, shared, page, [cards]);
    if (dark) return;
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
} finally {
  await browser.close();
  await Promise.all([demo, empty, linked, found, locked, shared].map((b) => b.close()));
  await t3.close();
}
console.log(wrong.length ? wrong.join("\n") : "The console was clean in every picture.");
process.exit(wrong.length ? 1 : 0);
