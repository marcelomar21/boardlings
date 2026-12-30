// Areas and agents with a name: made and changed on the page, seen on the board, and nowhere to be seen where nobody made any.
import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { launch } from "./browser.mjs";
import { PHONE, closed, fits, marks, mcp, scenes } from "./scene.mjs";
import { fakeT3, thread } from "./fake-t3.mjs";

let browser;
before(async () => { browser = await launch(); });
after(() => browser.close());
const scene = scenes(() => browser);

const cards = (p) => p.run(() => [...document.querySelectorAll(".card h3")].map((x) => x.textContent).sort());
const strip = (p) => p.run(() => [...document.querySelectorAll(".area-pick")].filter((x) => x.getClientRects().length).map((x) => x.innerText.replace(/\s+/g, " ").trim() + (x.getAttribute("aria-pressed") === "true" ? " *" : "")));
const agents = (p) => p.run(() => [...document.querySelectorAll(".agent")].map((x) => [x.querySelector(".agent-name").textContent, x.querySelector(".agent-role").textContent, x.querySelector(".agent-state").innerText.trim(), x.querySelector(".bl").dataset.kind].join(", ")));
/** Opens the panel of the areas or of the agents, from the settings. */
const list = async (p, name) => { await p.click("#settings"); await p.click(".drawer .actions .button", name); await p.has("#drawer-head", name); };
/** The control under this label, in the line that is open. */
const under = async (p, label, text) => {
  const id = await p.until("a field " + label, (l) => [...document.querySelectorAll(".drawer .field label")].filter((x) => x.checkVisibility() && x.textContent.startsWith(l)).at(-1)?.htmlFor, label);
  if (text !== undefined) await p.type("#" + id, text);
  return "#" + id;
};
const save = (p) => p.click(".drawer .button.strong");

test("without an area and without a name, the board is as it was", async (t) => {
  const { b, p } = await scene(t);
  await b.ask("POST", "/api/cards", { title: "Alone", for: "agent" });
  await p.has(".card", "Alone");
  assert.deepEqual(await p.run(() => ["areas", "filter"].map((id) => document.getElementById(id).getClientRects().length)), [0, 0]);
  assert.equal(await p.run(() => document.querySelectorAll(".area-dot, .in-area, .agent-role:not([hidden])").length), 0);
  await p.click(".card-open", "Alone");
  await p.click(".extra > summary");
  assert.ok(!(await p.text("#drawer")).includes("Area"));
  await p.key("Escape");
  await closed(p);
  await p.click("#new");
  await p.click(".choice", "For an agent");
  await p.click(".extra > summary");
  assert.ok(!(await p.text("#drawer")).includes("Area"));
});

