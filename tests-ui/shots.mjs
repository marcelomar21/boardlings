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
  thread("t-5", "Tidy the test folder", "completed", { settled: true, settledAt: new Date().toISOString(), pullRequests: [{ url: "https://example.com/corner-shop/pull/39", state: "merged" }] }),
  thread("t-6", "Compare two ways to cache the product list", "completed"),
];
const browser = await launch(), t3 = await fakeT3(threads);
const several = await fakeT3([threads[0], threads[2], threads[4]]);
several.machines = [
  { id: "made-up-attic", label: "Attic workstation", projects: { p1: "garden-planner", p2: "seed-catalog" }, threads: [thread("t-1", "Draw the beds by season", "running"), thread("t-2", "Which units for the spacing?", "running", { waitingForInput: true, providerInstanceId: "atelier", model: "model-y" }), thread("t-3", "Import the seed list", "completed", { settled: true, settledAt: new Date().toISOString(), projectId: "p2" })] },
  { id: "made-up-barn", label: "Barn", projects: { p1: "print-queue" }, threads: [thread("t-1", "Retry the jobs that jam", "running", { providerInstanceId: "atelier", model: "model-y" }), thread("t-2", "Pick the paper size", "running", { waitingForInput: true })] },
];
const demo = await board(), empty = await board({ demo: false }), linked = await board({ t3: t3.origin, demo: false }), found = await board({ t3: t3.origin }), locked = await board({ host: "0.0.0.0" }), group = await board({ t3: several.origin, demo: false });
const connect = async (b) => {
  let url;
  for (let i = 0; i < 100 && !url; i++) url = await b.ask("POST", "/api/t3/connect").then((r) => r.url, () => sleep(100));
  await fetch(/href="([^"]+)"/.exec(await fetch(url).then((r) => r.text()))[1].replace(/&amp;/g, "&"));
};
await connect(linked);
// Something stays off the board: chosen before the first connection in `apart`, and holding in `ruling`.
const [apart, ruling] = await Promise.all([board({ demo: false }), board({ demo: false, t3: t3.origin })]), ruled = (p) => p.until("the rule", () => document.querySelector("#field-leave")?.value);
for (const b of [apart, ruling]) b.command(["t3", "leave-out", "--title", "Nightly", "--title", "[Private]", "--only-live", "on"]);
await connect(ruling);
await linked.ask("POST", "/api/cards", { title: "Call the printer shop", note: "Ask about the matte paper.", project: "home", column: "next" });
const shared = await board({ demo: false });
shared.command(["space", "rename", "main", "Home"]);
shared.command(["space", "new", "Studio"]);
for (const [space, title, column] of [["main", "Pick a color for the hallway", "you"], ["main", "Buy soil for the balcony", "next"], ["studio", "Approve the autumn poster", "you"], ["studio", "Choose the paper", "you"], ["studio", "Write the release notes", "next"]]) await shared.ask("POST", "/api/cards?space=" + space, { title, column });
const accounts = await fakeProvider(["ana@example.com", "bo@example.com", "cy@example.com", "dee@example.com", "eve@example.com"]);
const fill = async (b) => {
  b.command(["space", "rename", "main", "Home"]);
  b.command(["space", "new", "Studio"]);
  b.command(["space", "new", "Garden"]);
  b.command(["people", "owner", "ana@example.com"]);
  b.command(["people", "add", "bo@example.com", "--space", "studio"]);
  b.command(["people", "add", "cy@example.com", "--space", "studio,garden", "--with-t3"]);
  b.command(["people", "add", "eve@example.com", "--space", "garden"]);
  await b.ask("PATCH", "/api/rules?space=studio", { owner: "Ana", personTag: "ana decide" });
  await b.ask("PATCH", "/api/rules?space=garden", { owner: "Eve" });
  const lease = await b.ask("POST", "/api/cards?space=studio", { title: "Assinar o contrato do ateliê", assignee: "Ana", tags: ["ana decide", "contrato"], due: "2099-02-03", note: "A dona do prédio quer de volta nesta semana." });
  await b.ask("POST", `/api/cards/${lease.id}/comments?space=studio`, { text: "Falta conferir a página 3." });
  for (const title of ["Encomendar a tinta", "Comparar três gráficas", "Pintar a parede dos fundos"]) {
    const { id } = await b.ask("POST", "/api/cards?space=studio", { title, column: "done", proof: "Vi pronto na segunda." });
    if (title !== "Encomendar a tinta") await b.ask("POST", `/api/cards/${id}/archive?space=studio`);
  }
  for (const [space, title, column] of [["main", "Pick a color for the hallway", "you"], ["main", "Buy soil for the balcony", "next"], ["studio", "Approve the autumn poster", "you"], ["studio", "Choose the paper", "you"], ["studio", "Write the release notes", "next"], ["garden", "Draw the beds by season", "you"]]) await b.ask("POST", "/api/cards?space=" + space, { title, column });
};
const [signed, spare] = await Promise.all([signedBoard(accounts, { fill }), signedBoard(accounts, { spareKey: true })]);
const as = (email) => (p) => enterAs(p, email), bottom = (p) => p.run(() => scrollTo(0, document.body.scrollHeight)), people = async (p) => { await p.click("#people"); await p.until("the list", () => document.querySelector(".person")); };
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
// The same board, later: things were said, one card needs proof, some are put away and some conversations stopped.
const later = await board({ demo: false, t3: t3.origin });
await connect(later);
await later.ask("PATCH", "/api/rules", { proof: true });
const builder = later.agent("Juniper"), made = [];
for (const c of [
  { title: "Make a sign for the door", for: "agent", brief: { deliver: "A sign with the name and the hours." }, tags: ["paper"], assignee: "Rui", link: "https://example.com/sign", note: "The door has no sign, and people ask next door." },
  { title: "Compare three printers", column: "done", proof: "https://example.com/printers" }, { title: "Pick the paper", column: "done", proof: "The sample is on the table, matte, 200 g." },
  { title: "Paint the back wall", column: "done", proof: "Seen from the street.", project: "workshop" }, { title: "Order the ink", column: "done", proof: "It arrived on Monday." },
]) made.push((await later.ask("POST", "/api/cards", c)).id);
await builder("POST", `/api/cards/${made[0]}/comments`, { text: "Should the hours of the holidays be on it?" });
await later.ask("POST", `/api/cards/${made[0]}/comments`, { text: "No. Only the seven days of a normal week." });
await builder("PATCH", "/api/cards/" + made[0], { nextStep: "Print a draft", due: "2099-04-12" });
await builder("POST", `/api/cards/${made[0]}/work`, { step: "Drawing the letters" });
await later.ask("POST", `/api/cards/${made[3]}/comments`, { text: "It took two coats." });
for (const id of made.slice(3)) await later.ask("POST", `/api/cards/${id}/archive`);
// A shop whose watcher leaves errors here.
const doors = await board({ demo: false }), watcher = doors.command(["door", "new", "shop-watcher", "--per-hour", "14"]), nightly = doors.command(["door", "new", "nightly-jobs", "--when-done", "new"]);
await doors.ask("PATCH", "/api/rules", { asks: ["context"] });
const knock = (password, body) => fetch(doors.url + "/door/errors", { method: "POST", headers: { Authorization: "Bearer " + password, "Content-Type": "application/json" }, body: JSON.stringify({ fingerprint: body.title, ...body }) });
const seen = { context: "Buyers see an empty page after they pay." };
await knock(watcher, { title: "Checkout: the payment took too long", detail: "TimeoutError in pay()\nbuyer: " + ["ana", "example.com"].join("@") + "\nretry 3 of 3", project: "corner-shop", times: 41, first: "2026-01-04T08:12:00Z", link: "https://example.com/errors/7", brief: seen });
await knock(watcher, { title: "Cart: the total is empty", project: "corner-shop", times: 3 });
await knock(nightly, { title: "The backup stopped halfway", detail: "Disk full", brief: { context: "It runs at two in the morning." } });
await doors.ask("POST", "/api/cards", { title: "Call the printer shop", column: "you" });
for (let i = 0; i < 30; i++) await knock(watcher, { title: "Cart: the total is empty" });
const seeDoors = async (p) => { await p.click(".drawer button", "See the doors"); await p.until("the doors", () => document.querySelector(".doors li")); };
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
const BY = "Encomendar as molduras";
if (["signin-by-panel", "signin-by-talk-panel", "signin-by-archive-panel", "signin-by-door-panel", "signin-by-name-panel", "signin-by-list-panel"].some((name) => name.includes(only))) {
  accounts.names["ana@example.com"] = "Ana Souza";
  accounts.names["bo@example.com"] = "Bo Lima";
  const write = (method, path, body) => fetch(path, { method, headers: { "X-Boardlings": "1", "Content-Type": "application/json" }, body: JSON.stringify(body) }).then((r) => r.json());
  let id, other;
  for (const [email, ask] of [["ana@example.com", () => ["POST", "/api/cards?space=studio", { title: BY, note: "Três de 30 por 40.", column: "you" }]], ["bo@example.com", () => ["PATCH", `/api/cards/${id}?space=studio`, { note: "Três de 30 por 40, em carvalho." }]], ["ana@example.com", null]]) {
    const p = await browser.page({ anyCertificate: true });
    await p.go(signed.url);
    await enterAs(p, email);
    if (ask) id = (await p.run(write, ...ask())).id;
    if (ask) await p.run(write, "POST", `/api/cards/${id}/comments?space=studio`, { text: email.startsWith("ana") ? "Pode ser em carvalho?" : "Pode. Já pedi três." });
    // He finished another one, and she put it away.
    if (email.startsWith("bo")) other = (await p.run(write, "POST", "/api/cards?space=studio", { title: "Lixar o batente", column: "done", proof: "Vi pronto na terça." })).id;
    if (!ask) await p.run(write, "POST", `/api/cards/${other}/archive?space=studio`, {});
    // And a program outside left an error.
    if (!ask) {
      const password = signed.command(["door", "new", "loja", "--space", "studio"]);
      await p.run((password) => fetch("/door/errors", { method: "POST", headers: { Authorization: "Bearer " + password, "Content-Type": "application/json" }, body: JSON.stringify({ fingerprint: "pay", title: "O pagamento demorou demais", detail: "TimeoutError em pay()", times: 3 }) }).then((r) => r.status), password);
    }
    await p.close();
  }
  // Bo takes the name of the owner. Somebody else reads what the two of them said.
  accounts.names["bo@example.com"] = "Ana Souza";
  signed.command(["people", "add", "eve@example.com", "--space", "studio,garden"]);
  const p = await browser.page({ anyCertificate: true });
  await p.go(signed.url);
  await enterAs(p, "bo@example.com");
  await p.close();
  // And the list of people, with a name in another alphabet and one that is long, has no space and has a pile of accents.
  for (const [email, name] of [["cy@example.com", "\u041c\u0430\u0440\u0438\u043d\u0430 \u0412\u043e\u043b\u043a\u043e\u0432\u0430"], ["eve@example.com", "E" + "\u030d\u0308\u0301".repeat(7) + "vangelina".repeat(6)]]) {
    accounts.names[email] = name;
    const p = await browser.page({ anyCertificate: true });
    await p.go(signed.url);
    await enterAs(p, email);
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
  if (panelOpen !== /panel|address|not-found|expired|-card-|portuguese|settings|resting/.test(name)) throw new Error(`${name}: the panel is ${panelOpen ? "open" : "closed"}`);
  await p.shot(join(out, name + ".png"));
  // The refusal of an account comes with a 403, and the console says so.
  wrong.push(...p.problems.filter((x) => !(/not-listed|other-account/.test(name) && x.includes("status of 403"))).map((x) => name + ": " + x));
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
    await shoot(`t3-connected-${look}`, linked, page, [cards, tab("working")]);
    await shoot(`t3-connected-panel-${look}`, linked, page, [panel]);
    await shoot(`leave-out-before-panel-${look}`, apart, page, [panel, ruled]);
    await shoot(`leave-out-panel-${look}`, ruling, page, [panel, ruled, (p) => p.until("the projects", () => document.querySelector(".place"))]);
    await shoot(`leave-out-portuguese-panel-${look}`, ruling, { ...page, language: "pt-BR" }, [panel, ruled, (p) => p.until("the projects", () => document.querySelector(".place"))]);
    await shoot(`resting-${look}`, linked, page, [cards, (p) => p.click("#resting"), (p) => p.click(".stored summary")]);
    await shoot(`spaces-everything-${look}`, shared, page, [cards]);
    await shoot(`work-board-${look}`, work, page, [cards, tab("next")]);
    await shoot(`work-open-card-${look}`, work, page, [cards, tab("next"), (p) => p.click(".card-open", "Compare three")]);
    await shoot(`work-only-you-card-${look}`, work, page, [cards, tab("next"), (p) => p.click(".card-open", "Sign the lease")]);
    await shoot(`work-draft-card-${look}`, work, page, [cards, tab("next"), (p) => p.click(".card-open", "Make a sign")]);
    await shoot(`work-missing-card-${look}`, work, page, [(p) => p.click("#new"), (p) => p.click(".choice", "For an agent"), (p) => p.type("#field-title", "Paint the back wall"), (p) => p.type("#field-ask-context", "The paint is peeling next to the window.")]);
    await shoot(`work-settings-${look}`, work, page, [cards, (p) => p.click("#settings")]);
    await shoot(`work-portuguese-card-${look}`, work, { ...page, language: "pt-BR" }, [(p) => p.click("#new"), (p) => p.click(".choice", "Para um agente"), (p) => p.type("#field-title", "Pintar a parede dos fundos")]);
    await shoot(`later-comments-card-${look}`, later, page, [cards, tab("working"), (p) => p.click(".card-open", "Make a sign"), (p) => p.click(".jump"), (p) => p.click(".fold > summary", "History"), (p) => p.run(() => document.querySelector(".talk").scrollIntoView())]);
    await shoot(`later-finish-card-${look}`, later, page, [cards, tab("working"), (p) => p.click(".stamp")]);
    await shoot(`later-done-${look}`, later, page, [cards, tab("done")]);
    await shoot(`later-full-card-${look}`, later, page, [cards, tab("working"), (p) => p.click(".card-open", "Make a sign"), (p) => p.click(".form details summary"), (p) => p.run(() => { document.querySelector(".drawer-body").scrollTop = 0; document.querySelector(".drawer").scrollTop = 0; })]);
    await shoot(`later-resting-${look}`, later, page, [cards, (p) => p.click("#resting"), (p) => p.click(".stored summary")]);
    await shoot(`later-search-${look}`, later, page, [cards, tab("done"), (p) => p.type("#search", "the"), (p) => p.has("#archive-found", "archive")]);
    await shoot(`later-archive-panel-${look}`, later, page, [cards, tab("done"), (p) => p.click("#column-done .stored-open"), (p) => p.click(".stored summary", "Paint the back wall")]);
    await shoot(`door-board-${look}`, doors, page, [cards, tab("next")]);
    await shoot(`door-open-card-${look}`, doors, page, [cards, tab("next"), (p) => p.click(".card-open", "Checkout")]);
    await shoot(`door-draft-card-${look}`, doors, page, [cards, tab("next"), (p) => p.click(".card-open", "Cart")]);
    await shoot(`door-list-panel-${look}`, doors, page, [cards, (p) => p.click("#settings"), seeDoors]);
    await shoot(`door-made-panel-${look}`, doors, page, [cards, (p) => p.click("#settings"), seeDoors, (p) => p.type("#field-doorName", look), (p) => p.click(".drawer button", "Create door"), (p) => p.until("made", () => document.querySelector(".fresh code"))]);
    await shoot(`door-portuguese-panel-${look}`, doors, { ...page, language: "pt-BR" }, [cards, (p) => p.click("#settings"), (p) => p.click(".drawer button", "Ver as portas")]);
    await shoot(`machines-you-${look}`, group, page, [cards, tab("working")]);
    await shoot(`machines-panel-${look}`, group, page, [panel, (p) => p.until("the machines", () => document.querySelector(".machine-group .place")), (p) => p.run(() => document.getElementById("t3-places").scrollIntoView())]);
    const door = { ...page, anyCertificate: true, language: "pt-BR" };
    await shoot(`signin-enter-${look}`, signed, door);
    await shoot(`signin-people-panel-${look}`, signed, door, [as("ana@example.com"), people]);
    await shoot(`signin-guest-${look}`, signed, door, [as("bo@example.com"), cards]);
    await shoot(`signin-only-person-card-${look}`, signed, door, [as("bo@example.com"), cards, (p) => p.click(".card-open", "Assinar o contrato"), (p) => p.has(".talk", "página 3")]);
    if (dark) return;
    await shoot(`signin-guest-done-${look}`, signed, door, [as("bo@example.com"), cards, tab("done")]);
    await shoot(`signin-guest-archive-panel-${look}`, signed, door, [as("bo@example.com"), cards, tab("done"), (p) => p.click("#column-done .stored-open"), (p) => p.click(".stored summary", "Pintar a parede")]);
    await shoot(`signin-owner-archive-panel-${look}`, signed, door, [as("ana@example.com"), cards, pick("Studio"), tab("done"), (p) => p.click("#column-done .stored-open")]);
    await shoot(`signin-enter-english-${look}`, signed, { ...door, language: "en-US" });
    await shoot(`signin-enter-spare-${look}`, spare, door);
    await shoot(`signin-owner-${look}`, signed, door, [as("ana@example.com"), cards, bottom]);
    await shoot(`signin-not-listed-${look}`, signed, door, [(p) => p.click("#account-go"), (p) => p.click("a", "dee@"), (p) => p.until("the refusal", () => document.querySelector(".after"))]);
    await shoot(`signin-change-panel-${look}`, signed, door, [as("ana@example.com"), people, (p) => p.click(".person:nth-child(3) .button"), (p) => p.run(() => document.querySelector("#person-email").closest("form").scrollIntoView())]);
    await shoot(`signin-remove-panel-${look}`, signed, door, [as("ana@example.com"), people, (p) => p.click(".person:nth-child(2) .button.danger", "Tirar")]);
    await shoot(`signin-unlink-panel-${look}`, signed, door, [as("ana@example.com"), people, (p) => p.click(".person:nth-child(4) .button.danger", "Desvincular")]);
    await shoot(`signin-by-panel-${look}`, signed, door, [as("bo@example.com"), (p) => p.click(".card-open", BY)]);
    await shoot(`signin-by-archive-panel-${look}`, signed, door, [as("bo@example.com"), cards, tab("done"), (p) => p.click("#column-done .stored-open"), (p) => p.click(".stored summary", "Lixar o batente"), (p) => p.click(".stored .fold > summary", "Histórico"), (p) => p.has(".stored .said li", "Criou")]);
    await shoot(`signin-by-door-panel-${look}`, signed, door, [as("bo@example.com"), (p) => p.click(".card-open", "O pagamento demorou"), (p) => p.click(".fold > summary", "Sobre este cartão"), (p) => p.has("#drawer .facts", "Criado por"), (p) => p.run(() => document.querySelector("#drawer .facts").scrollIntoView())]);
    await shoot(`signin-by-name-panel-${look}`, signed, door, [as("eve@example.com"), (p) => p.click(".space-pick", "Studio"), (p) => p.click(".card-open", BY), (p) => p.has(".talk li", "carvalho"), (p) => p.run(() => document.querySelector(".talk").scrollIntoView())]);
    await shoot(`signin-by-list-panel-${look}`, signed, door, [as("ana@example.com"), people]);
    await shoot(`signin-by-talk-panel-${look}`, signed, door, [as("bo@example.com"), (p) => p.click(".card-open", BY), (p) => p.has(".talk li", "carvalho"), (p) => p.click(".fold > summary", "Histórico"), (p) => p.has(".said li", "Criou"), (p) => p.run(() => document.querySelector(".talk").scrollIntoView())]);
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
  if (!only) await rest();
} finally {
  await browser.close();
  await Promise.all([demo, empty, linked, apart, ruling, found, locked, shared, work, later, group, doors, signed, spare].map((b) => b.close()));
  await Promise.all([t3.close(), several.close(), accounts.close()]);
}
console.log(wrong.length ? wrong.join("\n") : "The console was clean in every picture.");
process.exit(wrong.length ? 1 : 0);
