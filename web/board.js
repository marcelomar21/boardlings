// What is on the screen: state, columns, cards, agents and notices. It reads the state and draws; app.js changes it.
import { h, icon, byId, plain, reconcile, redraw, isLink, linkIn, safeUrl, externalLink } from "/util.js";
import { t, ago, when, day, list as listed } from "/strings.js";
import { kindFor, create, wordmark } from "/characters.js";
import { seat, mark, clearMark } from "/choreography.js";
import { machineOf, lostText, counts } from "/machines.js";

export const COLUMNS = [
  { id: "you", name: "colYou", empty: "emptyYou" },
  { id: "next", name: "colNext", empty: "emptyNext" },
  { id: "working", name: "colWorking", empty: "emptyWorking" },
  { id: "waiting", name: "colWaiting", empty: "emptyWaiting" },
  { id: "done", name: "colDone", empty: "emptyDone" },
];
export const columnName = (id) => { if (id === "resting") return t("resting"); const c = COLUMNS.find((x) => x.id === id); return c ? t(c.name) : String(id); };

export const S = {
  cards: new Map(), agents: new Map(), t3: { state: "not_found", origin: null, since: null, threads: 0, message: null },
  rules: {}, // what each space asks of its cards
  left: {}, // what the doors of each space left out
  spaces: [], space: null, // the space on the screen; null shows them all
  me: null, signIn: false, // who entered with an account, and whether there is such a door
  locked: false, loaded: false, line: "starting", skew: 0,
  search: "", agent: null, view: "you", more: {},
  away: new Set(), // cards that went to the archive while this page was open
  stored: 0, // goes up when the archive may have changed
  acting: new Set(), // cards in the middle of a gesture: their piece and stamp wait for it to end
  pressed: null, opened: null, // the card under a finger or the mouse button, and the one open in the panel
  own: null, // the card the person has just changed: it goes to its new place at once
};
const PAGE = 40, FEW = 10; // FEW: of what is done, until the person asks for all
const TAGS = 2; // tags on a closed card
const now = () => Date.now() + S.skew;
/** The day where the browser is. A date has no hour, so the clock of the server has no say in it. */
const today = () => { const d = new Date(); return [d.getFullYear(), d.getMonth() + 1, d.getDate()].map((n) => String(n).padStart(2, "0")).join("-"); };
const small = matchMedia("(max-width: 999px)");
export const isPhone = () => small.matches;
const AGENT_STATE = { working: "stateWorking", waiting: "stateWaiting", idle: "stateIdle", away: "stateAway" };
const REASON = { input: "reasonInput", failed: "reasonFailed", background: "reasonBackground" };
const REASON_ICON = { input: "you", failed: "failed", background: "waiting" };
export const agentState = (state) => (AGENT_STATE[state] ? state : "idle");
export const agentStateName = (state) => t(AGENT_STATE[agentState(state)]);
export const reasonName = (reason) => (REASON[reason] ? t(REASON[reason]) : "");

const nodes = { columns: new Map(), cards: new Map(), agents: new Map() };
let act = {};

// ---------- spaces ----------
export const many = () => S.spaces.length > 1;
export const spaceName = (id) => S.spaces.find((x) => x.id === id)?.name || t("spaceMain"); // the main one has no name until it gets one
/** The only space on the screen. Null when they are all there. */
export const current = () => (many() ? S.space : S.spaces[0]?.id ?? null);
export const here = (x) => !many() || S.space === null || x.space === S.space;
/** Opens only some spaces, and does not know that there are others. */
export const guest = () => S.me?.role === "guest";
/** Some cards wait for the person of the space. A guest is somebody else, unless the space has their name. */
export const settles = (card) => card.why !== "only_you" || !guest() || !!S.rules[card.space]?.yours;
/** What the space asks of a card for an agent, in the language of the page unless somebody wrote it. */
const ASKS = { context: ["askContext", "askContextLike"], deliver: ["askDeliver", "askDeliverLike"], check: ["askCheck", "askCheckLike"] };
export const KNOWN = Object.keys(ASKS);
export const askNamed = (ask) => (ask.own || !ASKS[ask.id] ? ask : { ...ask, name: t(ASKS[ask.id][0]), example: t(ASKS[ask.id][1]) });
export const asksOf = (space) => (S.rules[space]?.asks || []).map(askNamed);
/** The name of a question, even when the space does not ask it any more. */
export const askName = (id, space) => (asksOf(space).find((x) => x.id === id) || askNamed({ id, name: id.replace(/-/g, " ") })).name;
export const missingNames = (card) => listed((card.missing || []).map((id) => askName(id, card.space)));
const demo = () => { const id = current(); return S.spaces.some((x) => x.demo && (id === null || x.id === id)); };