for (const [size, page] of [["a computer", {}], ["a phone", PHONE]]) test(`areas on ${size}: made, seen, filtered, put away and brought back`, async (t) => {
  const { b, p } = await scene(t, { page });
  for (const title of ["Paint the frame", "List the soups", "Call the bank"]) await b.ask("POST", "/api/cards", { title, column: "you" });
  await list(p, "Areas");
  await p.has(".drawer", "No areas yet.");
  await save(p);
  await p.has(".drawer .problem", "Write a name.");
  await under(p, "Name", "Shop window");
  await under(p, "How it is going", "The first coat is dry");
  await save(p);
  await p.has(".stored-title", "Shop window");
  await p.until("the form is empty again", () => [...document.querySelectorAll(".drawer .fold input")].every((x) => !x.value));
  await under(p, "Name", "Menu");
  await save(p);
  await p.has(".stored-title", "Menu");
  await p.until("the form is empty again", () => [...document.querySelectorAll(".drawer .fold input")].every((x) => !x.value));
  await under(p, "Name", "MENU");
  await save(p);
  await p.has(".drawer .problem", "There is already an area with this name.");
  assert.match(p.problems.splice(0).join("\n"), /^log: .*409 .*\/api\/areas\?space=main$/, "the browser notes the refusal, and nothing else");
  assert.deepEqual(await fits(p), []);
  await p.key("Escape");
  await p.has(".question", "Close without saving?");
  await p.click(".button.danger", "Discard changes");
  await closed(p);
  assert.deepEqual(await strip(p), ["Shop window The first coat is dry", "Menu"]);
  if (page.touch) assert.ok(await p.run(() => document.getElementById("areas").getBoundingClientRect().height < 70 && document.documentElement.scrollWidth <= innerWidth), "one short line on a phone");

  // On a card: chosen by its name, and shown by its name.
  await p.click(".card-open", "Paint the frame");
  await p.click(".extra > summary");
  await p.choose("#field-area", "shop-window");
  await save(p);
  await closed(p);
  await p.has(".card .in-area", "Shop window");
  // The filter, with the whole state and who wrote it. The search knows the name too.
  await p.click(".area-pick", "Shop window");
  await p.until("only its card", () => document.querySelectorAll(".card").length === 1);
  await p.has("#filter", "The first coat is dry");
  assert.match(await p.text("#filter"), /Only Shop window[\s\S]*You,/);
  await p.click("#new");
  await p.type("#field-title", "Hang the sign");
  assert.match(await p.text(".extra > summary"), /Shop window/);
  await save(p);
  await closed(p);
  await p.until("the new card is of the area on the screen", () => document.querySelectorAll(".card").length === 2);
  await p.click("#filter .button", "Show all");
  await p.until("all of them", () => document.querySelectorAll(".card").length === 4);
  await p.type("#search", "window");
  await p.until("found by the area", () => document.querySelectorAll(".card").length === 2);
  await p.type("#search", "");

  // An agent writes how it is going, and the board follows.
  await mcp(b, "painter")("area_state", { id: "shop-window", state: "Waiting for the glass" });
  await p.has(".area-pick", "Waiting for the glass");

  // Another name, color and place. Then it is put away: the cards stay and still say it.
  await p.click(".area-edit");
  await p.click(".stored summary", "Shop window");
  await under(p, "Name", "Front");
  await p.choose(await under(p, "Color"), "plum");
  await p.click(".stored .button.strong", "Save");
  await p.has(".stored-title", "Front");
  await p.until("the line closes", () => !document.querySelector(".stored details[open]"));
  await p.click(".stored summary", "Front");
  await p.click('.stored [aria-label="Move Front down"]');
  await p.until("the new order", () => document.querySelector(".area-pick").textContent.includes("Menu"));
  assert.equal(await p.run(() => document.querySelector('.card .area-dot').dataset.color), "plum");
  await p.click(".stored .button", "Put away");
  await p.has(".drawer .fold > summary", "Put away");
  await p.until("gone from the board", () => document.querySelectorAll(".area-pick").length === 1);
  await p.key("Escape");
  await closed(p);
  assert.equal((await cards(p)).length, 4);
  await p.has(".card .in-area", "Front");
  await p.click(".card-open", "Paint the frame");
  await p.click(".extra > summary");
  assert.deepEqual(await p.run(() => [...document.getElementById("field-area").options].map((x) => x.text)), ["No area", "Menu", "Front (put away)"]);
  // The history says the names, not the ids.
  await p.click(".fold > summary", "History");
  await p.has(".drawer .said", "Area: Front");
  await p.key("Escape");
  await closed(p);
  await p.click(".area-edit");
  await p.click(".fold > summary", "Put away");
  await p.click(".put-away .button", "Bring back");
  await p.until("back on the board", () => document.querySelectorAll(".area-pick").length === 2);
});

test("a space that asks for the area says so on the form, and only while it has one", async (t) => {
  const { b, p } = await scene(t);
  await b.ask("POST", "/api/areas", { name: "Menu" });
  await p.has(".area-pick", "Menu");
  await p.click("#settings");
  await p.click('.check input[value="area"]');
  await save(p);
  await closed(p);
  await p.click("#new");
  await p.click(".choice", "For an agent");
  await p.type("#field-title", "List the soups");
  await p.type("#field-ask-deliver", "A list");
  assert.deepEqual(await marks(p), ["deliver: ready", "area: missing"]);
  assert.match(await p.text(".standing"), /Still missing: Area/);
  await p.choose("#field-area", "menu");
  assert.deepEqual(await marks(p), ["deliver: ready", "area: ready"]);
  await p.choose("#field-area", "");
  await save(p);
  await closed(p);
  await p.has(".card .reason", "Draft. Missing: Area");
  await b.ask("PATCH", "/api/areas/menu", { archived: true });
  await p.until("nothing to ask for", () => !document.querySelector(".card .reason"));
});

