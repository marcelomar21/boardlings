// Start here: ties the server, the board and the panel together, and carries out what the person asks.
import { Source, RequestError, cardIn, inTheSpace } from "/data.js";
import { S, current, here, guest, showPick, mount, render, opening, say, hush, toast, setStale, show, isPhone, seen, cardEl, cardCharacter, cardOwner, agentSpot, comesFrom, startedNow, lane, columnName, missingNames, works, letGo } from "/board.js";
import { mountPanel, openCard, openNew, openT3, openSettings, openFinish, openArchive, openResting, refresh, explain } from "/panel.js";
import { author } from "/talk.js";
import { forgetText } from "/form.js";
import { counts } from "/machines.js";
import { mountPeople } from "/people.js";
import { t } from "/strings.js";
import { h, byId, memory } from "/util.js";
import * as gestures from "/choreography.js";
import { toggle as toggleTheme } from "/theme.js";

const source = new Source();
let listening = false;

async function leave(everywhere) {
  try { await source.ask("POST", "/api/leave", everywhere ? { everywhere } : {}); }
  catch (error) {
    // 401 may mean that we were already out. Look before saying so.
    const out = error.status === 401 && await source.ask("GET", "/api/board").then(() => false, (e) => e.status === 401);
    if (!out) return toast(t("signOutFailed"), { bad: true });
  }
  source.stop();
  forgetText(); // whoever uses this browser next does not get to read it
  // Whoever comes next may have another account, and the provider would go on with this one without asking.
  location.replace(S.signIn ? "/enter#other" : "/enter");
}

// ---------- reading ----------
function apply(board) {
  late.length = 0; // it is all in here
  for (const key of [...leaving.keys()]) settled(key);
  const before = [...S.cards.values()];
  S.cards = new Map((board.cards || []).map((card) => [card.id, card]));
  hush(before.filter((card) => !S.cards.has(card.id)).map((card) => card.title));
  S.agents = new Map((board.agents || []).map((agent) => [agent.id, agent]));
  S.spaces = board.spaces || [];
  S.me = board.me || null;
  S.signIn = !!board.signIn;
  S.rules = board.rules || {};
  S.left = board.leftOut || {};
  S.stored++;
  const wanted = S.loaded ? S.space : memory.get("space"), there = S.spaces.some((x) => x.id === wanted);
  if (S.loaded && wanted !== null && !there) toast(t(guest() ? "spaceClosed" : "spaceGone"));
  S.space = there ? wanted : guest() ? S.spaces[0]?.id ?? null : null;
  S.locked = !!board.locked;
  if (board.t3 || guest()) S.t3 = board.t3 || { state: "not_found", origin: null, since: null, threads: 0, message: null };
  S.skew = (Date.parse(board.now) || Date.now()) - Date.now();
  S.loaded = true;
}
async function load() {
  try {
    const first = !S.loaded;
    apply(await source.load());
    S.stale = false;
    render(); refresh(true);
    if (first) showPick();
    if (first && isPhone() && count("working")) show("working"); // where the work is, and whoever stopped to ask
    beat();
    if (!listening) { listening = true; source.listen({ change: receive, reload: load, status }); if (document.hidden) source.hidden(true); }
  } catch (error) { failed(error); }
}
const count = (id) => [...S.cards.values()].filter((card) => lane(card) === id && here(card) && counts(card)).length;
/** The last 24 hours. Only a board that does not keep them answers 404, and only then the page says that there is no record:
 *  when the answer does not come, what was there stays, and the page asks again soon. */