// ---------- what matches ----------
function matches(card) {
  if (!here(card)) return false;
  if (S.agent && !(card.agent && card.agent.id === S.agent) && !(card.column === "resting" && card.id === S.agent)) return false; // a conversation and its agent have the same id
  return says(card, S.search);
}
export function says(card, search) {
  const words = plain(search).split(/\s+/).filter(Boolean);
  if (!words.length) return true;
  const a = card.agent || {}, text = plain([card.title, card.note, card.project, a.name, a.model, a.modelName, a.step, machineOf(card), card.nextStep, card.waitingFor, card.assignee, card.proof, card.door?.name, ...(card.tags || []), ...Object.values(card.brief || {})].join(" "));
  return words.every((word) => text.includes(word));
}
const time = (iso) => Date.parse(iso) || 0;
function cardsIn(column) {
  const list = [...S.cards.values()].filter((card) => card.column === column && matches(card));
  if (column === "done") return list.sort((a, b) => time(b.doneAt || b.updatedAt) - time(a.doneAt || a.updatedAt));
  const day = today(), rank = new Map(list.map((card) => [card, column === "you" ? urgency(card, day) : company(card)])), order = (a, b) => (rank.get(a) === rank.get(b) ? 0 : rank.get(a) < rank.get(b) ? -1 : 1);
  return list.sort((a, b) => order(a, b) || !!a.lostSince - !!b.lostSince || time(a.createdAt) - time(b.createdAt) || (a.id < b.id ? -1 : 1)); // steady: progress never reshuffles a column
}
/** The place of a card in Needs you, as a text to sort by: a date that passed or is today, an agent that stopped to ask, a date to
 *  come, what only the person settles, and the rest. Among dates, the first one goes first. What waits for somebody else is not urgent
 *  for whoever is looking, whatever its date. */
function urgency(card, day) {
  if (!settles(card)) return "4";
  if (card.due && card.due <= day) return "0 " + card.due;
  if (card.reason === "input" && !card.lostSince) return "1"; // without contact with its machine, nobody would hear the answer
  if (card.due) return "2 " + card.due;
  return card.why === "only_you" ? "3" : "4";
}
/** Who works, and who stopped a moment ago and may go on: web/app.js says for how long. Out of reach, nobody knows. */
export const works = (x, state) => !x.lostSince && (state === "working" || !!x.stays);
/** In Working, who works goes first. There and in Waiting, a card with an agent goes before one without. */
function company(card) {
  if (card.column === "working" && works(card, card.agent?.state)) return "0";
  return card.column === "next" || card.agent ? "1" : "2";
}
const AWAY = 120000;
let touched = 0; // when the person last did something here
/** The card the person is on: under the finger, open in the panel, or with the keyboard on it and in sight. */
function inUse() {
  if (S.pressed) return S.pressed;
  if (byId("drawer").open) return S.opened;
  if (Date.now() - touched > AWAY) return null; // the keyboard was left on it, and the person went away
  const id = document.activeElement?.closest(".card")?.dataset.id;
  return id && seen(cardEl(id)) ? id : null;
}
let waits = false; // the order on the screen is not the right one yet
/** Leaves the card in use where it is. What was above it stays above, and what is new goes below, until the person leaves it. */
function steady(cards, list) {
  const held = inUse(), shown = [...list.children].map((el) => el.dataset.id).filter(Boolean), at = shown.indexOf(held), card = held !== S.own && cards.find((x) => x.id === held);
  if (at < 0 || !card) return cards;
  const above = new Set(shown.slice(0, at)), order = [...cards.filter((x) => above.has(x.id)), card, ...cards.filter((x) => x !== card && !above.has(x.id))];
  if (order.some((x, i) => x !== cards[i])) waits = true;
  return order;
}
/** A click is lost when its card changes place between the press and the release. So meanwhile no card does, and only what they say is new. */
function refill() {
  waits = true;
  for (const [id, r] of nodes.columns) for (const el of [...r.list.children]) { const card = S.cards.get(el.dataset.id); if (card?.column === id) cardNode(card); }
}
const HOLD = 5000; // a press that says nothing more for this long has ended somewhere else
let hold = null;
const press = (id, ms) => { S.pressed = id; clearTimeout(hold); hold = setTimeout(letGo, ms); };
/** The press ended, or nobody knows of it any more: what waited for it takes its place. */
export function letGo() {
  if (!S.pressed) return;
  clearTimeout(hold);
  S.pressed = null;
  act.late();
  if (waits) render();
}
function presses() {
  const it = (fn) => (event) => { if (S.pressed && event.isPrimary) fn(event); };
  addEventListener("pointerdown", (event) => {
    if (!event.isPrimary) return;
    const card = event.button === 0 && event.target.closest("#columns .card");
    if (card) press(card.dataset.id, HOLD); else letGo();
  });
  addEventListener("pointermove", it((event) => { if (event.buttons) press(S.pressed, HOLD); else letGo(); })); // it was released outside the window
  addEventListener("pointerup", it(() => press(S.pressed, 350))); // its click comes right after, if there is one
  addEventListener("click", letGo, true); // before the button hears of it, so the button works with what is new
  addEventListener("pointercancel", it(letGo));
  addEventListener("blur", letGo);
  document.addEventListener("visibilitychange", () => { if (document.hidden) letGo(); });
}
/** The person may have left that card: whatever waited takes its place. After the click that is on its way. */
function release() { setTimeout(() => { if (waits) render(); }, 0); }
/** The conversations that stopped and that nobody closed, the last to stop first. They are in a drawer, web/resting.js, and in no column. */
export const atRest = (which) => [...S.cards.values()].filter((card) => card.column === "resting" && which(card)).sort((a, b) => time(b.doneAt || b.updatedAt) - time(a.doneAt || a.updatedAt) || (a.id < b.id ? -1 : 1));

// ---------- cards ----------
export function pullLabel(pull) {
  const url = safeUrl(pull.url), number = url && /\/(\d+)\/?$/.exec(new URL(url).pathname);
  const state = { open: "pullOpen", merged: "pullMerged", closed: "pullClosed" }[pull.state];
  return (number ? "#" + number[1] : t("pull")) + (state ? " " + t(state) : "");
}
/** What the agent says it is doing. For a T3 Code mirror the step only repeats the state, so it is left out. */
export const stepOf = (card) => (card.agent && card.source !== "t3" ? card.agent.step : null);
export const linkName = (card) => t(card.source === "t3" ? "openConversation" : "openLink");