for (const [size, page] of [["a computer", {}], ["a phone", PHONE]]) test(`an agent with a name on ${size}: the same with and without work`, async (t) => {
  const { b, p } = await scene(t, { page });
  const painter = mcp(b, "painter");
  const { id } = await painter("card_add", { title: "Paint the frame" });
  await list(p, "Agents with a name");
  await under(p, "Name", "Bia");
  await under(p, "Role", "Signs and paint");
  await p.click('.figure:has(input[value="bell"])');
  await p.choose(await under(p, "Whose work is it?"), "key");
  await save(p);
  await p.has(".stored-title", "Bia");
  assert.deepEqual(await fits(p), []);
  await p.key("Escape");
  await closed(p);
  await p.has(".agent", "Bia");
  assert.deepEqual(await agents(p), ["Bia, Signs and paint, Idle, bell"]);
  await painter("work_start", { id, step: "First coat" });
  await painter("comment_add", { id, text: "Which red?" });
  await p.until("at work", () => /Working/.test(document.querySelector(".agent-state").innerText));
  assert.deepEqual(await agents(p), ["Bia, Signs and paint, Working, bell"]);
  if (page.touch) await p.click('.tab[data-view="working"]');
  await p.has(".card .who-name", "Bia");
  assert.equal(await p.run(() => document.querySelector(".card .bl").dataset.kind), "bell");
  // It signs with the name it has here, not with the one of its key.
  await p.click(".card-open", "Paint the frame");
  await p.has(".talk .signed", "Bia");
  assert.ok(!(await p.text("#drawer")).includes("painter"));
  await p.key("Escape");
  await closed(p);
  await painter("work_stop", { id });
  await p.until("idle", () => /Idle/.test(document.querySelector(".agent-state").innerText));
  // Without the name, it is the key again.
  await list(p, "Agents with a name");
  await p.click(".stored summary", "Bia");
  await p.click(".button.danger", "Remove");
  await p.has(".question", "Remove this name?");
  await p.click(".stored .question + .button", "Remove");
  await p.has(".drawer", "No agent has a name yet.");
  await p.until("the key again", () => document.querySelector(".agent-name").textContent === "painter");
});

test("a conversation of T3 Code: its name when it starts again, and the area of its project", async (t) => {
  const t3 = await fakeT3([thread("a", "Painter", "running")]);
  t.after(() => t3.close());
  const { b, p } = await scene(t, { t3: t3.origin });
  let url;
  await p.until("found", () => document.getElementById("t3-open").dataset.state === "found");
  url = (await b.ask("POST", "/api/t3/connect")).url;
  await fetch(/href="([^"]+)"/.exec(await fetch(url).then((r) => r.text()))[1].replace(/&amp;/g, "&"));
  await p.has(".card", "Painter");
  await list(p, "Agents with a name");
  await under(p, "Name", "Rui");
  await p.choose(await under(p, "Whose work is it?"), "talk");
  await under(p, "Conversation", "painter");
  await save(p);
  await p.has(".stored-title", "Rui");
  await p.key("Escape");
  await closed(p);
  await p.has(".card .who-name", "Rui");
  t3.threads.splice(0, 1);
  await p.until("resting", () => !document.querySelector(".card") && /Idle/.test(document.querySelector(".agent-state")?.innerText));
  t3.threads.push(thread("b", "Painter", "running"));
  await p.has(".card .who-name", "Rui");
  assert.equal(await p.run(() => document.querySelectorAll(".agent").length), 1);
  // The project goes to an area, also where there is only one space.
  await p.click("#t3-open");
  assert.ok(await p.run(() => document.getElementById("t3-places").hidden));
  await b.ask("POST", "/api/areas", { name: "Shop window" });
  await p.has("#t3-places label", "corner-shop");
  await p.choose("#place-0", "shop-window");
  await p.has(".card .in-area", "Shop window").catch(() => p.until("the area on the card", () => document.querySelector(".card .in-area")?.textContent.includes("Shop window")));
  await b.ask("GET", "/api/areas").then(({ areas }) => assert.equal(areas.length, 1));
});

