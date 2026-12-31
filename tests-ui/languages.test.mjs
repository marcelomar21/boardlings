// The whole page in one language: every text on the screen, every label and every notice, read as the browser shows it.
import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { languages } from "../web/strings.js";
import { launch, sleep } from "./browser.mjs";
import { board } from "./board.mjs";
import { fakeT3, thread } from "./fake-t3.mjs";

let browser;
before(async () => { browser = await launch(); });
after(() => browser.close());
/** What an agent of the crew is doing, in its own line: with many agents it has no room there, and is read by pointing at one. So this looks at the words, not at where they show. */
const doing = (p, text) => p.until(`an agent says "${text}"`, (x) => [...document.querySelectorAll(".agent-doing")].some((e) => e.textContent === x), text);

// Names, addresses and what an agent or a person wrote: the same in every language.
const NAMES = ["Boardlings", "T3 Code", "Maple", "Comet", "Biscuit", "Orbit", "Juniper", "storefront", "corner-shop", "field-guide", "print-room", "Studio", "model-x", "Workshop", "builder", "t3 auth pairing create --scope orchestration:read",
  "Which color for the button?", "Qual a cor do botão?", "Rebuild the index", "Reading the logs", "nobody has this", "Ana", "Rui", "needs-ana", "paper", "Budget", "Up to 200", "Ask for a sample", "Paint the wall", "shop", "garden", "winter", "size-*", "p".repeat(90)];
// Browsers do not agree on "5m ago" and "5 min. ago".
const DATES = {
  en: /^([A-Z][a-z]{2} \d{1,2}, \d{4}(, \d{1,2}:\d{2}\s[AP]M)?|now|yesterday|\d+ ?(m|min|h|hr|d|days?)\.? ago)$/,
  pt: /^(\d{1,2} de [a-z]{3}\.? de \d{4}(, \d{2}:\d{2})?|agora|ontem|anteontem|há \d+ ?(min|h|d|dias?)\.?)$/,
};