/** The date in words. Once it has passed the words change too, not only the look. */
export function dueOf(card) {
  if (!card.due) return null;
  const late = card.column !== "done" && card.due < today();
  return { late, text: late ? t("overdue", { day: day(card.due) }) : card.due === today() && card.column !== "done" ? t("dueToday") : t("dueOn", { day: day(card.due) }) };
}
/** Whom a waiting card waits for. Where nobody set up the space, a missing name is not pointed out. */
export function waitOf(card) {
  if (card.column !== "waiting" || card.readOnly) return null;
  if (card.waitingFor) return { text: t("waitingFor", { name: card.waitingFor }) };
  return S.rules[card.space]?.owner && !card.reason ? { text: t("waitingWho"), unknown: true } : null;
}
/** The tags of a closed card: the ones the space does not hide, without the one that "Only you can settle this" already says. */
export function tagsOf(card) {
  const { hiddenTags = [], personTag } = S.rules[card.space] || {}, small = (text) => text.toLowerCase(), hidden = hiddenTags.map(small);
  const hides = (tag) => hidden.some((x) => x === tag || (x.endsWith("*") && tag.startsWith(x.slice(0, -1)))) || (card.why === "only_you" && !!personTag && tag === small(personTag));
  return (card.tags || []).filter((tag) => !hides(small(tag)));
}
/** Why the card is where it is, when a rule of the space put it there. */
export function whyLines(card) {
  const lines = [];
  if (card.why === "only_you") lines.push(h("p", { class: "reason", data: { reason: "only-you" } }, icon("person"), h("span", { text: settles(card) ? t("onlyYou") : t("onlyThem", { name: S.rules[card.space].owner }) })));
  if (card.missing) lines.push(h("p", { class: "reason", data: { reason: "draft" } }, icon("draft"), h("span", { text: t("draftNeeds", { what: missingNames(card) }) })));
  const wait = waitOf(card);
  if (wait) lines.push(h("p", { class: "reason", data: { reason: wait.unknown ? "unknown" : "waiting" } }, icon("waiting"), h("span", { text: wait.text })));
  return lines;
}
function fillCard(node, card) {
  const agent = card.agent, reason = !card.lostSince && reasonName(card.reason), machine = machineOf(card);
  const top = h("div", { class: "card-top" },
    many() && S.space === null && h("span", { class: "space", text: spaceName(card.space) }),
    card.project && h("span", { class: "project", text: card.project }),
    h("span", { class: "at" }, machine && h("span", { class: "machine", text: machine }), h("time", { datetime: card.doneAt || card.updatedAt, title: when(card.doneAt || card.updatedAt) })),
    agent && h("span", { class: "who" }, h("span", { class: "who-name", text: agent.name }), " ", agent.modelName && agent.modelName !== agent.name && h("span", { class: "who-model", text: agent.modelName })));
  const open = h("button", { type: "button", class: "card-open", data: { part: "open" }, "aria-haspopup": "dialog", text: card.title, on: { click: () => act.open(card.id) } });
  const parts = [top, h("h3", {}, open)];
  if (card.lostSince) parts.push(h("p", { class: "reason", data: { reason: "lost" } }, icon("plug"), h("span", { text: lostText(card) })));
  if (reason && card.column !== "done") parts.push(h("p", { class: "reason", data: { reason: card.reason } }, icon(REASON_ICON[card.reason]), h("span", { text: reason })));
  parts.push(...whyLines(card));
  const step = stepOf(card), due = dueOf(card), tags = tagsOf(card), rest = tags.slice(TAGS), others = rest.length > 0 && t("tagsLeft", { n: rest.length, tags: listed(rest) });
  if (step && card.column !== "done") parts.push(h("p", { class: "step", text: step }));
  if (card.nextStep && card.column !== "done") parts.push(h("p", { class: "step", text: t("nextIs", { step: card.nextStep }) }));
  const small = [
    card.for === "agent" && card.column === "next" && h("li", {}, icon("working"), h("span", { text: t("forAgents") })),
    due && h("li", { class: "due", data: { late: String(due.late) } }, icon(due.late ? "failed" : "day"), h("span", { text: due.text })),
    card.assignee && h("li", { title: t("inCharge", { name: card.assignee }) }, icon("person"), h("span", { class: "sr", text: t("inCharge", { name: card.assignee }) }), h("span", { "aria-hidden": "true", text: card.assignee })),
    ...tags.slice(0, TAGS).map((tag) => h("li", { class: "tagged", title: t("tagged", { tag }) }, h("span", { text: tag }))),
    rest.length > 0 && h("li", { class: "tagged tags-left", title: others, on: { click: () => act.open(card.id) } }, h("span", { "aria-hidden": "true", text: "+" + rest.length }), h("span", { class: "sr", text: others })),
    card.door && h("li", { class: "from-door" }, icon("door"), h("span", { class: "sr", text: t("doorCame", { name: card.door.name }) + " " }), h("span", { "aria-hidden": "true", text: card.door.name }), h("span", { class: "times", text: t("doorTimes", { n: card.door.times }) })),
    card.comments && h("li", { class: "talked" }, icon("comment"), h("span", { "aria-hidden": "true", text: card.comments }), h("span", { class: "sr", text: t("commentCount", { n: card.comments }) })),
  ].filter(Boolean);
  if (card.proof && !isLink(card.proof)) parts.push(h("p", { class: "step", text: t("proofIs", { proof: card.proof }) }));
  if (small.length) parts.push(h("ul", { class: "card-more" }, ...small));
  const foot = [];
  for (const pull of (card.pulls || []).slice(0, 3)) {
    const link = externalLink(pull.url, { class: "chip", data: { pull: pull.state || "unknown" }, "aria-label": `${t("pull")} ${pullLabel(pull)}, ${t("newTab")}` }, icon("pull"), h("span", { text: pullLabel(pull) }));
    if (link) foot.push(link);
  }
  const link = externalLink(card.link, { class: "chip", "aria-label": `${linkName(card)}: ${card.title}, ${t("newTab")}` }, icon("out"), h("span", { text: t(card.source === "t3" ? "conversation" : "link") }));
  if (link) foot.push(link);
  const proof = externalLink(linkIn(card.proof), { class: "chip", "aria-label": `${t("openProof")}: ${card.title}, ${t("newTab")}` }, icon("done"), h("span", { text: t("fieldProof") }));
  if (proof) foot.push(proof);
  const finish = !card.readOnly && settles(card) && h("button", {
    type: "button", class: card.column === "done" ? "chip act" : "stamp", data: { part: "done" }, "aria-label": `${t(card.column === "done" ? "reopen" : "complete")}: ${card.title}`, title: t(card.column === "done" ? "reopen" : "complete"),
    on: { click: () => act.toggleDone(card.id) },
  }, icon(card.column === "done" ? "retry" : "done"));
  if (finish && card.column === "done") foot.push(finish);
  if (foot.length) parts.push(h("div", { class: "card-foot" }, ...foot));
  if (finish && card.column !== "done") parts.push(finish); // where the seal lands once it is done
  redraw(node, ...parts);
}
/** Pieces are decoration for a screen reader: the agent's name and state are in the text. */
function quiet(piece) { piece.removeAttribute("role"); piece.removeAttribute("aria-label"); piece.setAttribute("aria-hidden", "true"); }
function unseat(r) {
  if (r.character) r.character.remove();
  r.el.querySelector(":scope > .bl-seat")?.remove();
  delete r.el.dataset.blWorker;
  r.character = r.owner = null;
}
function cardNode(card) {
  let r = nodes.cards.get(card.id);
  if (!r) nodes.cards.set(card.id, (r = { el: h("li", { class: "card", data: { id: card.id } }), body: h("div", { class: "card-body" }), sig: null, character: null, owner: null }));
  if (!r.body.parentNode) r.el.append(r.body);
  const acting = S.acting.has(card.id);
  // The agent sits on the card while the card is live. Its pose is the state the server sent.
  const present = card.agent && ["you", "working", "waiting"].includes(card.column);
  if (!present) { if (!acting) unseat(r); }
  else if (r.owner !== card.agent.id) {
    unseat(r);
    r.owner = card.agent.id;
    r.character = create(kindFor(card.agent.own), { size: pieceSize() });
    quiet(r.character);
    seat(r.el, r.character);
  }
  if (r.character && present) r.character.dataset.state = agentState(card.agent.state);
  if (!acting) {
    const stamp = r.el.dataset.blOutcome;
    if (card.column === "done") { if (stamp !== "done") mark(r.el, "done"); } else if (stamp === "done") clearMark(r.el);
  }
  const sig = JSON.stringify([card, many() && S.space === null && spaceName(card.space), machineOf(card), dueOf(card), card.missing && missingNames(card), waitOf(card), tagsOf(card), settles(card) || S.rules[card.space].owner]);
  if (sig !== r.sig) { r.sig = sig; fillCard(r.body, card); }
  r.el.dataset.column = card.column;
  r.el.classList.toggle("movable", !card.readOnly && settles(card));
  r.el.classList.toggle("lost", !!card.lostSince);
  const stamp = r.el.querySelector("time");
  stamp.textContent = ago(stamp.dateTime, now());
  return r.el;
}
export const cardEl = (id) => { const r = nodes.cards.get(id); return r && r.el.isConnected ? r.el : null; };
export const cardCharacter = (id) => { const r = nodes.cards.get(id); return r ? r.character : null; };
/** Pieces are smaller where columns are narrow. */
const pieceSize = () => (innerWidth >= 1800 ? 96 : innerWidth >= 1000 && innerWidth < 1200 ? 48 : 72);
/** The rectangle when any part of it can be seen, otherwise null. */
export function seen(el) {
  if (!el || !el.isConnected) return null;
  const r = el.getBoundingClientRect();
  return r.width && r.bottom > 0 && r.top < innerHeight && r.right > 0 && r.left < innerWidth ? r : null;
}