test("projects of several machines, each to an area of the space it is in, on a phone", async (t) => {
  const t3 = await fakeT3([thread("a", "Prune the roses", "running")]);
  t3.machines = [{ id: "made-up-attic", label: "Attic", projects: { p1: "attic-lamp" }, threads: [thread("a", "Rewire the lamp", "running")] }];
  t.after(() => t3.close());
  const { b, p } = await scene(t, { t3: t3.origin, page: PHONE });
  b.command(["space", "new", "Studio"]);
  await b.ask("POST", "/api/areas", { name: "Garden" });
  await b.ask("POST", "/api/areas?space=studio", { name: "Lamps" });
  await p.until("found", () => document.getElementById("t3-open").dataset.state === "found");
  const { url } = await b.ask("POST", "/api/t3/connect");
  await fetch(/href="([^"]+)"/.exec(await fetch(url).then((r) => r.text()))[1].replace(/&amp;/g, "&"));
  await p.until("both cards", () => document.querySelectorAll(".card").length === 2);
  await p.click("#t3-open");
  const lists = (name) => p.until("the lists of " + name, (x) => [...document.querySelectorAll("#t3-places .place")].find((e) => e.textContent.startsWith(x))?.querySelector("select").id, name);
  // The areas on offer are those of the space, and change with it.
  const id = "#" + await lists("attic-lamp"), offered = () => p.run((s) => [...document.querySelector(s + "-area").options].map((x) => x.text), id);
  assert.deepEqual(await offered(), ["No area", "Garden"]);
  await p.choose(id, "studio");
  await p.until("the areas of the other space", (s) => document.querySelector(s + "-area")?.options[1]?.text === "Lamps", id);
  await p.choose(id + "-area", "lamps");
  await p.until("on the card", () => [...document.querySelectorAll(".card")].some((x) => x.textContent.includes("Rewire") && x.querySelector(".in-area")?.textContent.includes("Lamps")));
  assert.equal(await p.run(() => document.querySelectorAll(".card .in-area").length), 1, "the project with the same id on the other machine stays as it was");
  assert.deepEqual(await fits(p), []);
});

test("two spaces with the same area: apart in the line, in the filter and on the cards", async (t) => {
  const { b, p } = await scene(t);
  b.command(["space", "new", "Studio"]);
  await p.has("#spaces", "Studio");
  for (const [space, state] of [["main", "Ours"], ["studio", "Theirs"]]) {
    await b.ask("POST", "/api/areas?space=" + space, { name: "Window", state });
    await b.ask("POST", "/api/cards?space=" + space, { title: "Card of " + space, area: "window" });
  }
  await p.until("both", () => document.querySelectorAll(".area-pick").length === 2 && document.querySelectorAll(".card").length === 2);
  assert.deepEqual(await strip(p), ["Window Main Ours", "Window Studio Theirs"]);
  await p.click(".area-pick", "Theirs");
  await p.until("one card", () => document.querySelectorAll(".card").length === 1);
  assert.deepEqual(await cards(p), ["Card of studio"]);
  // The other space does not have it on the screen, so the filter goes away with it.
  await p.click(".space-pick", "Main");
  await p.has(".card", "Card of main");
  assert.deepEqual(await strip(p), ["Window Ours"]);
  // What the terminal does shows here.
  b.command(["area", "rename", "window", "Front", "--space", "main"]);
  await p.has(".card .in-area", "Front");
});

test("by keyboard and by ear", async (t) => {
  const { b, p } = await scene(t);
  await b.ask("POST", "/api/areas", { name: "Menu", state: "Two soups to go" });
  await b.ask("POST", "/api/cards", { title: "List the soups", area: "menu" });
  await p.has(".card .in-area", "Menu");
  await p.run(() => document.querySelector(".area-pick").focus());
  await p.key("Enter");
  await p.until("chosen", () => document.activeElement.matches('.area-pick[aria-pressed="true"]'));
  const heard = await p.run(() => [document.getElementById("areas").getAttribute("aria-label"), document.activeElement.getAttribute("aria-label"), document.querySelector(".in-area .sr").textContent]);
  assert.deepEqual(heard, ["Areas", "Area Menu. Show only its cards. Two soups to go", "Area: Menu"]);
  await p.key("Tab");
  await p.key("Enter");
  await p.has("#drawer-head", "Areas");
  await p.key("Escape");
  await closed(p);
  assert.ok(await p.run(() => document.activeElement.matches(".area-edit")), "back to where it was");
});
