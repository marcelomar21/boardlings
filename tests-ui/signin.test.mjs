// Entering with an account, and the list of people, in a real browser through https.
import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { launch, sleep } from "./browser.mjs";
import { enterAs, fakeProvider, signedBoard } from "./signin.mjs";
import { YOU } from "./scene.mjs";

const ANA = "ana@example.com", BO = "bo@example.com";
let browser, provider, b;
const fill = async (b) => {
  b.command(["space", "new", "Studio"]);
  b.command(["space", "new", "Garden"]);
  b.command(["people", "owner", ANA]);
  for (const [space, title] of [["main", "Pick the paper"], ["studio", "Water the plants"], ["garden", "Sort the seeds"]]) await b.ask("POST", "/api/cards?space=" + space, { title, column: "you" });
};
before(async () => {
  [browser, provider] = await Promise.all([launch(), fakeProvider([ANA, BO, "dee@example.com"])]);
  b = await signedBoard(provider, { fill });
});
after(async () => { await browser?.close(); await b?.close(); await provider?.close(); });
const open = async (options = {}) => { const p = await browser.page({ anyCertificate: true, ...options }); await p.go(b.url); return p; };
const at = (p, path) => p.until("the page " + path, (path) => location.pathname === path, path);
const visible = (p, selector) => p.run((s) => [...document.querySelectorAll(s)].filter((e) => e.getClientRects().length).map((e) => e.innerText.trim()), selector);
/** A console line about a status is not a mistake of the page. */
const clean = (p) => assert.deepEqual(p.problems.filter((x) => !/the server responded with a status of (401|403|409|422)/.test(x)), []);
const fits = (p) => p.run(() => document.documentElement.scrollWidth <= innerWidth && [...document.querySelectorAll("dialog[open]")].every((d) => d.scrollWidth <= d.clientWidth));