// ---------- columns ----------
function columnNode(column) {
  let r = nodes.columns.get(column.id);
  if (r) return r;
  const count = h("span", { class: "count" }), list = h("ul", { class: "list" }), empty = h("p", { class: "quiet" });
  const more = h("button", { type: "button", class: "button more", hidden: true, on: { click: () => { S.more[column.id] = column.id === "done" ? Infinity : (S.more[column.id] || PAGE) + PAGE; render(); } } });
  const el = h("section", { class: "column", id: "column-" + column.id, data: { column: column.id }, "aria-labelledby": "head-" + column.id },
    h("h2", { id: "head-" + column.id }, icon(column.id), h("span", { text: t(column.name) }), count),
    column.id === "done" && h("button", { type: "button", class: "plain stored-open", "aria-haspopup": "dialog", on: { click: () => act.archived() } }, icon("archive"), h("span", { text: t("archive") })),
    list, empty, more);
  const tabCount = h("span", { class: "tab-count" });
  const tab = h("button", { type: "button", class: "tab", data: { view: column.id }, on: { click: () => show(column.id) } }, icon(column.id), h("span", { text: t(column.name) }), tabCount);
  byId("tabs").append(tab);
  nodes.columns.set(column.id, (r = { el, count, list, empty, more, tab, tabCount }));
  return r;
}
/** On a phone one column shows at a time. */
export function show(id) {
  S.view = id;
  document.body.dataset.view = id;
  for (const [key, r] of nodes.columns) r.tab.setAttribute("aria-current", String(key === id));
}
function renderColumns() {
  if (S.pressed) return refill();
  const els = [], on = document.activeElement?.closest(".card")?.dataset.id, moving = ["you", "working", "waiting"]; // where news changes the order
  waits = false;
  for (const column of COLUMNS) {
    const r = columnNode(column), sorted = cardsIn(column.id), cards = moving.includes(column.id) ? steady(sorted, r.list) : sorted;
    // A card with the keyboard on it stays on the page, however many go before it.
    const limit = Math.max(S.more[column.id] || (column.id === "done" ? FEW : PAGE), moving.includes(column.id) ? cards.findIndex((x) => x.id === on) + 1 : 0);
    // A card on a trip is out of the flow, and the choreography keeps its place with a slot just before it.
    reconcile(r.list, cards.slice(0, limit).map(cardNode).flatMap((el) => (el.previousSibling?.className === "bl-slot" ? [el.previousSibling, el] : [el])));
    r.list.hidden = !cards.length;
    const n = cards.filter(counts).length;
    r.count.textContent = r.tabCount.textContent = n;
    r.count.setAttribute("aria-label", t("count", { n }));
    r.count.setAttribute("role", "img");
    r.tabCount.dataset.zero = String(!n);
    r.empty.hidden = !!cards.length;
    r.empty.textContent = t(S.search.trim() || S.agent ? "emptySearch" : column.empty);
    r.more.hidden = cards.length <= limit;
    r.more.textContent = column.id === "done" ? t("seeAll", { n: cards.length }) : t("showMore", { n: Math.min(PAGE, cards.length - limit) });
    els.push(r.el);
  }
  reconcile(byId("columns"), els);
  for (const [id, r] of nodes.cards) if (!S.cards.has(id)) { r.el.remove(); nodes.cards.delete(id); }
}