let beating = 0;
async function beat() {
  const turn = ++beating, space = current();
  let hours;
  try { hours = (await source.ask("GET", inTheSpace("/api/pulse", space ?? "all"))).hours ?? null; }
  catch (error) { hours = error.status === 404 ? null : S.pulse ?? false; beatSoon(20000); }
  if (turn !== beating) return; // another space was asked for meanwhile
  S.pulse = hours;
  render();
}
let soon = null;
/** Something was shipped: the numbers of this hour changed. */
const beatSoon = (ms = 1500) => { clearTimeout(soon); soon = setTimeout(beat, ms); };
function failed(error) {
  if (error.status === 401) return status("locked");
  if (!(error instanceof RequestError)) console.error(error);
  if (S.loaded) return setStale(true);
  status("error");
  const retry = h("button", { type: "button", class: "button strong", text: t("retry"), on: { click: () => { status("starting"); opening(); load(); } } });
  byId("columns").replaceChildren(h("div", { class: "failed", role: "alert" }, h("h2", { text: t("openFailed") }), h("p", { text: explain(error) }), retry));
  retry.focus();
}
function status(line) {
  if (line === "locked") return location.replace("/enter");
  const before = S.line;
  S.line = line;
  render();
  if (line === "retry" && before === "live") say(t("sayLost"));
  if (line === "live" && before === "retry") say(t("sayBack"));
}

// ---------- events ----------
const runs = new Map(); // the gesture each card is in: a newer one takes its place
/** Plays the gestures of one card. Meanwhile a newer fact about it shows at once, and one that moves it starts a gesture of its own. */
async function gesture(id, steps) {
  const run = {};
  runs.set(id, run);
  try { for (const step of steps) { const el = cardEl(id); if (!el || runs.get(id) !== run) break; await step(el); } }
  catch (error) { console.error(error); }
  if (runs.get(id) !== run) return; // the newer one ends it
  const el = cardEl(id), card = S.cards.get(id);
  // Nobody is on it any more: the piece goes home at the end, not in the middle of the trip. Home is its place in the crew, when that is in sight.
  if (el && el.hasAttribute("data-bl-worker") && !(card && card.agent && card.column !== "done" && card.column !== "next")) await gestures.leave(el, undefined, { home: S.agents.has(cardOwner(id)) ? agentSpot(cardOwner(id)) : null }).catch(console.error);
  if (runs.get(id) !== run) return;
  runs.delete(id);
  S.acting.delete(id);
  render();
}
/** A card in the middle of a gesture has somewhere newer to go: the gesture ends where it is, and a piece that has no more to do on
 *  the card goes home by itself while the card travels. */
function interrupt(card) {
  const el = cardEl(card.id), owner = cardOwner(card.id);
  if (!el) return;
  const stays = card.agent && card.agent.id === owner && ["you", "working", "waiting"].includes(card.column);
  if (owner && !stays && el.hasAttribute("data-bl-worker")) {
    S.homing.add(owner);
    gestures.sendHome(el, undefined, S.agents.has(owner) ? agentSpot(owner) : null).catch(console.error).then(() => { S.homing.delete(owner); render(); });
  }
  gestures.halt(el);
}
const STAGGER = 90; // between two cards that leave together, so each trip can be told from the next
/** Shows cards in their new state. What moves on screen is only what changed in the data. Each card leaves from where it is: all the
 *  places are read before any card moves, the page is drawn once, and cards that go together leave one after the other.
 *  `quiet`: somebody else says in one sentence what happened to all of them. */