/** Tells whether a text is made only of our sentences in that language, names, numbers and dates. */
function reader(lang) {
  const quote = (text) => text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"), flat = (x) => (typeof x === "string" ? [x] : Object.values(x).flatMap(flat));
  const sentences = flat(languages[lang]).map((text) => new RegExp("^" + text.split(/\{\w+\}/).map(quote).join("(.+)") + "$"));
  const known = new Map();
  const reads = (text) => {
    if (!known.has(text)) { known.set(text, false); known.set(text, made(text)); }
    return known.get(text);
  };
  const made = (text) => {
    if (NAMES.includes(text) || /^[#+]?\d+$/.test(text) || /^http:\/\/(localhost|127\.0\.0\.1):\d+$/.test(text) || DATES[lang].test(text)) return true;
    for (const sentence of sentences) { const m = sentence.exec(text); if (m && m.slice(1).every(reads)) return true; }
    for (const between of [" · ", ": ", ", ", ...{ en: [", and ", " and "], pt: [" e "] }[lang], " "]) for (let at = text.indexOf(between); at > 0; at = text.indexOf(between, at + 1)) if (reads(text.slice(0, at)) && reads(text.slice(at + between.length))) return true;
    return false;
  };
  return reads;
}
/** Everything a person sees or hears: text, labels, hints, options and the title of the tab. */
const everything = () => {
  const found = [document.title], add = (x) => { const text = (x || "").replace(/\s+/g, " ").replace(/^, /, "").trim(); if (text) found.push(text); };
  const there = (el) => el.getClientRects().length || el.closest("select, #say");
  for (const walk = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT); walk.nextNode();) if (there(walk.currentNode.parentElement)) add(walk.currentNode.data);
  for (const el of document.querySelectorAll("body *")) if (there(el) && !el.closest('[aria-hidden="true"]')) for (const name of ["aria-label", "title", "placeholder", "alt", "aria-description"]) add(el.getAttribute(name));
  return { lang: document.documentElement.lang, found: [...new Set(found)] };
};

test("the reader tells one language from the other", () => {
  const en = reader("en"), pt = reader("pt");
  for (const text of ["Needs you", "Mark as done: Make search ignore accents", "Maple, Working. Show only this agent's cards. Reproducing the failure", "Pull request #122 open, opens in a new tab", "5min ago"]) assert.ok(en(text) && !pt(text), text);
  for (const text of ["Com você", "Marcar como feito: Fazer a busca ignorar acentos", "Pull request #122 aberto, abre em outra aba"]) assert.ok(pt(text) && !en(text), text);
  assert.ok(!pt("Marcar como feito: Make search ignore accents") && !pt("Not connected") && !en("Something new"));
});

test("pt-BR: what a person or an agent wrote is never translated, even in the words of the board", async (t) => {
  const say = languages.pt, english = (text) => languages.en.example.indexOf(text), pt = (text) => say.example[english(text)];
  const t3 = await fakeT3([thread("a", "Untitled", "running"), thread("b", "", "running")]);
  const b = await board({ t3: t3.origin }), p = await browser.page({ language: "pt-BR", still: true }); // a card on its way is not where the click goes
  t.after(async () => { await p.close(); await b.close(); await t3.close(); });
  const text = (part, id) => p.run((part, id) => document.querySelector(`.card[data-id="main/${id}"] ${part}`)?.textContent, part, id), title = (id) => text("h3", id);
  await p.go(b.url);
  await p.has(".card h3", pt("Export invoices as CSV"));
  await b.ask("PATCH", "/api/cards/demo-7", { title: "Remove the old login screen", note: "Waiting for the full test run." });
  await b.ask("PATCH", "/api/cards/demo-8", { title: "Write the release notes for version 2.4" });
  await b.ask("PATCH", "/api/cards/demo-6", { column: "waiting", note: "Follow the system setting by default." });
  await p.until("the changes", () => document.querySelector('.column[data-column="working"] .card[data-id="main/demo-6"] .reason[data-reason="waiting"]'));
  assert.deepEqual([await title("demo-7"), await title("demo-8"), await title("demo-6"), await title("demo-9")], ["Remove the old login screen", "Write the release notes for version 2.4", pt("Export invoices as CSV"), pt("Remove the old login screen")]);
  const note = async (id) => { await p.rest(); await p.click(`.card[data-id="main/${id}"] .card-open`); await p.has("#drawer h2", say.editCard); const written = await p.until("the note", () => document.getElementById("drawer").open && document.getElementById("field-note")?.value); await p.key("Escape"); return written; };
  assert.deepEqual([await note("demo-7"), await note("demo-6"), await note("demo-2")], ["Waiting for the full test run.", "Follow the system setting by default.", pt("Follow the system setting by default.")]);

  await b.ask("POST", "/api/demo", { on: false });
  const work = b.agent("builder"), card = await work("POST", "/api/cards", { title: "Export invoices as CSV", note: "It compares dates in two time zones." });
  await work("POST", `/api/cards/${card.id}/work`, { step: "Reading the invoice format" });
  await doing(p, "Reading the invoice format");
  assert.equal(await title(card.id), "Export invoices as CSV");
  await b.ask("PATCH", "/api/cards/" + card.id, { column: "done" });
  await doing(p, say.stepFinished.replace("{title}", "Export invoices as CSV"));

  let url;
  for (let i = 0; i < 100 && !url; i++) url = await b.ask("POST", "/api/t3/connect").then((x) => x.url, () => sleep(50));
  await fetch(/href="([^"]+)"/.exec(await fetch(url).then((x) => x.text()))[1].replace(/&amp;/g, "&"));
  await p.until("the conversations", () => document.querySelector('.card[data-id="main/t3-b"]'));
  assert.deepEqual([await title("t3-a"), await title("t3-b")], ["Untitled", say.untitled]);
});