// ---------- agents ----------
const ORDER = { working: 1, waiting: 2, idle: 3, away: 4 };
const SMALL = 28, LARGE = 64; // who works is the one to look at
/** What the list says about an agent: the same words, icon and color as its card. */
function standing(agent) {
  const card = S.cards.get(agent.card), state = agentState(agent.state);
  if (card && card.lostSince) return { sign: "plug", text: t("machineLost"), alert: false, last: true };
  if (card && card.column === "you" && state !== "away") return { sign: REASON_ICON[card.reason] || "you", text: reasonName(card.reason) || columnName("you"), alert: true };
  return { sign: state, text: agentStateName(state), alert: false };
}
/** The conversation of an agent that came from T3 Code. Many share a name and a model, so its title is what tells them apart. */
const conversationOf = (agent) => { const card = S.cards.get(agent.card); return card && card.source === "t3" ? card.title : null; };
const calledAs = (agent) => conversationOf(agent) ?? String(agent.name);
function renderAgents() {
  const busy = (agent) => { const s = standing(agent); return works(agent, agent.state) && !s.alert && !s.last; };
  const rank = (agent) => { const s = standing(agent); return s.alert ? 0 : s.last ? 5 : busy(agent) ? ORDER.working : ORDER[s.sign]; };
  const called = (agent) => nodes.agents.get(agent.id)?.called ?? calledAs(agent); // another title does not change its place
  const list = [...S.agents.values()].filter(here).sort((a, b) => rank(a) - rank(b) || called(a).localeCompare(called(b)) || (a.id < b.id ? -1 : 1)), focused = document.activeElement;
  const els = list.map((agent) => {
    let r = nodes.agents.get(agent.id);
    if (!r) {
      const name = h("span", { class: "agent-name" }), state = h("span", { class: "agent-state" }), place = h("span", { class: "agent-machine" }), step = h("span", { class: "agent-step" });
      const button = h("button", { type: "button", class: "agent", data: { agent: agent.id }, on: { click: () => { S.agent = S.agent === agent.id ? null : agent.id; render(); } } }, h("span", { class: "agent-text" }, name, state, step));
      nodes.agents.set(agent.id, (r = { el: h("li", {}, button), button, character: null, size: 0, called: calledAs(agent), name, state, place, step, drawn: null }));
    }
    const state = agentState(agent.state), now = standing(agent), on = S.cards.get(agent.card), machine = on && machineOf(on), key = now.sign + now.text, size = busy(agent) ? LARGE : SMALL;
    if (r.size !== size) {
      r.size = size;
      r.character?.remove();
      r.character = create(kindFor(agent.own), { size });
      quiet(r.character);
      r.button.prepend(r.character);
      r.el.classList.toggle("busy", size === LARGE);
    }
    r.character.dataset.state = state;
    r.button.classList.toggle("alert", now.alert);
    const title = conversationOf(agent), name = title ?? agent.name;
    r.button.classList.toggle("conversation", title !== null);
    r.name.textContent = r.name.title = name;
    r.place.textContent = r.place.title = machine || "";
    if (!machine) r.place.remove(); else if (!r.place.parentNode) r.state.after(r.place);
    if (r.drawn !== key) { r.drawn = key; redraw(r.state, icon(now.sign), h("span", { text: now.text })); }
    const step = title === null ? agent.step || "" : [agent.name, agent.modelName].filter(Boolean).join(" · ");
    r.step.textContent = step;
    r.button.setAttribute("aria-pressed", String(S.agent === agent.id));
    r.button.setAttribute("aria-label", t(title === null ? "agentFilter" : "conversationFilter", { name: [name, machine].filter(Boolean).join(", "), state: now.text }) + (step ? " " + step : ""));
    return r.el;
  });
  reconcile(byId("agent-list"), els);
  if (focused !== document.activeElement && focused.isConnected) focused.focus({ preventScroll: true }); // changing place takes the keyboard off it
  for (const [id] of nodes.agents) if (!S.agents.has(id)) nodes.agents.delete(id);
  byId("agents-none").hidden = !!list.length;
  byId("agents").classList.toggle("none", !list.length);
}