function showAll(items, quiet = false) {
  const calm = !gestures.still(), plans = [];
  for (let { card, type, dropped } of items) {
    const old = S.cards.get(card.id);
    if (old && old.version > card.version) continue;
    settled("card " + card.id);
    const rested = old?.column === "resting"; // it was in the drawer, so it comes out from there, and nobody sent it back
    if (rested && type === "sent_back") type = "moved";
    // A trip is from one lane to another. Inside a lane a card only changes what it says, and maybe its place in the line.
    const to = lane(card), moved = !!old && lane(old) !== to;
    const arrives = card.column === "working" && !!card.agent && !(old && old.agent && old.agent.id === card.agent.id);
    if (arrives) startedNow(card);
    // A card in the middle of a gesture shows a newer fact at once, and only goes on another trip when that fact moves it.
    const busy = S.acting.has(card.id), acts = calm && (!old || moved || type === "sent_back" || arrives);
    const from = acts && moved ? dropped || (rested ? seen(byId("resting")) : comesFrom(card.id, lane(old))) : null;
    plans.push({ card, type, dropped, old, to, moved, arrives, busy, acts, from });
  }
  for (const { card, busy, acts } of plans) if (busy && acts) interrupt(card);
  for (const { card, acts } of plans) { if (acts) S.acting.add(card.id); S.cards.set(card.id, card); }
  // There a date or a rule changes the order too, and elsewhere who works.
  S.glide = calm && plans.some(({ card, old, moved, busy, acts }) => (acts || !busy) && (!old || moved || card.column === "you" || old.column !== card.column || old.stays || old.agent?.state !== card.agent?.state));
  render();
  S.glide = false;
  for (const plan of plans) if (plan.acts) { const el = cardEl(plan.card.id); plan.spot = seen(el) || (el && plan.moved && plan.from && !plan.from.edge ? comesFrom(plan.card.id, plan.to) : null); } // all of them, before the first one is taken out of the flow
  let turn = 0;
  for (const { card, type, dropped, old, to, moved, arrives, acts, from, spot } of plans) {
    if (acts) {
      const piece = cardCharacter(card.id), steps = [];
      if (spot) {
        // Whoever takes a card from the line comes for it from its place in the crew, which keeps its order while the piece is out.
        const home = arrives && moved && from && !dropped && S.agents.has(card.agent.id) ? agentSpot(card.agent.id) : null;
        const after = moved && from ? Math.min(turn++, 10) * STAGGER : 0;
        if (moved && cardEl(card.id).dataset.blOutcome) gestures.clearMark(cardEl(card.id));
        if (moved && from) steps.push((el) => gestures.carry(el, from, spot, piece, { home, after, emerge: !!from.edge, sink: !!spot.edge }));
        if (!old || moved) steps.push((el) => gestures.settle(el, piece));
        if (moved && to === "done") steps.push((el) => gestures.complete(el)); // the seal is the approval
        else if (moved && to === "ready") steps.push((el) => gestures.cheer(el));
        else if (type === "sent_back") steps.push((el) => gestures.sendBack(el));
        if (arrives && !(moved && from)) steps.push((el) => gestures.workOn(el, piece));
      }
      gesture(card.id, steps);
    }
    if (!here(card)) continue; // the number next to its space says enough
    if (to === "done" && (!old || moved)) beatSoon();
    const words = { title: card.title, column: columnName(to) };
    if (quiet || type === "commented") continue;
    if (!old) say(t(type === "unarchived" ? "sayBrought" : "sayCreated", words));
    else if (type === "sent_back") say(t("saySentBack", words));
    else if (moved) say(t(to === "done" ? "sayDone" : "sayMoved", words));
    else if (card.column === "you" && old.column !== "you") say(t("sayNeeds", words)); // it stays in its lane, and now it calls
  }
}
/** Shows one card in its new state. */
const place = (card, type, dropped) => showAll([{ card, type, dropped }]);
/** The same for what the person did here: the card does not wait to go to its new place. */
function mine(card, type, dropped) { S.own = card.id; try { place(card, type, dropped); } finally { S.own = null; } }
const late = []; // what would change the place of a card while one is pressed, in the order it came
function moves({ type, card, id = card?.id }) {
  if (late.some((x) => (x.card?.id ?? x.id) === id)) return true;
  const old = S.cards.get(id);
  return type === "archived" || type === "removed" || (!!card && (!old || lane(card) !== lane(old)));
}
const LINGER = 6000; // an agent that stops and goes on within this time does not make the cards dance
const leaving = new Map(); // the news of who stopped, by card and by agent, until that time is over
const settled = (key) => { clearTimeout(leaving.get(key)?.timer); leaving.delete(key); };
const go = (key) => { const { event } = leaving.get(key); settled(key); receive({ ...event, over: true }); };
function linger(key, event) {
  const wait = leaving.get(key);
  if (wait) wait.event = event; // the time counts from when it stopped, whatever else is new
  else leaving.set(key, { event, timer: setTimeout(go, LINGER, key) });
}
/** Whose agent stopped says so at once, but keeps its place for a moment. Not when it needs the person, is done or cannot be reached. */
function cardStays({ card, type, over }) {
  const old = S.cards.get(card.id);
  if (over || !old || old.column !== "working" || old.version > card.version || !works(old, old.agent?.state)) return false;
  if (card.lostSince || ["you", "done"].includes(card.column) || (card.column === "working" && card.agent?.state === "working")) return false;
  linger("card " + card.id, { type: type === "commented" ? "moved" : type, card });
  S.cards.set(card.id, { ...card, column: "working", agent: card.agent || { ...old.agent, state: "idle" }, stays: card });
  render();
  return true;
}
/** The card as the server has it. The one on the page may still be keeping its place, and nothing that the person does starts from there. */
const actual = (id) => { const card = S.cards.get(id); return card?.stays || card; };
/** The same in the list of agents. Without `agent`, it is not there any more. */
function agentStays({ agent, id = agent.id, type, over }) {
  const old = S.agents.get(id);
  if (over || !old || !works(old, old.state) || agent?.state === "working" || (!agent && !S.cards.has(old.card))) return false;
  linger("agent " + id, { type, ...(agent ? { agent } : { id }) });
  S.agents.set(id, { ...(agent || { ...old, state: "idle" }), stays: true });
  return true;
}
function receive(event) {
  if (event.type === "reset") return load();
  if (S.pressed && moves(event)) return void late.push(event);
  if (event.over && event.card && !S.cards.has(event.card.id)) return; // it left meanwhile
  const gone = event.id ?? (event.card || event.agent || {}).id;
  if (["archived", "unarchived", "removed"].includes(event.type)) S.stored++;
  if (event.type === "archived") { const card = S.cards.get(gone); if (card) { settled("card " + gone); S.away.add(gone); S.cards.delete(gone); if (here(card)) say(t("sayArchived", { title: card.title })); render(); } }
  else if (event.type === "removed") { const card = S.cards.get(gone); settled("card " + gone); if (S.cards.delete(gone)) { if (here(card)) say(t("sayRemoved")); render(); } }
  else if (event.type === "agent_gone") { if (!agentStays(event)) { settled("agent " + gone); S.agents.delete(gone); } render(); }
  else {
    if (event.agent && !agentStays(event)) { settled("agent " + event.agent.id); S.agents.set(event.agent.id, event.agent); }
    if (event.t3) S.t3 = event.t3;
    if (event.leftOut) {
      const known = (S.left[event.space] || []).map((x) => x.door), more = event.leftOut.find((x) => !known.includes(x.door));
      S.left[event.space] = event.leftOut;
      if (more && here(event)) say(t("sayLeft", { name: more.door }));
    }
    // An agent is in one place at a time: on another card, it does not come back to the one it left.
    const who = event.card?.agent?.id;
    if (who) for (const [key, { event: { card } }] of [...leaving]) if (card && card.id !== event.card.id && S.cards.get(card.id)?.agent?.id === who) go(key);
    if (event.card) { if (!cardStays(event)) place(event.card, event.type); } else render();
    if (event.comment && event.card && here(event.card) && event.comment.who.kind !== "you") say(t("sayComment", { name: author(event.comment.who), title: event.card.title }));
  }
  refresh();
}