test("an owner enters, changes the list, and a guest sees only what was chosen", async () => {
  const ana = await open();
  await at(ana, "/enter");
  assert.deepEqual([await visible(ana, "h1"), await visible(ana, "button, input")], [["Sign in"], ["Continue with your account"]], "no key is asked for");
  await enterAs(ana, ANA);
  assert.equal(await ana.run(() => location.pathname + location.search), "/", "nothing of the sign-in stays in the address");
  assert.deepEqual(await visible(ana, "#me"), [ANA]);
  assert.equal((await visible(ana, ".space-pick")).length, 4);

  await ana.click("#people");
  await ana.has(".person", ANA);
  assert.ok(await ana.run(() => [...document.querySelectorAll("#drawer input, #drawer select")].every((e) => e.labels.length === 1)), "every field has a name");
  await ana.click("#drawer form .button.strong");
  await ana.has("#person-problem", "email address");
  await ana.type("#person-email", BO);
  await ana.click("#drawer form .button.strong");
  await ana.has("#person-problem", "at least one space");
  await ana.click("label[for=person-space-studio]");
  await ana.click("#drawer form .button.strong");
  await ana.has(".person", "Guest. Opens: Studio");
  assert.deepEqual(await visible(ana, ".person .reason"), [], "nothing more to say of this one");
  await ana.has(".toast", "They can sign in now");

  const bo = await open({ language: "pt-BR", width: 390, height: 844, touch: true });
  assert.deepEqual(await visible(bo, "h1, #account button"), ["Entre", "Continuar com sua conta"]);
  assert.ok(await fits(bo));
  await enterAs(bo, BO);
  await bo.has(".card", "Water the plants");
  const text = await bo.run(() => document.documentElement.outerHTML);
  for (const hidden of ["Pick the paper", "Sort the seeds", "Garden", ANA]) assert.ok(!text.includes(hidden), hidden);
  assert.deepEqual(await visible(bo, ".space-pick, #t3-open, #people, #bar button"), [], "one space, and nothing of the owners");
  assert.ok(await fits(bo));

  // A second space, on the open page. There is no "Everything": those two are not everything.
  await ana.click(".person:nth-child(2) .button");
  await ana.click("label[for=person-space-garden]");
  await ana.click("#drawer form .button.strong");
  await bo.until("both spaces", () => document.querySelectorAll(".space-pick").length === 2);
  assert.deepEqual((await visible(bo, ".space-name")).sort(), ["Garden", "Studio"]);
  await bo.click(".space-pick", "Garden");
  await bo.has(".card", "Sort the seeds");
  assert.deepEqual(await visible(bo, ".card h3"), ["Sort the seeds"]);
  // And out of it again.
  await ana.click(".person:nth-child(2) .button");
  await ana.click("label[for=person-space-garden]");
  await ana.click("#drawer form .button.strong");
  await bo.has(".toast", "não está mais aberto");
  await bo.has(".card", "Water the plants");

  // Somebody who changed accounts at the provider is told so, until an owner unlinks the old one.
  provider.renewed.add(BO);
  await bo.click("#leave"); await at(bo, "/enter");
  await bo.click("#account-go");
  await bo.click("a", BO);
  await bo.has("p", "já entrou com outra conta");
  assert.ok(await fits(bo));
  await ana.click(".person:nth-child(2) .button.danger", "Unlink account");
  await ana.has(".person:nth-child(2) .question", "Unlink the account of " + BO);
  assert.equal(await ana.run(() => document.activeElement.textContent), "Keep it");
  await ana.click(".person:nth-child(2) .button.danger");
  await ana.has(".toast", "Unlinked");
  assert.deepEqual(await visible(ana, ".person:nth-child(2) .button"), ["Change", "Remove"], "nothing to unlink any more");
  await bo.click(".after a"); await at(bo, "/enter");
  await bo.click("#account-go");
  await bo.click("a", BO);
  await bo.has(".card", "Water the plants");

  // The keyboard stops at the safe answer first.
  await ana.click(".person:nth-child(2) .button.danger", "Remove");
  assert.equal(await ana.run(() => document.activeElement.textContent), "Keep it");
  await ana.click(".person:nth-child(2) .button.danger");
  await ana.until("the list without them", () => document.querySelectorAll(".person").length === 1);
  await at(bo, "/enter");
  await ana.click(".person .button.danger", "Remove");
  await ana.click(".person .button.danger");
  await ana.has(".person .problem", "last owner");
  clean(ana); clean(bo);
  await ana.close(); await bo.close();
});
test("a card says \"you\" to whoever made it, and a name to the others", async () => {
  Object.assign(provider.names, { [ANA]: "Ana Souza", [BO]: "Bo Lima" });
  b.command(["people", "add", BO, "--space", "studio"]);
  const [ana, bo] = [await open(), await open({ language: "pt-BR", width: 390, height: 844, touch: true })];
  await enterAs(ana, ANA); await enterAs(bo, BO);
  await ana.click(".space-pick", "Studio");
  await ana.click("#new");
  await ana.type("#field-title", "Order the frames");
  await ana.key("Enter");
  await ana.click(".card-open", "Order the frames");
  await ana.click(".fold > summary", "About this card");
  await ana.has("#drawer .facts", "Created by");
  const facts = (p) => p.run(() => Object.fromEntries([...document.querySelectorAll("#drawer .facts dt")].map((x) => [x.textContent, x.nextElementSibling.textContent])));
  assert.equal((await facts(ana))["Created by"], "You");
  assert.ok(!("Updated by" in await facts(ana)), "nobody changed it yet");
  await bo.until("the card", () => [...document.querySelectorAll(".card")].some((c) => c.textContent.includes("Order the frames")));
  await bo.run(() => [...document.querySelectorAll(".card-open")].find((c) => c.textContent.includes("Order the frames")).click());
  await bo.click(".fold > summary", "Sobre este cartão");
  await bo.has("#drawer .facts", "Criado por");
  assert.equal((await facts(bo))["Criado por"], "Ana Souza · Dono");
  assert.ok(await fits(bo));
  await bo.type("#field-note", "Sem moldura dourada");
  await bo.click("#drawer form .button.strong");
  // Ana still has the card open, and reads who changed it without opening it again.
  await ana.has("#drawer .facts", "Updated by");
  assert.deepEqual([(await facts(ana))["Created by"], (await facts(ana))["Updated by"]], ["You", "Bo Lima · Guest"]);
  // What each one said, to each one. Only an owner takes out what others wrote.
  const talk = (p) => p.run(() => [...document.querySelectorAll(".talk .said li")].map((x) => [x.querySelector("strong").textContent, !!x.querySelector("button")]));
  await ana.click(".talk > summary");
  await ana.type("#field-comment", "In oak?");
  await ana.click(".talk form .button");
  await ana.has(".talk li", "In oak?");
  await bo.until("the comment", () => [...document.querySelectorAll(".card")].some((c) => c.textContent.includes("Order the frames") && c.querySelector(".talked")));
  await bo.run(() => [...document.querySelectorAll(".card-open")].find((c) => c.textContent.includes("Order the frames")).click());
  await bo.has(".talk li", "In oak?");
  await bo.type("#field-comment", "Carvalho claro");
  await bo.click(".talk form .button");
  await bo.has(".talk li", "Carvalho claro");
  await ana.has(".talk li", "Carvalho claro");
  assert.deepEqual([await talk(ana), await talk(bo)], [[["You", true], ["Bo Lima · Guest", true]], [["Ana Souza · Dono", false], ["Você", true]]]);
  await bo.click(".fold > summary", "Histórico");
  await bo.has(".fold .said li", "Criou o cartão.");
  assert.deepEqual(await bo.run(() => [...document.querySelectorAll(".fold:not(.talk) .said strong")].map((x) => x.textContent)), ["Você", "Ana Souza · Dono"]);
  await bo.click(".talk .said li button");
  await bo.click(".talk .said .button.danger");
  await bo.until("one comment", () => document.querySelectorAll(".talk .said li").length === 1);
  assert.ok(await fits(bo));
  // A card from before the accounts says nobody.
  await ana.key("Escape");
  await ana.click(".card-open", "Water the plants");
  await ana.click(".fold > summary", "About this card");
  await ana.has("#drawer .facts", "Created");
  assert.ok(!("Created by" in await facts(ana)));
  // Bo takes the name of the owner, and then the word for whoever is looking. What Bo did is still of a guest, in words, with the address.
  for (const name of ["Ana Souza", "You"]) {
    provider.names[BO] = name;
    const again = await open();
    await enterAs(again, BO); await again.close();
    await ana.go(b.url);
    await ana.click(".space-pick", "Studio");
    await ana.until("only this space", () => [...document.querySelectorAll(".card h3")].some((x) => x.textContent === "Order the frames") && ![...document.querySelectorAll(".card h3")].some((x) => x.textContent === "Pick the paper"));
    await ana.rest(); // a click on a card that is still on its way opens another one, or none
    await ana.click(".card-open", "Order the frames");
    await ana.until("the card", () => document.querySelector("#field-title")?.value === "Order the frames");
    await ana.has(".talk li", "In oak?"); // they come a little later, and push down what is under them
    await ana.click(".fold > summary", "About this card");
    await ana.has("#drawer .facts", "Updated by");
    assert.deepEqual([(await facts(ana))["Created by"], (await facts(ana))["Updated by"]], ["You", `${name} (bo) · Guest`]);
    await ana.click(".fold > summary", "History");
    await ana.has(".fold .said li", "Created the card.");
    assert.deepEqual(await ana.run(() => [...document.querySelectorAll(".fold:not(.talk) .said strong")].map((x) => x.textContent)), [`${name} (bo) · Guest`, "You"]);
    await ana.key("Escape");
  }
  // A name without a space, with a pile of accents, stays in its line of the list, also on a phone.
  provider.names[BO] = "B" + "\u030d\u0308\u0301".repeat(7) + "W".repeat(50);
  const again = await open();
  await enterAs(again, BO); await again.close();
  const phone = await open({ language: "pt-BR", width: 390, height: 844, touch: true });
  await enterAs(phone, ANA);
  await phone.click("#people");
  await phone.has(".person", "Nos cartões: B\u030d\u0308WWW");
  assert.ok(await fits(phone));
  assert.deepEqual(await phone.run(() => [...document.querySelectorAll(".person > *")].filter((x) => x.scrollWidth > x.clientWidth).map((x) => x.textContent)), []);
  clean(phone);
  await phone.close();
  delete provider.names[BO];
  clean(ana); clean(bo);
  await ana.close(); await bo.close();
  b.command(["people", "remove", BO]);
});
test("another name gets to the open pages by itself, and nothing that was begun there is lost", async () => {
  Object.assign(provider.names, { [ANA]: "Ana Souza", [BO]: "Bo Lima" });
  b.command(["people", "add", BO, "--space", "studio"]);
  const [ana, bo] = [await open(), await open({ language: "pt-BR", width: 390, height: 844, touch: true })];
  const renamed = async (who, name) => { provider.names[who] = name; const again = await open(); await enterAs(again, who); await again.close(); };
  const card = (p) => p.run(() => [...document.querySelectorAll(".card-open")].find((c) => c.textContent.includes("Hang the frames")).click());
  const there = (p) => p.until("the card", () => [...document.querySelectorAll(".card")].some((c) => c.textContent.includes("Hang the frames")));
  const who = (p, kind) => p.run((s) => [...document.querySelectorAll(s)].map((x) => x.textContent), kind);
  const TALK = ".talk .said strong", PAST = ".fold:not(.talk) .said strong";
  const says = (p, label, name) => p.until(label + ": " + name, ([label, name]) => [...document.querySelectorAll("#drawer .facts dt, .stored .facts dt")].find((x) => x.textContent === label)?.nextElementSibling.textContent === name, [label, name]);
  await enterAs(ana, ANA); await enterAs(bo, BO);
  await ana.click(".space-pick", "Studio");
  await ana.click("#new");
  await ana.type("#field-title", "Hang the frames");
  await ana.key("Enter");
  await there(bo);
  await card(bo);
  await bo.click(".talk > summary");
  await bo.type("#field-comment", "In oak");
  await bo.click(".talk form .button");
  await bo.has(".talk li", "In oak");
  await ana.until("the comment", () => [...document.querySelectorAll(".card")].some((c) => c.textContent.includes("Hang the frames") && c.querySelector(".talked")));
  await ana.click(".card-open", "Hang the frames");
  await ana.has(".talk li", "In oak");
  await ana.type("#field-comment", "Light oak");
  await ana.click(".talk form .button");
  await bo.has(".talk li", "Light oak");
  for (const [p, about, past] of [[ana, "About this card", "History"], [bo, "Sobre este cartão", "Histórico"]]) {
    await p.click(".fold > summary", about);
    await p.click(".fold > summary", past);
    await p.until("the history", (s) => document.querySelectorAll(s).length === 1, PAST);
    await p.run(() => { window.sameTab = true; });
  }
  await says(bo, "Criado por", "Ana Souza · Dono");
  // Bo is writing, and Ana was asked whether to delete a comment.
  await bo.type("#field-comment", "Not sent yet");
  await ana.click(".talk .said li button");
  await ana.has(".talk .question", "Delete this comment?");

  await renamed(ANA, "Ana Prado");
  await says(bo, "Criado por", "Ana Prado · Dono");
  await bo.until("the comment and the history", ([a, b]) => [a, b].every((s) => [...document.querySelectorAll(s)].some((x) => x.textContent === "Ana Prado · Dono")), [TALK, PAST]);
  assert.deepEqual([await who(bo, TALK), await who(bo, PAST)], [["Você", "Ana Prado · Dono"], ["Ana Prado · Dono"]]);
  assert.deepEqual(await bo.run(() => [document.querySelector("#field-comment").value, window.sameTab]), ["Not sent yet", true]);
  assert.ok(await fits(bo));

  await renamed(BO, "Bo Reis");
  await ana.until("the comment", (s) => document.querySelector(s).textContent === "Bo Reis (bo) · Guest", TALK);
  assert.deepEqual(await who(ana, ".talk .question"), ["Delete this comment? It cannot be undone."], "the question is still there");
  await ana.click(".talk .said .button", "Keep it");
  assert.deepEqual(await ana.run(() => [document.querySelector(".talk .said strong").textContent, document.querySelector(".talk .said button").getAttribute("aria-label"), window.sameTab]), ["Bo Reis (bo) · Guest", "Delete the comment by Bo Reis (bo) · Guest", true]);
  await ana.key("Escape");

  // In the archive too, where a card that was opened stays open.
  const id = await ana.run(async () => { const all = await (await fetch("/api/board?space=studio")).json(); return all.cards.find((x) => x.title === "Hang the frames").id; });
  const did = await bo.run(async (id) => { const send = (method, more, body) => fetch("/api/cards/" + id + more + "?space=studio", { method, headers: { "X-Boardlings": "1", "Content-Type": "application/json" }, body: JSON.stringify(body) }); return [(await send("PATCH", "", { column: "done" })).status, (await send("POST", "/archive", {})).status]; }, id);
  assert.deepEqual(did, [200, 200]);
  await ana.until("it is away", () => ![...document.querySelectorAll(".card h3")].some((x) => x.textContent === "Hang the frames"));
  await ana.rest();
  await ana.click(".stored-open");
  await ana.click(".stored summary", "Hang the frames");
  await says(ana, "Put away by", "Bo Reis (bo) · Guest");
  await renamed(BO, "Bo Dias");
  await says(ana, "Put away by", "Bo Dias (bo) · Guest");
  assert.ok(await ana.run(() => window.sameTab && document.querySelector(".stored details").open));
  await renamed(ANA, "Ana Souza");
  clean(ana); clean(bo);
  await ana.close(); await bo.close();
  delete provider.names[BO];
  b.command(["people", "remove", BO]);
});
test("a guest sees whose a card is, and what only the owners change is not there", async () => {
  // On this board Bo is the person of the garden, and somebody else is the one of the studio.
  const own = await signedBoard(provider, { fill: async (b) => {
    await fill(b);
    b.command(["people", "add", BO, "--space", "studio,garden"]);
    for (const [space, owner] of [["studio", "Cy Reis"], ["garden", "Bo"]]) {
      await b.ask("PATCH", "/api/rules?space=" + space, { owner, personTag: "needs-you" });
      await b.ask("POST", "/api/cards?space=" + space, { title: "Sign for the " + space, assignee: owner, tags: ["needs-you"], note: "Page 2" });
      const { id } = await b.ask("POST", "/api/cards?space=" + space, { title: "Ended in the " + space, column: "done" });
      await b.ask("POST", `/api/cards/${id}/comments?space=${space}`, { text: "It went well" });
      const old = await b.ask("POST", "/api/cards?space=" + space, { title: "Put away in the " + space, column: "done" });
      await b.ask("POST", `/api/cards/${old.id}/archive?space=${space}`);
    }
    // A program outside leaves an error, and has more to say than it may.
    const password = b.command(["door", "new", "shop", "--space", "studio", "--per-hour", "1"]);
    for (const want of [202, 429]) assert.equal((await fetch(b.url + "/door/errors", { method: "POST", headers: { Authorization: "Bearer " + password, "Content-Type": "application/json" }, body: '{"fingerprint":"pay","title":"The payment took too long"}' })).status, want);
  } });
  try {
    const bo = await browser.page({ anyCertificate: true, language: "pt-BR", width: 390, height: 844, touch: true });
    await bo.go(own.url);
    await enterAs(bo, BO);
    await bo.click(".space-pick", "Studio");
    const inside = (title, selector) => bo.run((title, selector) => { const c = [...document.querySelectorAll(".card")].find((c) => c.querySelector("h3").textContent.includes(title)); return selector ? [...c.querySelectorAll(selector)].map((e) => e.innerText.trim()) : c.classList.contains("movable"); }, title, selector);
    await bo.has(".card", "Sign for the studio");
    assert.deepEqual([await inside("Sign for the studio", "[data-reason=only-you]"), await inside("Sign for the studio", ".stamp"), await inside("Sign for the studio")], [["Só Cy Reis resolve"], [], false]);
    assert.equal((await inside("Water the plants", ".stamp")).length, 1);
    // The error is there with its door. That the door left something out is for the owners, and so are the doors.
    assert.equal((await inside("The payment took too long", ".from-door")).length, 1);
    assert.deepEqual([await visible(bo, "#bar"), await bo.run(() => document.documentElement.outerHTML.includes("ficou de fora"))], [[], false]);
    await bo.click(".card-open", "The payment took too long");
    await bo.click(".fold > summary", "Sobre este cartão");
    assert.equal(await bo.until("who made it", () => [...document.querySelectorAll("#drawer .facts dt")].find((x) => x.textContent === "Criado por")?.nextElementSibling.textContent), "Porta shop");
    await bo.key("Escape");
    await bo.until("it closes", () => !document.querySelector("#drawer[open]"));
    await bo.click(".space-pick", "Garden");
    await bo.has(".card", "Sign for the garden");
    assert.deepEqual([await inside("Sign for the garden", "[data-reason=only-you]"), (await inside("Sign for the garden", ".stamp")).length], [["Só você resolve"], 1], "this one is theirs");
    assert.deepEqual(await visible(bo, "#settings, #t3-open, #people, #resting"), []);
    assert.ok(await fits(bo));

    // The card of another person: it is read and commented, and not deleted. See above for whose comments.
    await bo.click(".space-pick", "Studio");
    await bo.click(".card-open", "Sign for the studio");
    await bo.has(".drawer", "Só Cy Reis resolve");
    assert.ok(!(await visible(bo, ".drawer button")).includes("Apagar"), String(await visible(bo, ".drawer button")));
    await bo.close();

    // The archive opens for a guest, card by card.
    const wide = await browser.page({ anyCertificate: true, language: "pt-BR" });
    await wide.go(own.url);
    await enterAs(wide, BO);
    await wide.click(".space-pick", "Studio");
    await wide.has("#column-done .card", "Ended in the studio");
    await wide.click("#column-done .stored-open");
    await wide.has(".stored", "Put away in the studio");
    const text = await visible(wide, "#drawer");
    assert.ok(!text.join().includes("garden") && !text.join().includes("Guardar tudo"), text.join());
    clean(wide);
    await wide.close();

    // An owner is told, and has the doors.
    const ana = await browser.page({ anyCertificate: true });
    await ana.go(own.url);
    await enterAs(ana, ANA);
    await ana.click(".space-pick", "Studio");
    await ana.has("#bar", "1 error from the door shop was left out");
    await ana.click("#settings");
    await ana.click(".drawer button", "See the doors");
    await ana.has(".doors li", "shop");
    // Of whom to invite, the list says what they may finish alone.
    await ana.key("Escape");
    await ana.click("#people");
    await ana.has(".person:nth-child(2) .reason", "Also finishes the cards that only one person settles in Garden");
    await ana.type("#person-email", "Cy.Reis@example.com");
    await ana.click("label[for=person-space-studio]");
    await ana.click("#drawer form .button.strong");
    await ana.has(".toast", "They can sign in now. Also finishes the cards that only one person settles in Studio");
    await ana.has(".person:nth-child(3) .reason", "in Studio");
    clean(ana);
    await ana.close();
  } finally { await own.close(); }
});
test("what is urgent goes by who is looking: the owner, the person of the space, and another guest", async () => {
  const DEE = "dee@example.com", you = YOU; // what needs the person, at the top of To do
  const own = await signedBoard(provider, { fill: async (b) => {
    b.command(["space", "new", "Studio"]);
    b.command(["people", "owner", ANA]);
    for (const guest of [BO, DEE]) b.command(["people", "add", guest, "--space", "studio"]);
    b.command(["space", "set", "studio", "--owner", "Dee", "--person-tag", "needs-dee", "--hide-tag", "size-*"]);
    b.command(["space", "set", "main", "--hide-tag", "of-the-main-one"]);
    const hers = { column: "next", assignee: "Dee", tags: ["needs-dee", "size-a4", "paper"] };
    for (const card of [{ title: "Sign", ...hers }, { title: "Sign, late", due: "2020-01-01", ...hers }, { title: "A reminder", tags: ["size-a4", "paper", "glue", "winter"] }, { title: "To come", due: "2099-01-01" }, { title: "Late", due: "2020-02-01" }])
      { await b.ask("POST", "/api/cards?space=studio", { column: "you", ...card }); await sleep(5); }
  } });
  try {
    for (const [email, order, why] of [
      [ANA, ["Sign, late", "Late", "To come", "Sign", "A reminder"], "Only you can settle this"],
      [DEE, ["Sign, late", "Late", "To come", "Sign", "A reminder"], "Only you can settle this"],
      [BO, ["Late", "To come", "Sign", "Sign, late", "A reminder"], "Only Dee can settle this"],
    ]) {
      const p = await browser.page({ anyCertificate: true });
      await p.go(own.url);
      await enterAs(p, email);
      if (email === ANA) await p.click(".space-pick", "Studio");
      await p.has(you, "A reminder");
      assert.deepEqual(await visible(p, you + " h3"), order, email);
      const inside = (title, selector) => p.run((title, selector) => [...[...document.querySelectorAll(".card")].find((c) => c.querySelector("h3").textContent === title).querySelectorAll(selector)].map((e) => e.innerText.trim().split("\n")[0]), title, selector);
      assert.deepEqual(await inside("Sign", "[data-reason=only-you]"), [why], email);
      // The tags that the space leaves out are left out for everybody, and the one of the person is already said.
      assert.deepEqual([await inside("Sign", ".tagged"), await inside("A reminder", ".tagged")], [["paper"], ["paper", "glue", "+1"]], email);
      if (email === BO) {
        assert.ok(!(await p.run(() => fetch("/api/board?space=all").then((r) => r.text()))).includes("of-the-main-one"));
        own.command(["space", "set", "studio", "--hide-tag", "glue"]);
        await p.until("the new list, on the open page", () => !document.querySelector("#columns").innerText.includes("glue"));
        assert.deepEqual(await inside("A reminder", ".tagged"), ["size-a4", "paper", "+1"]);
      }
      clean(p);
      await p.close();
    }
  } finally { await own.close(); }
});
test("whoever is not on the list is told so, and may use another account", async () => {
  const p = await open({ width: 390, height: 844 });
  await p.click("#account-go");
  await p.click("a", "dee@example.com");
  await p.has("p", "not on the list");
  assert.ok(await fits(p));
  await p.click(".after a");
  await at(p, "/enter");
  provider.asked.length = 0;
  await p.click("#account-go");
  await p.has("h1", "Choose an account");
  assert.equal(provider.asked[0].prompt, "select_account");
  await p.click("a", ANA);
  await p.has("#me", ANA);
  clean(p);
  await p.close();
});
test("signs out of every device, and the open board on the other one closes", async () => {
  const [one, two] = [await open(), await open()];
  await enterAs(one, ANA); await enterAs(two, ANA);
  await one.click("#leave-all");
  await at(one, "/enter"); await at(two, "/enter");
  await one.close(); await two.close();
});
test("a provider that does not answer is said on the page, and whoever is in goes on", async () => {
  const [inside, outside] = [await open(), await open()];
  await enterAs(inside, ANA);
  await b.stop(); await b.start(); // it forgets what the provider said
  provider.up = false;
  await outside.go(b.url);
  await outside.click("#account-go");
  await outside.has("#account-problem", "not answering");
  await inside.go(b.url);
  await inside.has("#me", ANA);
  provider.up = true;
  b.front.full = true;
  await outside.click("#account-go");
  await outside.has("#account-problem", "Too many people");
  b.front.full = false;
  await inside.close(); await outside.close();
});
test("the spare key waits behind the account", async () => {
  const spare = await signedBoard(provider, { spareKey: true, fill });
  try {
    const p = await browser.page({ anyCertificate: true });
    await p.go(spare.url);
    assert.deepEqual(await visible(p, "#key"), []);
    await p.click("#use-key");
    assert.equal(await p.run(() => document.activeElement.id), "key");
    await p.type("#key", await spare.key());
    await p.key("Enter");
    await p.until("the board", () => document.querySelector(".column"));
    assert.deepEqual([await visible(p, "#me"), (await visible(p, "#people")).length], [[], 1], "nobody by name, with the rights of an owner");
    clean(p);
    await p.close();
  } finally { await spare.close(); }
});