// ---------- header, notices ----------
const LINE = { live: ["liveOn", "working"], starting: ["liveStarting", "retry"], retry: ["liveRetry", "retry"], error: ["liveError", "failed"], locked: ["liveError", "failed"] };
export const T3_NAME = { not_found: "t3Off", found: "t3Off", connecting: "t3Approve", connected: "t3On", lost: "t3Lost", expired: "t3Again" };
const T3_ICON = { connecting: "waiting", connected: "done", lost: "failed", expired: "failed" };
const drawn = {};
/** Redraws a small area only when its key changes, so focus and screen readers are left alone. */
function once(name, key, draw) { if (drawn[name] !== key) { drawn[name] = key; draw(); } }

/** Only for whoever has more than one space: the others never see this. */
function renderSpaces() {
  const el = byId("spaces");
  el.hidden = !many();
  if (el.hidden) return;
  const needs = (id) => [...S.cards.values()].filter((card) => card.column === "you" && counts(card) && (id === null || card.space === id)).length;
  const list = [...(guest() ? [] : [{ id: null, name: t("everything") }]), ...S.spaces.map(({ id }) => ({ id, name: spaceName(id) }))].map((x) => ({ ...x, n: needs(x.id), on: S.space === x.id }));
  once("spaces", JSON.stringify(list), () => {
    const had = el.contains(document.activeElement) ? document.activeElement.dataset.space : null;
    redraw(el, ...list.map(({ id, name, n, on }) => h("button", {
      type: "button", class: "space-pick", data: { space: id ?? "all" }, "aria-pressed": String(on), "aria-label": n ? t("spaceNeeds", { name, n }) : name, on: { click: () => act.space(id) },
    }, h("span", { class: "space-name", text: name }), n > 0 && h("span", { class: "space-needs" }, icon("you"), String(n)))));
    if (had) el.querySelector(`[data-space="${had}"]`)?.focus();
  });
}
/** Brings the space on the screen into view, where they do not all fit. */
export function showPick() { byId("spaces").querySelector('[aria-pressed="true"]')?.scrollIntoView({ block: "nearest", inline: "nearest" }); }
function renderTop() {
  renderSpaces();
  byId("demo-tag").hidden = !demo();
  byId("leave").hidden = !S.locked;
  byId("leave-all").hidden = !S.signIn;
  byId("people").hidden = !S.signIn || guest();
  byId("me").hidden = !S.me;
  byId("me").textContent = S.me ? S.me.email : "";
  byId("t3-open").hidden = byId("settings").hidden = guest();
  byId("new").hidden = guest() && !S.spaces.length;
  once("line", S.line, () => {
    const [key, sign] = LINE[S.line] || LINE.error, el = byId("live");
    el.dataset.line = S.line;
    el.replaceChildren(icon(sign), h("span", { text: t(key) }));
  });
  once("t3", S.t3.state, () => {
    const el = byId("t3-open"), state = t(T3_NAME[S.t3.state] || "t3Off");
    el.dataset.state = S.t3.state;
    redraw(el, icon(T3_ICON[S.t3.state] || "plug"), h("span", { class: "t3-word", text: t("t3Title") }), h("span", { class: "t3-state", text: state }));
    el.setAttribute("aria-label", t("t3Title") + ": " + state);
  });
}
export const setStale = (on) => { S.stale = on; renderBar(); };
function renderBar() {
  const bar = byId("bar"), off = ["not_found", "found"].includes(S.t3.state), button = (key, fn, strong) => h("button", { type: "button", class: "button" + (strong ? " strong" : ""), data: { part: key }, text: t(key), on: { click: fn } });
  let kind = null;
  const shown = [...S.cards.values()].some(here), lost = S.spaces.find((x) => x.broken && here({ space: x.id })), left = S.spaces.flatMap(({ id }) => (here({ space: id }) ? (S.left[id] || []).map((x) => ({ ...x, space: id })) : []))[0];
  if (S.stale) kind = "stale";
  else if (lost) kind = "broken";
  else if (guest()) kind = S.loaded && !S.spaces.length ? "none" : null; // the others are for whoever can do something about them
  else if (left) kind = "left";
  else if (S.t3.state === "expired") kind = "expired";
  else if (S.t3.state === "lost") kind = "lost";
  else if (demo() && current()) kind = off ? "demo" : "demo-other";
  else if (S.loaded && !shown && S.t3.state !== "connected") kind = off ? "empty" : null;
  const had = bar.contains(document.activeElement);
  bar.hidden = !kind;
  once("bar", [kind, current(), lost?.id, kind === "left" && JSON.stringify(left)].join(), () => {
    bar.dataset.kind = kind || "";
    // One button for each door: a button that stays keeps its listener, and would say that the first door was read.
    const seen = left && button("leftSeen", () => act.sawLeft(left.space, left.door));
    if (seen) seen.dataset.part = ["leftSeen", left.space, left.door].join(" ");
    const parts = {
      broken: () => [h("p", { text: t("spaceBroken", { name: spaceName(lost.id) }) }), button("retry", act.reload)],
      left: () => [h("p", { text: t({ full: "leftFull", many: "leftMany", busy: "leftBusy" }[left.why] || "leftLimit", { n: left.count, name: left.door, most: left.perHour, when: when(left.since) }) }), seen],
      stale: () => [h("p", { text: t("staleBar") }), button("retry", act.reload)],
      none: () => [h("p", { text: t("noSpaceBar") })],
      expired: () => [h("p", { text: t("expiredBar") }), button("t3ConnectAgain", act.t3, true)],
      lost: () => [h("p", { text: t("lostBar") }), button("details", act.t3)],
      demo: () => [h("p", { text: t("demoText") }), button("connectT3", act.t3, true), button("demoOff", () => act.demo(false))],
      "demo-other": () => [h("p", { text: t("demoTextOther") }), button("demoOff", () => act.demo(false))],
      empty: () => [h("p", {}, h("strong", { text: t("emptyTitle") }), " ", h("span", { text: t("emptyText") })), button("connectT3", act.t3, true), current() && button("demoOn", () => act.demo(true))].filter(Boolean),
    }[kind];
    redraw(bar, ...(parts ? parts() : []));
    if (had && !bar.contains(document.activeElement)) (bar.querySelector("button") || byId("board")).focus({ preventScroll: true });
  });
}
function renderFilter() {
  const rests = S.cards.get(S.agent)?.column === "resting" && S.cards.get(S.agent); // its agent left, but the conversation is still what was asked for
  const known = S.agent && (S.agents.get(S.agent) || (rests && { ...rests, card: rests.id })), agent = known && here(known) ? known : null, el = byId("filter");
  if (S.agent && !agent) S.agent = null;
  el.hidden = !agent;
  once("filter", agent ? agent.id + calledAs(agent) : "", () => redraw(el, ...(agent ? [h("span", { text: t(conversationOf(agent) === null ? "agentFiltered" : "conversationFiltered", { name: calledAs(agent) }) }), h("button", { type: "button", class: "button", text: t("showAll"), on: { click: () => { S.agent = null; render(); byId("board").focus(); } } })] : [])));
}