// ---------- what the person does ----------
const path = ({ own, space }, more = "") => inTheSpace("/api/cards/" + encodeURIComponent(own) + more, space);
/** It is done, with a way back to where it was. */
const told = (card) => toast(t("completed", { title: card.title.slice(0, 60) }), { action: { name: t("undo"), run: () => actions.move(card.id, card.column) } });
const actions = {
  late() { for (const event of late.splice(0)) receive(event); },
  open: openCard, t3: openT3, archived: openArchive, resting: openResting, reload: load,
  /** `null` shows every space. */
  space(id) { S.space = id; memory.set("space", id ?? "all"); S.pulse = undefined; render(); showPick(); beat(); },
  async create({ space, ...values }) {
    const card = cardIn(await source.ask("POST", inTheSpace("/api/cards", space), clean(values)), space);
    memory.set("last-space", space);
    place(card, "created");
    return card;
  },
  async edit(id, changes, version) {
    const card = S.cards.get(id);
    if (!card) throw new RequestError(404);
    try { const now = cardIn(await source.ask("PATCH", path(card), { ...changes, version }), card.space); mine(now, "edited"); return now; }
    catch (error) { if (error.status === 409 || error.status === 404) await load(); throw error; }
  },
  async remove(id) { const card = S.cards.get(id); if (card) await source.ask("DELETE", path(card)); S.cards.delete(id); render(); },
  /** Where the space asks what shows that a card is done, the page asks before it moves anything. */
  async move(id, column, dropped) {
    const card = actual(id);
    if (!card || lane(S.cards.get(id)) === column) return false;
    // From Ready to Shipped is the approval, and a conversation takes that too. Nothing else is dropped into Ready, or moves a conversation.
    if (column === "done" && card.column === "done") return actions.approve([id], dropped);
    if (refuses(card, column)) { toast(t(refuses(card, column))); return false; }
    if (card.column === column) { mine(card, "moved", dropped); return true; } // it was about to go there by itself
    if (column === "done" && S.rules[card.space]?.proof && card.source !== "demo") { openFinish(id); return false; }
    try { return await actions.put(id, column, { dropped }); }
    catch (error) {
      if (error.code === "needs_proof") { await load(); openFinish(id); } // the rule is newer than this page
      else toast(explain(error), { bad: true });
      return false;
    }
  },
  /** `false`: somebody finished it first, and nothing was sent. */
  async finish(id, proof) {
    const card = actual(id);
    if (!card) throw new RequestError(404);
    if (card.column === "done") return false;
    await actions.put(id, "done", { proof });
    told(card);
    return true;
  },
  /** Shows at once, and goes back if the server refuses. */
  async put(id, column, { dropped, proof }) {
    const card = actual(id);
    const at = column === "done" ? new Date(Date.now() + S.skew).toISOString() : null; // whoever finishes a card by hand has seen it: it is shipped at once
    const guess = { ...card, why: undefined, missing: undefined, waitingFor: undefined, ready: undefined, proof, column, doneAt: at, approvedAt: at ?? undefined };
    mine(guess, "moved", dropped);
    try {
      const now = cardIn(await source.ask("PATCH", path(card), { column, version: card.version, ...(proof && { proof }) }), card.space);
      place(now, "moved");
      if (now.missing && column === "next") toast(t("draftNeeds", { what: missingNames(now) }));
      return true;
    }
    catch (error) {
      if (S.cards.get(id) === guess) place(card, "moved");
      if (error.status === 401) status("locked");
      if (error.status === 409 || error.status === 404) load();
      throw error;
    }
  },
  /** Says that the person saw what is ready, one card or all of them: they go to Shipped at once, and come back if the server refuses.
   *  One notice says it for all of them, and has the way back: the keyboard goes there, and from there to the head of Ready. */
  async approve(ids, dropped) {
    const cards = ids.map(actual).filter((card) => card && card.ready && card.column === "done");
    if (!cards.length) return false;
    const n = cards.length, sent = pass(cards, false, dropped);
    const note = toast(t("approved", { n }), { focus: !dropped, back: () => byId("head-ready"), action: { name: t("undo"), run: async () => {
      byId("head-ready").focus({ preventScroll: true });
      if (await sent && await pass(cards.map((card) => S.cards.get(card.id)).filter(Boolean), true)) toast(t("approvedBack", { n }));
    } } });
    if (!(await sent)) {
      const had = note.contains(document.activeElement);
      note.remove();
      // The keyboard goes back to what was pressed.
      if (had) ((n > 1 ? document.querySelector(".approve-all:not([hidden])") : cardEl(cards[0].id)?.querySelector('[data-part="approve"]')) || byId("head-ready")).focus({ preventScroll: true });
    }
    return sent;
  },
  async toggleDone(id) {
    const card = actual(id);
    if (!card) return;
    const done = card.column !== "done";
    if (await actions.move(id, done ? "done" : "next") && done) told(card);
  },
  async comments(card) { return (await source.ask("GET", path(card, "/comments"))).comments; },
  async history(card) { return (await source.ask("GET", path(card, "/history"))).history; },
  comment(card, text) { return source.ask("POST", path(card, "/comments"), { text }); },
  uncomment(card, n) { return source.ask("DELETE", path(card, "/comments/" + n)); },
  async archive(id) {
    const card = S.cards.get(id);
    if (!card) return;
    await source.ask("POST", path(card, "/archive"));
    receive({ type: "archived", id });
    toast(t("archivedNow"), { action: { name: t("undo"), run: () => actions.back(card).catch((error) => toast(explain(error), { bad: true })) } });
  },
  async back(card) {
    const now = cardIn(await source.ask("DELETE", path(card, "/archive")), card.space);
    S.away.delete(card.id);
    place(now, "unarchived");
    if (!cardEl(card.id)) { S.more.done = Infinity; render(); } // finished before the last ones, and the person wants to see it
    toast(t("broughtBack"));
  },
  async read(space, search, after) {
    const page = await source.ask("GET", inTheSpace("/api/archive", space) + "&after=" + after + "&search=" + encodeURIComponent(search));
    return { ...page, cards: page.cards.map((card) => cardIn(card, space)) };
  },
  async all(space) { const { archived } = await source.ask("POST", inTheSpace("/api/archive", space)); await load(); toast(t("archivedMany", { n: archived })); },
  async drop(card) { await source.ask("DELETE", path(card)); },
  async changeRules(space, changes) { S.rules[space] = await source.ask("PATCH", inTheSpace("/api/rules", space), changes); render(); },
  doors: (space) => ({
    list: async () => (await source.ask("GET", inTheSpace("/api/doors", space))).doors,
    make: (values) => source.ask("POST", inTheSpace("/api/doors", space), values),
    revoke: (name) => source.ask("DELETE", inTheSpace("/api/doors/" + encodeURIComponent(name), space)),
  }),
  /** The person read what a door left out. */
  async sawLeft(space, name) {
    try { await source.ask("DELETE", inTheSpace("/api/doors/" + encodeURIComponent(name) + "/left-out", space)); S.left[space] = (S.left[space] || []).filter((x) => x.door !== name); render(); }
    catch (error) { toast(explain(error), { bad: true }); }
  },
  async demo(on) { try { await source.ask("POST", inTheSpace("/api/demo", current()), { on }); await load(); byId("board").focus(); } catch (error) { toast(explain(error), { bad: true }); } },
  /** `replace`: the person knows that this ends the connection there is. */
  async t3Find(origin, replace) {
    const before = S.t3, answer = await source.ask("POST", "/api/t3/find", origin ? { origin, ...(replace && { replace }) } : {});
    if (S.t3 === before) S.t3 = answer; // an event that came meanwhile is newer than this answer
    render();
  },
  async t3Projects() { return source.ask("GET", "/api/t3/projects"); },
  async t3Send(id, space) { return source.ask("POST", "/api/t3/projects", { id, space }); },
  async t3Leave(id) { return source.ask("POST", "/api/t3/projects", { id, left: true }); },
  async t3LeaveOut(values) { return source.ask("POST", "/api/t3/leave-out", values); },
  async t3Connect() { return source.ask("POST", "/api/t3/connect"); },
  async t3Disconnect() { const answer = await source.ask("POST", "/api/t3/disconnect"); await load(); return answer; },
};
const clean = (values) => Object.fromEntries(Object.entries(values).filter(([, value]) => value != null && value !== ""));
/** Approves `cards`, or with `back` takes the approval away. The page shows it first. One request for all of them, whatever their spaces, so they have
 *  one moment. */