for (const [language, lang, locale] of [["en-US", "en", "en"], ["pt-BR", "pt", "pt-BR"], ["fr-FR", "en", "en"]]) {
  const say = languages[lang], reads = reader(lang);
  const check = async (p, where) => {
    const { lang: marked, found } = await p.run(everything);
    assert.equal(marked, locale, where);
    assert.deepEqual(found.filter((text) => !reads(text)), [], `${where}, with the browser in ${language}`);
  };

  test(`${language}: the example, the forms and a refusal of the server`, async (t) => {
    const b = await board(), p = await browser.page({ language });
    t.after(async () => { await p.close(); await b.close(); });
    await p.go(b.url);
    await p.until("the board", () => document.querySelector(".card") && document.getElementById("live").dataset.line === "live");
    await check(p, "the example");
    await p.click(".card-open");
    await check(p, "a card of the example");
    await p.click("#drawer .push");
    await check(p, "before deleting");
    await p.key("Escape");
    await p.rest();
    await b.ask("PATCH", "/api/cards/demo-7", { column: "waiting" });
    await p.until("a card that moved", () => document.getElementById("say").textContent);
    await check(p, "what a screen reader hears");
    await p.type("#search", "nobody has this");
    await check(p, "a search without results");
    await p.type("#search", "");

    await p.click("#t3-open");
    await p.has("#t3-now h3", say.t3NotFoundHead);
    await p.type("#t3-origin", "http://192.0.2.1:3773");
    await p.click(".look button");
    await p.has("#t3-problem", say.t3AddressPlain);
    await p.type("#t3-origin", "http://localhost:3773");
    await check(p, "T3 Code not found");
    await p.key("Escape");

    await p.click("#new");
    await p.click(".extra > summary");
    await check(p, "a new card");
    await p.type("#field-link", "ftp://x");
    await p.click("#drawer .strong");
    await p.has("#problem-title", say.needTitle);
    await p.type("#field-link", "");
    await p.type("#field-title", "Rebuild the index");
    await p.run(() => document.getElementById("field-project").removeAttribute("maxlength")); // the field stops there, so only the server can refuse
    await p.type("#field-project", "p".repeat(90)); // over the limit of the server
    await p.click("#drawer .strong");
    await p.has("#drawer .notice", say.errTooLong);
    await check(p, "a refusal of the server");
  });

  test(`${language}: work for an agent, what only the person settles, and the settings`, async (t) => {
    const b = await board({ demo: false }), p = await browser.page({ language });
    t.after(async () => { await p.close(); await b.close(); });
    await b.ask("PATCH", "/api/rules", { owner: "Ana", personTag: "needs-ana", asks: ["context", "deliver", "check", { name: "Budget", example: "Up to 200" }], hiddenTags: ["size-*"] });
    for (const card of [
      { title: "Paint the wall", for: "agent", brief: { context: "Paint the wall", check: "Paint the wall" }, due: "2020-01-02" },
      { title: "Paint the wall", tags: ["needs-ana", "paper", "shop", "garden", "winter", "size-a4"], assignee: "Ana", nextStep: "Ask for a sample", due: "2099-01-02" }, { title: "Paint the wall", tags: ["paper", "shop", "garden"] },
      { title: "Paint the wall", waitingFor: "Rui" }, { title: "Paint the wall", column: "waiting" },
      { title: "Paint the wall", for: "agent", brief: { context: "x", deliver: "x", check: "x", budget: "x" } },
    ]) await b.ask("POST", "/api/cards", card);
    await p.go(b.url);
    await p.has(".card", say.onlyYou);
    await p.has(".card", say.waitingWho);
    await check(p, "the board");
    await p.click('.card:has([data-reason="draft"]) .card-open');
    await p.click(".extra > summary");
    await p.click(".fold > summary", say.about);
    await check(p, "a draft");
    await p.key("Escape");
    await p.click("#new");
    await p.click(".choice", say.forAgent);
    await p.type("#field-title", "Paint the wall");
    await check(p, "a new card for an agent");
    await p.key("Escape");
    await p.has(".toast", say.textKept);
    await p.click("#new");
    await check(p, "the text that was kept");
    await p.click(".extra > summary");
    await p.type("#field-tags", "a,b,c,d,e,f,g,h,i,j,k");
    await p.click("#drawer .strong");
    await p.has("#drawer .notice", say.errTags);
    await p.key("Escape");
    await p.click("#settings");
    await check(p, "the settings");
    await p.click("#drawer button", say.askAdd);
    await p.type(".own li:last-child .own-name", "Budget");
    await p.click("#drawer .strong");
    await p.has("#drawer .notice", say.errSameAsk);
    await p.type(".own li:last-child .own-name", "");
    await p.type("#field-owner", "");
    await p.click("#drawer .strong");
    await p.has("#problem-owner", say.settingsHalf);
    await check(p, "a rule left in half");
  });

  test(`${language}: the doors for errors, and what comes through them`, async (t) => {
    const b = await board({ demo: false }), p = await browser.page({ language });
    t.after(async () => { await p.close(); await b.close(); });
    const password = b.command(["door", "new", "shop", "--per-hour", "2"]), knock = () => fetch(b.url + "/door/errors", { method: "POST", headers: { Authorization: "Bearer " + password, "Content-Type": "application/json" }, body: JSON.stringify({ fingerprint: "a", title: "Rebuild the index", detail: "Ask for a sample" }) });
    for (let i = 0; i < 4; i++) await knock();
    await p.go(b.url);
    await p.until("the notice", () => !document.getElementById("bar").hidden);
    await check(p, "a card from a door, and what was left out");
    await p.click(".card-open");
    await p.click(".fold > summary", say.history);
    await p.has("ol.said", say.whatCreated);
    await p.click(".fold > summary", say.about);
    await check(p, "the card, open");
    await p.key("Escape");
    await p.click("#settings");
    await p.click("#drawer button", say.doorsOpen);
    await p.has(".doors", "shop");
    await p.type("#field-doorLimit", "0");
    await p.click("#drawer .strong");
    await p.has("#problem-doorName", say.doorNameRule);
    await check(p, "the doors, and a form that is wrong");
    await p.type("#field-doorName", "shop");
    await p.type("#field-doorLimit", "5");
    await p.click("#drawer .strong");
    await p.has("#problem-doorName", say.doorTaken);
    await p.type("#field-doorName", "Studio");
    await p.click("#drawer .strong");
    await p.has(".fresh", say.doorOnce);
    await p.click(".doors button", say.doorRevoke);
    await p.run(() => { for (const code of document.querySelectorAll(".fresh code")) code.remove(); }); // a password and a command
    await check(p, "a new door, and before revoking another");
  });

  test(`${language}: comments, the history, proof and the archive`, async (t) => {
    const b = await board({ demo: false }), p = await browser.page({ language });
    t.after(async () => { await p.close(); await b.close(); });
    await b.ask("PATCH", "/api/rules", { proof: true });
    const work = b.agent("builder"), { id } = await b.ask("POST", "/api/cards", { title: "Paint the wall", column: "you", due: "2099-01-02", for: "agent", brief: { deliver: "Paint the wall" } });
    await work("PATCH", "/api/cards/" + id, { due: null, column: "next", tags: ["paper"], note: "Ask for a sample", for: "you", brief: { deliver: "Ask for a sample" }, assignee: "Rui" });
    await work("POST", `/api/cards/${id}/work`, { step: "Reading the logs" });
    await p.go(b.url);
    await p.has(".card", "Paint the wall");
    await p.click(".card-open");
    await p.click(".talk > summary", say.comments);
    await p.click(".fold > summary", say.history);
    await p.has("ol.said", say.whatCreated);
    await p.click(".talk .button", say.commentAdd);
    await check(p, "a card without comments, and its history");
    await work("POST", `/api/cards/${id}/comments`, { text: "Ask for a sample" });
    await p.has(".talk", "Ask for a sample");
    await p.click(".talk .said .button");
    await check(p, "before deleting a comment");
    await p.key("Escape");
    await p.click(".stamp");
    await p.click("#drawer .strong");
    await p.has("#problem-proof", say.needProof);
    await check(p, "what shows that it is done");
    await p.type("#field-proof", "Ask for a sample");
    await p.click("#drawer .strong");
    await p.has(".card .step", say.proofIs.replace("{proof}", "Ask for a sample"));
    await p.has(".card .talked", "1");
    await check(p, "a card with proof and a comment");
    await p.click(".stored-open");
    await p.has("#drawer", say.archiveEmpty);
    await p.click("#drawer .button", say.archiveAll);
    await check(p, "before archiving everything");
    await p.click("#drawer .actions .button", say.archiveAll);
    await p.click(".stored summary");
    await p.has(".stored .talk", "Ask for a sample"); // the comments arrive above the history, and move what is about to be clicked
    await p.click(".stored .fold > summary", say.history);
    await p.has("ol.said", say.whatArchived);
    await check(p, "the archive");
    await p.click(".drawer-top button");
    await p.type("#search", "sample");
    await p.has("#archive-found", say.archiveHas.one.replace("{n}", 1));
    await check(p, "a search that finds one in the archive");
    await p.click("#archive-found button");
    await p.click(".stored summary");
    await p.has(".stored .talk", "Ask for a sample"); // here too: they move the button
    await p.click(".stored .button", say.bringBack);
    await p.has(".toast", say.broughtBack);
    await check(p, "a card that came back");
  });

  test(`${language}: T3 Code, from the first look to the last`, async (t) => {
    const t3 = await fakeT3([
      thread("a", "Which color for the button?", "running", { waitingForInput: true }), thread("b", "", "running", { providerInstanceId: null }), thread("c", "Qual a cor do botão?", "failed", { providerInstanceId: "_corner_desk" }),
      thread("d", "Rebuild the index", "waiting", { pullRequests: [{ url: "https://example.com/pull/7", state: "merged" }] }), thread("e", "Rebuild the index", "completed", { settled: true, settledAt: new Date().toISOString() }),
      thread("f", "Rebuild the index", "completed"),
    ]);
    const b = await board({ demo: false, t3: t3.origin }), p = await browser.page({ language }), back = await browser.page({ language });
    t.after(async () => { await p.close(); await back.close(); await b.close(); await t3.close(); });
    await p.go(b.url);
    await p.has("#bar", say.emptyTitle);
    await check(p, "an empty board");
    await p.click("#t3-open");
    await p.has("#t3-now h3", say.t3FoundHead);
    await check(p, "T3 Code found");
    await p.until("the rule", () => !document.querySelector("#field-leave").disabled);
    await p.type("#field-leave", "a\n".repeat(51));
    await p.click("#t3-leave .button");
    await p.has("#t3-leave .problem", say.errLeaveTitles);
    await check(p, "too many beginnings of titles");
    await p.type("#field-leave", "");
    const ask = async () => {
      const n = p.opened.length;
      await p.click("#t3-now .actions .strong");
      await p.has("#t3-now h3", say.t3ConnectingHead);
      for (let i = 0; i < 100 && !p.opened[n]?.url.includes("/oauth/authorize"); i++) await sleep(50);
      await p.cdp("Page.bringToFront");
      return p.opened[n].url;
    };
    const returns = async (url, text) => { await back.cdp("Page.bringToFront"); await back.go(url); await back.has("main p", text); await check(back, "the page T3 Code comes back to"); await p.cdp("Page.bringToFront"); };

    let url = await ask();
    await check(p, "waiting for the approval");
    const denied = `${b.url}/t3/callback?error=access_denied&state=${new URL(url).searchParams.get("state")}`;
    await returns(denied, say.t3_denied);
    await p.has("#t3-now .hint", say.t3_denied);
    await check(p, "not approved");
    await returns(denied, say.t3_old_link);
    url = await ask();
    await returns(/href="([^"]+)"/.exec(await fetch(url).then((r) => r.text()))[1].replace(/&amp;/g, "&"), say.t3_done);
    await p.has("#t3-now h3", say.t3ConnectedHead);
    await p.has("#t3-now .t3-text", say.t3ConnectedText.other.replace("{n}", 6));
    await check(p, "connected");
    await p.key("Escape");
    await p.has(".card h3", say.untitled);
    await p.has(".card .who-name", say.agent);
    assert.equal(await p.run((name) => [...document.querySelectorAll(".card .who-name")].filter((x) => x.textContent === name).length, say.agent), 2, "no kind, or only a nickname");
    await check(p, "the conversations");
    await p.click('.column[data-column="done"] .card-open');
    await check(p, "a conversation");
    await p.key("Escape");
    await p.type("#search", "rebuild");
    await p.has("#resting-found", say.restingFound.one.replace("{n}", 1));
    await check(p, "a search that finds one at rest");
    await p.click("#resting-found button");
    await p.click(".stored summary");
    await p.has(".stored-body", say.openConversation);
    await check(p, "the conversations at rest");
    await p.key("Escape");
    await p.type("#search", "");

    // The words of an agent stay. What the board says when it finishes does not.
    const work = b.agent("builder"), card = await work("POST", "/api/cards", { title: "Rebuild the index" });
    await work("POST", `/api/cards/${card.id}/work`, { step: "Reading the logs" });
    await doing(p, "Reading the logs");
    await check(p, "an agent at work");
    await p.click(".stamp");
    await doing(p, say.stepFinished.replace("{title}", "Rebuild the index"));
    await p.has(".toast", say.undo);
    await check(p, "an agent that finished");

    t3.up = false;
    await p.has("#bar", say.lostBar);
    await p.click("#t3-open");
    await p.has("#t3-now .hint", say.t3_silent);
    await check(p, "T3 Code lost");
    await p.click("#t3-now .t3-off");
    await check(p, "before disconnecting");
    await p.click("#t3-now .danger");
    await p.has("#t3-problem", say.t3GoneHalf);
    await p.has("#t3-now .hint", say.t3_revoke_there);
    await check(p, "disconnected on one side");
  });

  test(`${language}: spaces`, async (t) => {
    const t3 = await fakeT3([thread("a", "Rebuild the index", "running"), thread("b", "Which color for the button?", "running", { projectId: "p2" })]);
    const b = await board({ demo: false, t3: t3.origin }), p = await browser.page({ language });
    t.after(async () => { await p.close(); await b.close(); await t3.close(); });
    b.command(["space", "new", "Studio"]); // the main one has no name of its own, so the page gives it one
    for (const [space, column] of [["main", "you"], ["studio", "you"], ["studio", "you"]]) await b.ask("POST", "/api/cards?space=" + space, { title: "Rebuild the index", column });
    let url;
    for (let i = 0; i < 100 && !url; i++) url = await b.ask("POST", "/api/t3/connect").then((x) => x.url, () => sleep(50));
    await fetch(/href="([^"]+)"/.exec(await fetch(url).then((x) => x.text()))[1].replace(/&amp;/g, "&"));
    await p.go(b.url);
    await p.has("#spaces", say.everything);
    await p.has(".card .space", say.spaceMain);
    await p.has(".t3-state", say.t3On);
    await check(p, "every space together");
    assert.deepEqual(await p.run(() => [...document.querySelectorAll(".space-pick")].map((x) => x.getAttribute("aria-label"))), [[say.everything, 3], [say.spaceMain, 1], ["Studio", 2]].map(([name, n]) => say.spaceNeeds[n === 1 ? "one" : "other"].replace("{name}", name).replace("{n}", n)));
    await p.click("#new");
    await p.has("#drawer label", say.fieldSpace);
    await check(p, "a new card, with a space to choose");
    await p.key("Escape");
    await p.click(".card-open");
    await check(p, "a card in a space");
    await p.key("Escape");
    await p.click("#t3-open");
    await p.has("#t3-places h3", say.placesHead);
    await p.has("#t3-places .hint", say.spaceMain);
    await check(p, "where each project goes");
    await p.choose("#place-0", "-");
    await p.has("#leave-now", say.leaveNow.one.replace("{n}", 1));
    await check(p, "a project that is left out");
    await p.choose("#place-0", "main");
    await p.until("it is back", () => document.getElementById("leave-now").hidden);
    await p.key("Escape");
    // The page reads the board again after a project comes back, and that would undo what is made up here.
    await p.until("the bar", async (text) => {
      const { S, render } = await import("/board.js");
      S.spaces[1].broken = true;
      render();
      return document.getElementById("bar").textContent.includes(text);
    }, say.spaceBroken.replace("{name}", "Studio"));
    await check(p, "a space that did not open");
    await p.click('.space-pick[data-space="studio"]');
    await sleep(1200); // the board looks at the list once a second
    assert.ok(b.command(["space", "delete", "studio"], "studio\n").includes("Deleted the space Studio."));
    await p.has(".toast", say.spaceGone);
    await check(p, "a space that was deleted");
  });

  test(`${language}: the access key page`, async (t) => {
    const b = await board({ host: "0.0.0.0" }), p = await browser.page({ language });
    t.after(async () => { await p.close(); await b.close(); });
    await p.go(b.url);
    await p.has("h1", say.enterTitle);
    await check(p, "the access key page");
    await p.type("#key", "wrong");
    await p.key("Enter");
    await p.has("#problem", say.enterWrong);
    await check(p, "a wrong key");
  });
}