/** The way into the drawer, and what a search or a filter finds in there. */
function renderResting() {
  const n = atRest(here).length, button = byId("resting"), line = byId("resting-found"), found = S.search.trim() || S.agent ? atRest(matches).length : 0;
  button.hidden = !n;
  once("resting", n, () => {
    redraw(button, icon("resting"), h("span", { text: t("resting") }), h("span", { class: "count", text: n }));
    button.setAttribute("aria-label", t("restingOpen", { n }));
  });
  line.hidden = !found;
  once("resting-found", found, () => redraw(line, ...(found ? [h("span", { role: "status", text: t("restingFound", { n: found }) }), h("button", { type: "button", class: "button", text: t("restingSee"), on: { click: () => act.resting(S.agent ? S.cards.get(S.agent).title : S.search) } })] : [])));
}
/** What a search finds in the archive, which only the server has: it is asked once the typing stops. No card in there has an agent. */
const sought = { key: "", asked: "", found: [], wait: null };
function renderStored() {
  const words = S.agent ? "" : S.search.trim(), places = S.spaces.filter((x) => here({ space: x.id })).map((x) => x.id), asked = words && JSON.stringify([words, places]), key = asked && asked + S.stored, el = byId("archive-found");
  if (sought.key !== key) {
    // The same search asked again keeps what it said until the new answer comes.
    Object.assign(sought, { key, asked, found: sought.asked === asked ? sought.found : [] });
    const last = sought.found; // of these words, whatever is looked for by the time the answer comes
    clearTimeout(sought.wait);
    if (key) {
      const wait = sought.wait = setTimeout(async () => {
        // A space that does not answer keeps what it said last, if the same was asked.
        const found = await Promise.all(places.map(async (space) => ({ space, n: await act.read(space, words, 0).then((page) => page.total, () => last.find((x) => x.space === space)?.n || 0) })));
        // Only the last round counts: the same words may be asked twice.
        if (sought.key === key && sought.wait === wait) { sought.found = found.filter((x) => x.n); renderStored(); }
      }, 200);
    }
  }
  el.hidden = !sought.found.length;
  once("archive-found", JSON.stringify([key, sought.found]), () => redraw(el, ...sought.found.map(({ space, n }) => h("div", { class: "filter", "data-space": space },
    h("span", { role: "status", text: [places.length > 1 && spaceName(space), t("archiveHas", { n })].filter(Boolean).join(" · ") }), h("button", { type: "button", class: "button", text: t("restingSee"), on: { click: () => act.archived(words, space) } })))));
}