async function pass(cards, back, dropped) {
  const live = cards.filter((card) => S.cards.has(card.id)), at = new Date(Date.now() + S.skew).toISOString(); // the others left meanwhile
  const before = new Map(live.map((card) => [card.id, S.cards.get(card.id)]));
  const guess = new Map(live.map((card) => [card.id, { ...card, ready: back || undefined, approvedAt: back ? undefined : at }]));
  for (const { id } of live) { if (back) S.sent.delete(id); else S.sent.set(id, at); }
  S.own = live.length === 1 ? live[0].id : null;
  try { showAll([...guess.values()].map((card) => ({ card, type: "moved", dropped: live.length === 1 ? dropped : undefined })), true); } finally { S.own = null; }
  try {
    const answer = await source.ask(back ? "DELETE" : "POST", inTheSpace("/api/approve", "all"), { ids: live.map((card) => card.id) });
    showAll((answer?.cards || []).map((card) => ({ card: cardIn(card, card.space), type: "moved" })), true);
    beatSoon();
    return true;
  } catch (error) {
    if (!back) for (const { id } of live) S.sent.delete(id);
    showAll([...before].filter(([id, card]) => card && S.cards.get(id) === guess.get(id)).map(([, card]) => ({ card, type: "moved" })), true);
    if (error.status === 401) status("locked");
    else if (error.status === 409) load();
    toast(explain(error), { bad: true });
    return false;
  }
}
/** Why a card cannot be dropped into a lane, as the name of a sentence, or null when it can. */
function refuses(card, column) {
  if (column === "done" && card.column === "done" && card.ready) return null; // the approval
  if (column === "ready") return "readyRefuses";
  return card.readOnly ? "mirrorRefuses" : null;
}

