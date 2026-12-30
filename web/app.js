// Start here: ties the server, the board and the panel together, and carries out what the person asks.
import { Source, RequestError, cardIn, inTheSpace } from "/data.js";
import { S, current, here, guest, showPick, mount, render, say, hush, toast, setStale, show, isPhone, seen, cardEl, cardCharacter, columnName, missingNames, works, letGo } from "/board.js";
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
    if (first && isPhone() && (S.spaces.some((x) => x.demo && here({ space: x.id })) || !count("you")) && count("working")) show("working");
    if (!listening) { listening = true; source.listen({ change: receive, reload: load, status }); if (document.hidden) source.hidden(true); }
  } catch (error) { failed(error); }
}
const count = (column) => [...S.cards.values()].filter((card) => card.column === column && here(card) && counts(card)).length;
function failed(error) {
  if (error.status === 401) return status("locked");
  if (!(error instanceof RequestError)) console.error(error);
  if (S.loaded) return setStale(true);
  status("error");
  const retry = h("button", { type: "button", class: "button strong", text: t("retry"), on: { click: () => { status("starting"); byId("columns").replaceChildren(h("p", { class: "quiet", text: t("loading") })); load(); } } });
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
/** Plays the gestures of one card. Meanwhile a newer fact about it shows at once, without a second gesture on top. */
async function gesture(id, steps) {
  try { for (const step of steps) { const el = cardEl(id); if (!el) break; await step(el); } }
  catch (error) { console.error(error); }
  finally {
    const el = cardEl(id), card = S.cards.get(id);
    // Nobody is on it any more: the piece is picked up at the end, not in the middle of the trip.
    if (el && el.hasAttribute("data-bl-worker") && !(card && card.agent && card.column !== "done" && card.column !== "next")) await gestures.leave(el);
    S.acting.delete(id);
    render();
  }
}
/** Shows one card in its new state. What moves on screen is only what changed in the data. */
function place(card, type, dropped) {
  const old = S.cards.get(card.id);
  if (old && old.version > card.version) return;
  settled("card " + card.id);
  const rested = old?.column === "resting"; // it was in the drawer, so it comes out from there, and nobody sent it back
  if (rested && type === "sent_back") type = "moved";
  const from = old && (dropped || seen(rested ? byId("resting") : cardEl(card.id))), moved = !!old && old.column !== card.column;
  const arrives = card.column === "working" && card.agent && !(old && old.agent && old.agent.id === card.agent.id);
  const free = !gestures.still() && !S.acting.has(card.id), acts = free && (!old || moved || type === "sent_back" || arrives);
  if (acts) S.acting.add(card.id);
  S.glide = free && (!old || moved || card.column === "you" || old.stays || old.agent?.state !== card.agent?.state); // there a date or a rule changes the order too, and elsewhere who works
  S.cards.set(card.id, card);
  render();
  S.glide = false;
  if (acts) {
    const el = cardEl(card.id), to = seen(el), piece = cardCharacter(card.id), steps = [];
    if (to) {
      if (moved && el.dataset.blOutcome) gestures.clearMark(el);
      if (moved && from) steps.push((el) => gestures.carry(el, from, to, piece));
      if (!old || moved) steps.push((el) => gestures.settle(el, piece));
      if (moved && card.column === "done") steps.push((el) => gestures.complete(el));
      else if (type === "sent_back") steps.push((el) => gestures.sendBack(el));
      if (arrives && !(moved && from)) steps.push((el) => gestures.workOn(el, piece));
    }
    gesture(card.id, steps);
  }
  if (!here(card)) return; // the number next to its space says enough
  const words = { title: card.title, column: columnName(card.column) };
  if (type === "commented") return;
  if (!old) say(t(type === "unarchived" ? "sayBrought" : "sayCreated", words));
  else if (type === "sent_back") say(t("saySentBack", words));
  else if (moved) say(t(card.column === "done" ? "sayDone" : "sayMoved", words));
}
/** The same for what the person did here: the card does not wait to go to its new place. */
function mine(card, type, dropped) { S.own = card.id; try { place(card, type, dropped); } finally { S.own = null; } }
const late = []; // what would change the place of a card while one is pressed, in the order it came
function moves({ type, card, id = card?.id }) {
  if (late.some((x) => (x.card?.id ?? x.id) === id)) return true;
  return type === "archived" || type === "removed" || (!!card && card.column !== S.cards.get(id)?.column);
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
  space(id) { S.space = id; memory.set("space", id ?? "all"); render(); showPick(); },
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
    if (!card || card.readOnly || S.cards.get(id).column === column) return false;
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
    const guess = { ...card, why: undefined, missing: undefined, waitingFor: undefined, proof, column, doneAt: column === "done" ? new Date(Date.now() + S.skew).toISOString() : null };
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

// ---------- dragging with a mouse; the keyboard and touch use the Column field ----------
function dragging() {
  let d = null;
  const columns = byId("columns");
  columns.addEventListener("dragstart", (event) => event.preventDefault());
  columns.addEventListener("pointerdown", (event) => {
    const card = event.target.closest(".card.movable");
    if (event.button !== 0 || event.pointerType !== "mouse" || !card || event.target.closest(".chip")) return;
    const r = card.getBoundingClientRect();
    d = { card, x: event.clientX, y: event.clientY, left: r.left, top: r.top, width: r.width, copy: null, over: null };
  });
  addEventListener("pointermove", (event) => {
    if (!d) return;
    if (!d.copy) {
      if (Math.hypot(event.clientX - d.x, event.clientY - d.y) < 6) return;
      d.copy = d.card.cloneNode(true);
      d.copy.classList.add("copy");
      Object.assign(d.copy.style, { left: d.left + "px", top: d.top + "px", width: d.width + "px" });
      byId("stage").append(d.copy);
      document.body.classList.add("dragging");
      d.card.classList.add("lifted");
    }
    d.copy.style.transform = `translate(${event.clientX - d.x}px, ${event.clientY - d.y}px)`;
    const over = document.elementFromPoint(event.clientX, event.clientY)?.closest(".column") || null;
    if (over !== d.over) { d.over?.classList.remove("target"); over?.classList.add("target"); d.over = over; }
  });
  const end = (drop) => {
    if (!d) return;
    const { card, copy, over } = d, spot = copy && copy.getBoundingClientRect();
    d = null;
    if (!copy) return;
    letGo();
    copy.remove(); card.classList.remove("lifted"); over?.classList.remove("target"); document.body.classList.remove("dragging");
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
document.addEventListener("visibilitychange", () => source.hidden(document.hidden));
render();
load();