// ---------- all of it ----------
export function render() {
  if (!S.loaded) return renderTop();
  const active = document.activeElement, card = active && active.closest(".card"), id = card && card.dataset.id, part = id && active.dataset.part;
  const before = new Map(), held = inUse(), kept = held && held !== S.own ? cardEl(held) : null, spot = kept?.getBoundingClientRect().top, place = kept?.parentNode;
  if (S.glide) for (const [key, r] of nodes.cards) { const rect = seen(r.el); if (rect) before.set(key, [rect, r.el.parentNode]); }
  renderFilter(); renderTop(); renderBar(); renderAgents(); renderResting(); renderStored(); renderColumns();
  // Something above it came, left or grew: the page follows, so the card in use stays under the eyes.
  if (place && kept.parentNode === place && !S.acting.has(held)) { const moved = kept.getBoundingClientRect().top - spot; if (Math.abs(moved) > 1) scrollBy(0, moved); }
  // Neighbours make room. Only for cards that stayed in their column; the one that moved is carried by the choreography.
  for (const [key, [rect, parent]] of before) {
    const el = cardEl(key);
    if (!el || el.parentNode !== parent || S.acting.has(key)) continue;
    const dy = rect.top - el.getBoundingClientRect().top;
    if (Math.abs(dy) > 1) el.animate([{ transform: `translateY(${dy}px)` }, { transform: "none" }], { duration: 220, easing: "ease-out" });
  }
  // Drawing again never steals the keyboard from the card someone is on.
  if (id && document.activeElement !== active) {
    const again = cardEl(id), target = again && (again.querySelector(`[data-part="${part || "open"}"]`) || again.querySelector(".card-open"));
    if (target && target.getClientRects().length) target.focus({ preventScroll: true });
  }
}
/** The clock moves on; only the "2 min ago" texts change. */
let drawnDay = null;
export function tick() {
  if (drawnDay !== today() || waits) { drawnDay = today(); render(); } // a date may have passed, or the person left the card they were on
  for (const r of nodes.cards.values()) { const stamp = r.el.querySelector("time"); if (stamp) stamp.textContent = ago(stamp.dateTime, now()); }
}

let saying = null;
const queue = [];
/** Speaks to screen readers, one sentence after the other. */
export function say(text) {
  queue.push(text);
  if (queue.length > 4) queue.splice(0, queue.length - 4);
  if (saying) return;
  const next = () => { const words = queue.shift(); byId("say").textContent = words || ""; saying = words ? setTimeout(next, 1200) : null; };
  next();
}
/** What left the board is not named any more, also not by what still waits to be said. */
export function hush(titles) {
  const names = (words) => titles.some((title) => words.includes(title));
  queue.splice(0, queue.length, ...queue.filter((words) => !names(words)));
  if (names(byId("say").textContent)) byId("say").textContent = "";
}
export function toast(text, { bad = false, action = null } = {}) {
  const el = h("div", { class: "toast" + (bad ? " bad" : ""), role: bad ? "alert" : "status" }, icon(bad ? "failed" : "done"), h("span", { text }));
  if (action) el.append(h("button", { type: "button", class: "button", text: action.name, on: { click: () => { el.remove(); action.run(); } } }));
  // Inside the open dialog, otherwise the rest of the page is inert and the notice could not be reached.
  (document.querySelector("dialog[open]") || document.body).append(byId("toasts"));
  byId("toasts").append(el);
  setTimeout(() => el.remove(), action ? 9000 : 5000);
}

/** Arrows walk between cards: up and down in a column, left and right across columns. */
function walk(event) {
  if (!event.key.startsWith("Arrow") || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
  const card = event.target.closest(".card");
  if (!card) return;
  const cardsOf = (list) => [...list.children].filter((el) => el.className !== "bl-slot"), list = cardsOf(card.parentNode), at = list.indexOf(card), columns = [...nodes.columns.values()].map((r) => r.list);
  let to = null;
  if (event.key === "ArrowDown") to = list[at + 1];
  else if (event.key === "ArrowUp") to = list[at - 1];
  else {
    const step = event.key === "ArrowRight" ? 1 : -1;
    for (let i = columns.indexOf(card.parentNode) + step; i >= 0 && i < columns.length && !to; i += step) if (columns[i].children.length) { to = cardsOf(columns[i])[Math.min(at, cardsOf(columns[i]).length - 1)]; if (isPhone()) show(COLUMNS[i].id); }
  }
  event.preventDefault();
  if (to) to.querySelector(".card-open").focus();
}

export function mount(actions) {
  act = actions;
  byId("brand").replaceChildren(wordmark({ height: 27 }));
  byId("theme").append(icon("theme"));
  byId("settings").append(icon("rules"));
  byId("new").append(icon("plus"), h("span", { text: t("newCard") }));
  byId("new").setAttribute("aria-label", t("newCard"));
  for (const column of COLUMNS) columnNode(column);
  show("you");
  byId("resting").addEventListener("click", () => act.resting(""));
  const columns = byId("columns");
  columns.addEventListener("keydown", walk);
  columns.addEventListener("focusout", release);
  for (const name of ["pointerdown", "keydown", "focusin"]) addEventListener(name, () => { touched = Date.now(); }, true);
  presses();
  byId("drawer").addEventListener("close", () => { S.opened = null; release(); });
  document.addEventListener("visibilitychange", () => { if (!document.hidden) tick(); }); // the day may have changed meanwhile
  byId("search").addEventListener("input", (event) => { S.search = event.target.value; render(); });
  setInterval(() => { if (!document.hidden) tick(); }, 30000);
}