// ---------- dragging with a mouse; the keyboard and touch use the Column field ----------
function dragging() {
  let d = null;
  const columns = byId("columns");
  columns.addEventListener("dragstart", (event) => event.preventDefault());
  columns.addEventListener("pointerdown", (event) => {
    const card = event.target.closest(".card.movable");
    if (event.button !== 0 || event.pointerType !== "mouse" || !card || event.target.closest(".chip")) return;
    const r = card.getBoundingClientRect();
    d = { card, x: event.clientX, y: event.clientY, left: r.left, top: r.top, width: r.width, copy: null, over: null, no: null, why: h("p", { class: "refusal", hidden: true }) };
  });
  addEventListener("pointermove", (event) => {
    if (!d) return;
    if (!d.copy) {
      if (Math.hypot(event.clientX - d.x, event.clientY - d.y) < 6) return;
      d.copy = d.card.cloneNode(true);
      d.copy.classList.add("copy");
      Object.assign(d.copy.style, { left: d.left + "px", top: d.top + "px", width: d.width + "px" });
      byId("stage").append(d.copy, d.why);
      document.body.classList.add("dragging");
      d.card.classList.add("lifted");
    }
    d.copy.style.transform = `translate(${event.clientX - d.x}px, ${event.clientY - d.y}px)`;
    // Where it cannot be dropped, the pointer says no and a few words next to it say why.
    const under = document.elementFromPoint(event.clientX, event.clientY)?.closest(".column") || null, card = actual(d.card.dataset.id);
    const to = under?.dataset.column, away = !!under && !!card && to !== d.card.dataset.column, no = (away && refuses(card, to)) || null, over = away && !no ? under : null;
    if (over !== d.over) { d.over?.classList.remove("target"); over?.classList.add("target"); d.over = over; }
    if (no !== d.no) { d.no = no; d.why.hidden = !no; d.why.textContent = no ? t(no) : ""; document.body.classList.toggle("refused", !!no); }
    Object.assign(d.why.style, { left: Math.min(event.clientX + 14, innerWidth - 250) + "px", top: event.clientY + 18 + "px" });
  });
  const end = (drop) => {
    if (!d) return;
    const { card, copy, over, no, why } = d, spot = copy && copy.getBoundingClientRect();
    d = null;
    if (!copy) return;
    letGo();
    copy.remove(); why.remove(); card.classList.remove("lifted"); over?.classList.remove("target"); document.body.classList.remove("dragging", "refused");
    if (drop && no) toast(t(no));
    addEventListener("click", swallow, true); setTimeout(() => removeEventListener("click", swallow, true), 0);
    if (drop && over) actions.move(card.dataset.id, over.dataset.column, spot);
  };
  const swallow = (event) => { event.stopPropagation(); event.preventDefault(); };
  addEventListener("pointerup", () => end(true));
  addEventListener("pointercancel", () => end(false));
  addEventListener("keydown", (event) => { if (event.key === "Escape") end(false); });
}

mount(actions);
mountPanel(actions);
dragging();
byId("new").addEventListener("click", openNew);
byId("t3-open").addEventListener("click", openT3);
byId("settings").addEventListener("click", openSettings);
byId("leave").addEventListener("click", () => leave(false));
byId("leave-all").addEventListener("click", () => leave(true));
mountPeople((method, path, body) => source.ask(method, path, body));
byId("theme").addEventListener("click", (event) => toggleTheme(event.currentTarget));
addEventListener("online", () => source.hurry());
setInterval(() => { if (!document.hidden && S.loaded) beat(); }, 300000);
document.addEventListener("visibilitychange", () => source.hidden(document.hidden));
render();
load();
