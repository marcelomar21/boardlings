// What is on the screen: state, columns, cards, agents and notices. It reads the state and draws; app.js changes it.
import { h, icon, draw, byId, plain, reconcile, redraw, isLink, linkIn, safeUrl, externalLink } from "/util.js";
import { t, ago, when, day, lately, span, list as listed } from "/strings.js";
import { kindFor, create, wordmark } from "/characters.js";
import { seat, mark, clearMark } from "/choreography.js";
import { machineOf, lostText, counts } from "/machines.js";
import { drawPulse } from "/pulse.js";

/** What the server knows. The form and the history name these. */
export const COLUMNS = [
  { id: "you", name: "colYou", empty: "emptyYou" },
  { id: "next", name: "colNext", empty: "emptyNext" },
  { id: "working", name: "colWorking", empty: "emptyWorking" },
  { id: "waiting", name: "colWaiting", empty: "emptyWaiting" },
  { id: "done", name: "colDone", empty: "emptyDone" },
];
/** What the page shows. `you` and `waiting` are a mark on a card and not a place, and what is done waits in Ready until somebody approves it. */
export const LANES = [
  { id: "next", name: "colNext", empty: "emptyNext" },
  { id: "working", name: "colWorking", empty: "emptyWorking" },
  { id: "ready", name: "colReady", empty: "emptyReady" },
  { id: "done", name: "colDone", empty: "emptyDone" },
];
export const columnName = (id) => { if (id === "resting") return t("resting"); if (id === "ready") return t("colReady"); const c = COLUMNS.find((x) => x.id === id); return c ? t(c.name) : String(id); };
/** An agent stopped to ask, or stopped with an error: the card stays where the work is, and calls. */
export const asks = (card) => card.column === "you" && (card.reason === "input" || card.reason === "failed");
/** The lane of a card. What only the person settles waits at the top of To do. */
export function lane(card) {
  if (card.column === "resting") return "resting";
  if (card.column === "done") return card.ready ? "ready" : "done";
  if (card.column === "working" || card.column === "waiting") return "working";
  return asks(card) ? "working" : "next";
}

export const S = {
  cards: new Map(), agents: new Map(), t3: { state: "not_found", origin: null, since: null, threads: 0, message: null },
  rules: {}, // what each space asks of its cards
  left: {}, // what the doors of each space left out
  spaces: [], space: null, // the space on the screen; null shows them all
  me: null, signIn: false, // who entered with an account, and whether there is such a door
  locked: false, loaded: false, line: "starting", skew: 0,
  search: "", agent: null, view: "next", more: {},
  needs: false, // only what needs the person
  pulse: undefined, // the last 24 hours: undefined while nobody answered, null when the board has no record, false when it could not be asked
  away: new Set(), // cards that went to the archive while this page was open
  stored: 0, // goes up when the archive may have changed
  acting: new Set(), // cards in the middle of a gesture: their piece and stamp wait for it to end
  homing: new Set(), // agents whose piece is on its way home by itself
  pressed: null, opened: null, // the card under a finger or the mouse button, and the one open in the panel
  own: null, // the card the person has just changed: it goes to its new place at once
  sent: new Map(), // when each card was approved from this page, by its clock: the answer does not reshuffle Shipped in the middle of a trip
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
  if (S.needs && !needs(card)) return false;
  return says(card, S.search);
}
/** What the counter counts: it is up to the person, and somebody would hear the answer. */
export const needs = (card) => card.column === "you" && counts(card);
export function says(card, search) {
  const words = plain(search).split(/\s+/).filter(Boolean);
  if (!words.length) return true;
  const a = card.agent || {}, text = plain([card.title, card.note, card.project, a.name, a.model, a.modelName, a.step, machineOf(card), card.nextStep, card.waitingFor, card.assignee, card.proof, card.result, card.door?.name, ...(card.tags || []), ...Object.values(card.brief || {})].join(" "));
  return words.every((word) => text.includes(word));
}
const time = (iso) => Date.parse(iso) || 0;
const shipped = (card) => time(S.sent.get(card.id) || shippedAt(card));
/** When a card was shipped: when somebody approved it. A card from before there were approvals only says when it was finished. */
export const shippedAt = (card) => card.approvedAt || card.doneAt || card.updatedAt;
function cardsIn(id) {
  const list = [...S.cards.values()].filter((card) => lane(card) === id && matches(card));
  // What was approved together keeps the order it had in Ready.
  if (id === "done") return list.sort((a, b) => shipped(b) - shipped(a) || time(b.doneAt || b.updatedAt) - time(a.doneAt || a.updatedAt) || (a.id < b.id ? -1 : 1));
  // What just got ready lands on top, where its arrival is seen. The card in use keeps its place meanwhile: see `steady`.
  if (id === "ready") return list.sort((a, b) => time(b.doneAt || b.updatedAt) - time(a.doneAt || a.updatedAt) || (a.id < b.id ? -1 : 1));
  const day = today(), rank = new Map(list.map((card) => [card, id === "working" ? company(card) : card.column === "you" ? urgency(card, day) : "9"])), order = (a, b) => (rank.get(a) === rank.get(b) ? 0 : rank.get(a) < rank.get(b) ? -1 : 1);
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
/** In Working, who works goes first, so the work is in sight however many wait for the person. Then who asks, who has an agent, and the rest. */
function company(card) {
  if (card.column === "working" && works(card, card.agent?.state)) return "0";
  if (needs(card)) return "1";
  return card.agent ? "2" : "3";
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
  for (const [id, r] of nodes.columns) for (const el of [...r.list.children]) { const card = S.cards.get(el.dataset.id); if (card && lane(card) === id) cardNode(card); }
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
/** What a waiting card waits for. The lane does not say it any more, so the card always does. Where nobody set up the space, a missing name is not pointed out. */
export function waitOf(card) {
  if (card.column !== "waiting") return null;
  if (card.waitingFor) return { text: t("waitingFor", { name: card.waitingFor }) };
  if (!card.readOnly && S.rules[card.space]?.owner && !card.reason) return { text: t("waitingWho"), unknown: true };
  return { text: reasonName(card.reason) || agentStateName("waiting") };
}
/** How far the agent says it is, from 0 to 100. Null when it did not say: the page never guesses. */
export function progressOf(card) {
  const n = card.agent?.progress;
  return typeof n === "number" && n >= 0 && n <= 100 ? Math.round(n) : null;
}
const began = new Map(); // when this page saw an agent start on a card, for a server that does not say since when
const startKey = (card) => card.id + " " + card.agent?.id;
export function startedNow(card) { if (card.agent && !began.has(startKey(card))) began.set(startKey(card), new Date(now()).toISOString()); }
/** Since when the agent is on the card, or null when nobody knows. */
export const sinceOf = (card) => (card.agent ? card.agent.since || began.get(startKey(card)) || null : null);
/** For how long, in words, from a moment on. Empty when it is unknown. */
const forHowLong = (since, short) => { const ms = since ? now() - time(since) : NaN; return Number.isNaN(ms) || !since ? "" : ms < 60000 ? t("justStarted") : short ? span(ms) : t("workingFor", { time: span(ms) }); };
/** What came out of a card that is finished, in a few words: what the agent said, else the start of the proof, else what was merged. */
export function resultOf(card) {
  const cut = (text) => { const words = text.replace(/\s+/g, " ").trim(); return [...words].length > 60 ? [...words].slice(0, 59).join("").trimEnd() + "…" : words; };
  if (typeof card.result === "string" && card.result.trim()) return { text: cut(card.result) };
  if (card.proof && !isLink(card.proof)) return { text: cut(card.proof), proof: true };
  const merged = (card.pulls || []).filter((pull) => pull.state === "merged").length;
  if (merged) return { text: t("pullsMerged", { n: merged }) };
  return { text: t("finishedAt", { when: lately(card.doneAt || card.updatedAt, now()) }), plain: true };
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
const PULLS = 3; // links to pull requests on a closed card
function fillCard(node, card) {
  const agent = card.agent, where = lane(card), alert = asks(card) && !card.lostSince, reason = !card.lostSince && reasonName(card.reason), machine = machineOf(card);
  const since = where === "done" ? shippedAt(card) : card.doneAt || card.updatedAt;
  const top = h("div", { class: "card-top" },
    needs(card) && h("span", { class: "flag" }, icon("you"), h("span", { text: t("colYou") })),
    many() && S.space === null && h("span", { class: "space", text: spaceName(card.space) }),
    card.project && h("span", { class: "project", text: card.project }),
    h("span", { class: "at" }, machine && h("span", { class: "machine", text: machine }), h("time", { datetime: since, title: when(since) })),
    agent && h("span", { class: "who" }, h("span", { class: "who-name", text: agent.name }), " ", agent.modelName && agent.modelName !== agent.name && h("span", { class: "who-model", text: agent.modelName })));
  const open = h("button", { type: "button", class: "card-open", data: { part: "open" }, "aria-haspopup": "dialog", text: card.title, on: { click: () => act.open(card.id) } });
  const parts = [top, h("h3", {}, open)];
  if (card.lostSince) parts.push(h("p", { class: "reason", data: { reason: "lost" } }, icon("plug"), h("span", { text: lostText(card) })));
  // In Waiting, the line of what it waits for says the same.
  if (reason && where !== "done" && where !== "ready" && !(card.column === "waiting" && card.reason === "background")) parts.push(h("p", { class: "reason", data: { reason: card.reason } }, icon(REASON_ICON[card.reason]), h("span", { text: reason })));
  parts.push(...whyLines(card));
  const step = stepOf(card), due = dueOf(card), tags = tagsOf(card), rest = tags.slice(TAGS), others = rest.length > 0 && t("tagsLeft", { n: rest.length, tags: listed(rest) });
  const live = where === "working" || where === "next", busy = where === "working" && agent && works(card, agent.state) && !alert, done = progressOf(card);
  if (step && live) parts.push(h("p", { class: "step", text: step }));
  // A bar only for what the agent said. Otherwise the card says for how long, which the page does know.
  if (busy && done !== null) parts.push(h("p", { class: "progress" }, h("progress", { class: "gauge", max: 100, value: done, "aria-label": t("progressOf", { n: done }) }), h("span", { class: "progress-n", "aria-hidden": "true", text: t("percent", { n: done }) })));
  else if (busy) parts.push(h("p", { class: "effort" }, icon("working"), h("span", { class: "effort-text", data: { since: sinceOf(card) || "" } })));
  if (card.nextStep && live) parts.push(h("p", { class: "step", text: t("nextIs", { step: card.nextStep }) }));
  const result = (where === "ready" || where === "done") && resultOf(card);
  const outcome = result && h("p", { class: "result", data: { plain: String(!!result.plain) } }, icon(where === "ready" ? "ready" : "shipped"), h("span", { text: result.text }));
  if (outcome && where === "ready") parts.push(outcome);
  const small = [
    card.for === "agent" && card.column === "next" && h("li", {}, icon("working"), h("span", { text: t("forAgents") })),
    due && h("li", { class: "due", data: { late: String(due.late) } }, icon(due.late ? "failed" : "day"), h("span", { text: due.text })),
    card.assignee && h("li", { title: t("inCharge", { name: card.assignee }) }, icon("person"), h("span", { class: "sr", text: t("inCharge", { name: card.assignee }) }), h("span", { "aria-hidden": "true", text: card.assignee })),
    ...tags.slice(0, TAGS).map((tag) => h("li", { class: "tagged", title: t("tagged", { tag }) }, h("span", { text: tag }))),
    rest.length > 0 && h("li", { class: "tagged tags-left", title: others, on: { click: () => act.open(card.id) } }, h("span", { "aria-hidden": "true", text: "+" + rest.length }), h("span", { class: "sr", text: others })),
    card.door && h("li", { class: "from-door" }, icon("door"), h("span", { class: "sr", text: t("doorCame", { name: card.door.name }) + " " }), h("span", { "aria-hidden": "true", text: card.door.name }), h("span", { class: "times", text: t("doorTimes", { n: card.door.times }) })),
    card.comments && h("li", { class: "talked" }, icon("comment"), h("span", { "aria-hidden": "true", text: card.comments }), h("span", { class: "sr", text: t("commentCount", { n: card.comments }) })),
  ].filter(Boolean);
  // The proof in words shows once: as the result, when nothing shorter was said.
  if (card.proof && !isLink(card.proof) && !(result && result.proof)) parts.push(h("p", { class: "step", text: t("proofIs", { proof: card.proof }) }));
  if (small.length) parts.push(h("ul", { class: "card-more" }, ...small));
  const foot = outcome && where === "done" ? [outcome] : [], pulls = card.pulls || []; // in Shipped it shares the line with the way back, so the lane stays short
  for (const pull of pulls.slice(0, PULLS)) {
    const link = externalLink(pull.url, { class: "chip", data: { pull: pull.state || "unknown" }, "aria-label": `${t("pull")} ${pullLabel(pull)}, ${t("newTab")}` }, icon("pull"), h("span", { text: pullLabel(pull) }));
    if (link) foot.push(link);
  }
  if (pulls.length > PULLS) foot.push(h("span", { class: "chip more-pulls", title: t("pullsLeft", { n: pulls.length - PULLS }) }, h("span", { "aria-hidden": "true", text: "+" + (pulls.length - PULLS) }), h("span", { class: "sr", text: t("pullsLeft", { n: pulls.length - PULLS }) })));
  const link = externalLink(card.link, { class: "chip", "aria-label": `${linkName(card)}: ${card.title}, ${t("newTab")}` }, icon("out"), h("span", { text: t(card.source === "t3" ? "conversation" : "link") }));
  if (link) foot.push(link);
  const proof = externalLink(linkIn(card.proof), { class: "chip", "aria-label": `${t("openProof")}: ${card.title}, ${t("newTab")}` }, icon("done"), h("span", { text: t("fieldProof") }));
  if (proof) foot.push(proof);
  const over = card.column === "done";
  const finish = !card.readOnly && settles(card) && h("button", {
    type: "button", class: over ? "chip act" : "stamp", data: { part: "done" }, "aria-label": `${t(over ? "reopen" : "complete")}: ${card.title}`, title: t(over ? "reopen" : "complete"),
    on: { click: () => act.toggleDone(card.id) },
  }, icon(over ? "retry" : "done"));
  // What is said and linked wraps on the left. The one thing to press holds the end of the line, so it never gets a line to itself
  // below the rest: in Ready that is the approval, and the way back is in the panel; in Shipped it is the way back.
  // Approving is saying that the person saw it. It changes nothing in a conversation, so a mirror takes it too.
  const press = where === "ready" ? settles(card) && h("button", { type: "button", class: "button strong approve", data: { part: "approve" }, "aria-label": `${t("approve")}: ${card.title}`, on: { click: () => act.approve([card.id]) } }, icon("done"), h("span", { text: t("approve") })) : over && finish;
  if (foot.length || press) parts.push(h("div", { class: "card-foot" }, h("div", { class: "card-links" }, ...foot), press));
  if (finish && !over) parts.push(finish); // where the seal lands once it is done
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
  else if (r.owner !== card.agent.id || !r.el.contains(r.character)) { // another agent, or its piece went home by itself and it is back
    unseat(r);
    r.owner = card.agent.id;
    r.character = create(kindFor(card.agent.own), { size: pieceSize() });
    quiet(r.character);
    seat(r.el, r.character);
  }
  const where = lane(card), alert = asks(card) && !card.lostSince;
  if (r.character && present) {
    r.character.dataset.state = agentState(card.agent.state);
    // The piece calls: the mark over its head goes red. Not a pose of its own, so the state underneath stays true.
    if (alert) r.character.dataset.ask = ""; else delete r.character.dataset.ask;
  }
  if (!acting) {
    const stamp = r.el.dataset.blOutcome;
    // The seal is the approval: what is only ready does not have it yet.
    if (where === "done") { if (stamp !== "done") mark(r.el, "done"); } else if (stamp === "done") clearMark(r.el);
  }
  const sig = JSON.stringify([card, many() && S.space === null && spaceName(card.space), machineOf(card), dueOf(card), card.missing && missingNames(card), waitOf(card), tagsOf(card), settles(card) || S.rules[card.space].owner, sinceOf(card)]);
  if (sig !== r.sig) { r.sig = sig; fillCard(r.body, card); }
  r.el.dataset.column = where;
  // A conversation is moved where it lives. Out of Ready it goes like any card: that is the approval.
  r.el.classList.toggle("movable", settles(card) && (!card.readOnly || where === "ready"));
  r.el.classList.toggle("lost", !!card.lostSince);
  r.el.classList.toggle("alert", alert);
  r.el.classList.toggle("needs", needs(card));
  clocks(r.el);
  return r.el;
}
/** The texts that depend on the clock: how long ago, and for how long. */
function clocks(el) {
  const stamp = el.querySelector("time"), effort = el.querySelector(".effort-text");
  if (stamp) stamp.textContent = ago(stamp.dateTime, now());
  if (effort) { const text = forHowLong(effort.dataset.since) || agentStateName("working"); if (effort.textContent !== text) effort.textContent = text; }
}
export const cardEl = (id) => { const r = nodes.cards.get(id); return r && r.el.isConnected ? r.el : null; };
export const cardCharacter = (id) => { const r = nodes.cards.get(id); return r ? r.character : null; };
/** Whose piece is on the card, also while a gesture keeps it there after the agent left. */
export const cardOwner = (id) => nodes.cards.get(id)?.owner ?? null;
/** Pieces are smaller where columns are narrow. */
const pieceSize = () => (innerWidth >= 1800 ? 96 : innerWidth >= 1000 && innerWidth < 1400 ? 56 : 72);
/** The rectangle when any part of it can be seen, otherwise null. */
export function seen(el) {
  if (!el || !el.isConnected) return null;
  const r = el.getBoundingClientRect();
  return r.width && r.bottom > 0 && r.top < innerHeight && r.right > 0 && r.left < innerWidth ? r : null;
}

const PEEK = 92; // how much of a card that starts out of sight shows at the edge of the window
/** Where the trip of a card starts, or ends: its place, or the edge of the window in its lane when it is above or below what is in sight,
 *  or not on the page yet. Null where the lane itself is not on the screen. */
export function comesFrom(id, where) {
  const el = cardEl(id), r = el && el.getBoundingClientRect(), box = !r?.width && nodes.columns.get(where)?.el.getBoundingClientRect();
  const at = r?.width ? r : box?.width ? { left: box.left + 10, top: innerHeight, width: box.width - 20, height: 120 } : null;
  if (!at || at.right <= 0 || at.left >= innerWidth) return null;
  if (at.bottom > 0 && at.top < innerHeight) return at;
  return { left: at.left, top: at.top >= innerHeight ? innerHeight - PEEK : PEEK - at.height, width: at.width, height: at.height, edge: true };
}

// ---------- columns ----------
function columnNode(column) {
  let r = nodes.columns.get(column.id);
  if (r) return r;
  const count = h("span", { class: "count" }), list = h("ul", { class: "list" }), empty = h("p", { class: "quiet" });
  const calls = h("span", { class: "calls", hidden: true }); // how many in here are up to the person, also below what is in sight
  const more = h("button", { type: "button", class: "button more", hidden: true, on: { click: () => { S.more[column.id] = column.id === "done" ? Infinity : (S.more[column.id] || PAGE) + PAGE; render(); } } });
  const all = column.id === "ready" && h("button", { type: "button", class: "button strong approve-all", hidden: true, on: { click: () => act.approve(cardsIn("ready").filter(settles).map((card) => card.id)) } });
  const el = h("section", { class: "column", id: "column-" + column.id, data: { column: column.id }, "aria-labelledby": "head-" + column.id },
    h("div", { class: "column-head" },
      h("h2", { id: "head-" + column.id, tabindex: "-1" }, icon(column.id), h("span", { text: t(column.name) }), count, calls),
      all,
      column.id === "done" && h("button", { type: "button", class: "plain stored-open", "aria-haspopup": "dialog", on: { click: () => act.archived() } }, icon("archive"), h("span", { text: t("archive") }))),
    list, empty, more);
  const tabCount = h("span", { class: "tab-count" });
  const tab = h("button", { type: "button", class: "tab", data: { view: column.id }, on: { click: () => show(column.id) } }, icon(column.id), h("span", { text: t(column.name) }), tabCount);
  byId("tabs").append(tab);
  nodes.columns.set(column.id, (r = { el, count, calls, all, list, empty, more, tab, tabCount }));
  return r;
}
/** On a phone one column shows at a time. */
export function show(id) {
  S.view = id;
  document.body.dataset.view = id;
  for (const [key, r] of nodes.columns) r.tab.setAttribute("aria-current", String(key === id));
}
const MOVING = ["next", "working", "ready"]; // where news changes the order
function renderColumns() {
  if (S.pressed) return refill();
  const els = [], on = document.activeElement?.closest(".card")?.dataset.id;
  waits = false;
  for (const column of LANES) {
    const r = columnNode(column), sorted = cardsIn(column.id), cards = MOVING.includes(column.id) ? steady(sorted, r.list) : sorted;
    // A card with the keyboard on it stays on the page, however many go before it.
    const limit = Math.max(S.more[column.id] || (column.id === "done" ? FEW : PAGE), MOVING.includes(column.id) ? cards.findIndex((x) => x.id === on) + 1 : 0);
    // A card on a trip is out of the flow, and the choreography keeps its place with a slot just before it.
    reconcile(r.list, cards.slice(0, limit).map(cardNode).flatMap((el) => (el.previousSibling?.className === "bl-slot" ? [el.previousSibling, el] : [el])));
    r.list.hidden = !cards.length;
    const n = cards.filter(counts).length, mine = cards.filter(needs).length;
    r.count.textContent = r.tabCount.textContent = n;
    r.count.setAttribute("aria-label", t("count", { n }));
    r.count.setAttribute("role", "img");
    r.tabCount.dataset.zero = String(!n);
    r.tab.dataset.calls = String(mine > 0);
    r.calls.hidden = !mine;
    if (r.calls.dataset.n !== String(mine)) { r.calls.dataset.n = mine; redraw(r.calls, icon("you"), h("span", { "aria-hidden": "true", text: String(mine) }), h("span", { class: "sr", text: t("callsYou", { n: mine }) })); }
    if (r.all) {
      const can = cards.filter(settles).length;
      r.all.hidden = !can;
      if (r.all.dataset.n !== String(can)) { r.all.dataset.n = can; r.all.textContent = t("approveAll", { n: can }); r.all.setAttribute("aria-label", t("approveAllOf", { n: can })); }
    }
    r.empty.hidden = !!cards.length;
    r.empty.textContent = t(S.search.trim() || S.agent || S.needs ? "emptySearch" : column.empty);
    r.more.hidden = cards.length <= limit;
    r.more.textContent = column.id === "done" ? t("seeAll", { n: cards.length }) : t("showMore", { n: Math.min(PAGE, cards.length - limit) });
    els.push(r.el);
  }
  const columns = byId("columns");
  delete columns.dataset.opening;
  reconcile(columns, els);
  for (const [id, r] of nodes.cards) if (!S.cards.has(id)) { r.el.remove(); nodes.cards.delete(id); }
}
/** Before the board answers: the four lanes are there, with the shape of what is to come. */
function renderOpening() {
  const columns = byId("columns");
  if (columns.dataset.opening || columns.querySelector(".failed")) return;
  columns.dataset.opening = "true";
  const ghost = (n) => h("li", { class: "ghost", data: { n: String(n) }, "aria-hidden": "true" });
  columns.replaceChildren(h("p", { class: "sr", role: "status", id: "loading", text: t("loading") }), ...LANES.map((column, at) => h("section", { class: "column", data: { column: column.id }, "aria-hidden": "true" },
    h("div", { class: "column-head" }, h("h2", {}, icon(column.id), h("span", { text: t(column.name) }))), h("ul", { class: "list" }, ...Array.from({ length: [3, 2, 1, 2][at] }, (_, n) => ghost(n))))));
}

// ---------- the crew ----------
const HOME = 40, RING = 52, RADIUS = 22, AROUND = 2 * Math.PI * RADIUS; // the piece at home, and the ring around its place
const ROWS = 6; // up to this many, each gets a line that says what it is doing
/** What the list says about an agent: the same words, icon and color as its card. */
function standing(agent) {
  const card = S.cards.get(agent.card), state = agentState(agent.state);
  if (card && card.lostSince) return { sign: "plug", text: t("machineLost"), alert: false, last: true };
  if (card && card.column === "you" && state !== "away") return { sign: REASON_ICON[card.reason] || "you", text: reasonName(card.reason) || columnName("you"), short: t(card.reason === "failed" ? "crewFailed" : "crewAsks"), alert: true };
  return { sign: state, text: agentStateName(state), alert: false };
}
/** The conversation of an agent that came from T3 Code. Many share a name and a model, so its title is what tells them apart. */
const conversationOf = (agent) => { const card = S.cards.get(agent.card); return card && card.source === "t3" ? card.title : null; };
const calledAs = (agent) => conversationOf(agent) ?? String(agent.name);
/** Where the piece of an agent is at home, when that can be seen: a trip to a card starts here, and the way back ends here. In a
 *  long crew its place may be further along the list: then it is the edge of the list, on that side. */
export function agentSpot(id) {
  const r = nodes.agents.get(id), ring = r && seen(r.ring), list = byId("agent-list").getBoundingClientRect();
  if (!ring || !list.width) return null;
  const x = Math.min(Math.max(ring.left, list.left), list.right - ring.width), y = Math.min(Math.max(ring.top, list.top), list.bottom - ring.height);
  return x === ring.left && y === ring.top ? ring : { left: x, top: y, width: ring.width, height: ring.height };
}
/** Who is at work first, by name, so that the work is in sight however many ask. Then who asks, who is away, and who cannot be
 *  reached. Starting or finishing a card changes nobody's place: only the ring says it. */
const crewRank = (agent) => { const s = standing(agent); return s.last ? 4 : agentState(agent.state) === "away" ? 3 : s.alert ? 2 : 1; };
let crewOrder = []; // as it was drawn last
let pointed = null; // the agent under the mouse or the keyboard
function renderAgents() {
  const called = (agent) => nodes.agents.get(agent.id)?.called ?? calledAs(agent); // another title does not change its place
  const all = [...S.agents.values()].filter(here), sorted = all.sort((a, b) => crewRank(a) - crewRank(b) || called(a).localeCompare(called(b)) || (a.id < b.id ? -1 : 1));
  // While a piece is on its way the places stay as they are: it left from one, or is headed for one.
  const still = S.acting.size + S.homing.size > 0, known = new Set(crewOrder), by = new Map(sorted.map((agent) => [agent.id, agent]));
  const order = still ? [...crewOrder.filter((id) => by.has(id)).map((id) => by.get(id)), ...sorted.filter((agent) => !known.has(agent.id))] : sorted;
  crewOrder = order.map((agent) => agent.id);
  const calls = order.filter((agent) => standing(agent).alert), list = S.needs ? calls : order, focused = document.activeElement;
  // While a piece is on a card in a lane, or on its way back, its place here keeps the ring and says how far it is.
  const out = new Set([...[...nodes.cards.values()].filter((r) => r.owner && r.character && r.el.isConnected && r.el.contains(r.character)).map((r) => r.owner), ...S.homing]);
  // Who stopped a moment ago and may go on still counts as working, as long as its card does: the ring and the words say the same.
  const lingers = new Map([...S.cards.values()].filter((card) => card.stays && card.agent).map((card) => [card.agent.id, card]));
  const rows = list.length <= ROWS;
  const els = list.map((agent) => {
    let r = nodes.agents.get(agent.id);
    if (!r) {
      const name = h("span", { class: "agent-name" }), state = h("span", { class: "agent-state" }), doing = h("span", { class: "agent-doing" }), inside = h("span", { class: "ring-in" });
      const arc = draw("circle", { class: "ring-arc", cx: RING / 2, cy: RING / 2, r: RADIUS, transform: `rotate(-90 ${RING / 2} ${RING / 2})`, "stroke-dasharray": `0 ${AROUND.toFixed(1)}` });
      const ring = h("span", { class: "ring" }, draw("svg", { class: "ring-art", viewBox: `0 0 ${RING} ${RING}`, "aria-hidden": "true", focusable: "false" }, draw("circle", { class: "ring-track", cx: RING / 2, cy: RING / 2, r: RADIUS }), arc), inside);
      const button = h("button", { type: "button", class: "agent", data: { agent: agent.id }, on: { click: () => { S.agent = S.agent === agent.id ? null : agent.id; render(); inSight(); } } }, ring, name, state, doing);
      nodes.agents.set(agent.id, (r = { el: h("li", {}, button), button, ring, arc, inside, character: null, called: calledAs(agent), name, state, doing, about: "" }));
    }
    const state = agentState(agent.state), now = standing(agent), linger = agent.stays ? lingers.get(agent.id) : null, on = S.cards.get(agent.card) || linger, machine = on && machineOf(on);
    const works = !now.alert && !now.last && !agent.lostSince && (agent.state === "working" || !!linger);
    const away = out.has(agent.id), done = on && works ? progressOf(on) : null, since = on && works ? forHowLong(sinceOf(on)) : "", brief = on && works ? forHowLong(sinceOf(on), true) : "";
    // The ring: an arc for what the agent said, dots when it works and nobody knows how far, and a plain line otherwise.
    const kind = now.alert ? "ask" : now.last ? "lost" : works ? (done === null ? "unknown" : "known") : state;
    r.ring.dataset.ring = kind;
    r.arc.setAttribute("stroke-dasharray", `${(((done ?? 0) / 100) * AROUND).toFixed(1)} ${AROUND.toFixed(1)}`);
    // While it is out on a card its place keeps only its shape, flat and still: a row of rings still says who is who, and nobody takes it for a second piece.
    if (!r.character) { r.character = create(kindFor(agent.own), { size: HOME }); quiet(r.character); r.inside.replaceChildren(r.character); }
    r.ring.dataset.out = String(away);
    r.character.dataset.state = away ? "idle" : state;
    if (now.alert && !away) r.character.dataset.ask = ""; else delete r.character.dataset.ask;
    r.el.classList.toggle("busy", works);
    r.button.classList.toggle("alert", now.alert);
    const title = conversationOf(agent), name = title ?? agent.name;
    r.button.classList.toggle("conversation", title !== null);
    r.name.textContent = name;
    // The ring says that it works, so the line says how far, or for how long, or at least that it does.
    const fact = now.alert ? now.short : now.last ? now.text : works ? (done !== null ? t("percent", { n: done }) : brief || agentStateName("working")) : now.text;
    r.state.dataset.known = String(works && done !== null);
    if (r.state.textContent !== fact) r.state.textContent = fact;
    // What it is doing: its own words, else the card it is on. A conversation is its own card, so there it is who is in it.
    const step = title === null ? agent.step || "" : [agent.name, agent.modelName].filter(Boolean).join(" · "), doing = step || (title === null && on && works ? on.title : "");
    if (r.doing.textContent !== doing) r.doing.textContent = doing;
    r.doing.hidden = !doing;
    r.about = [name, fact, doing].filter(Boolean).join(" · ");
    const how = [now.text, done !== null && t("progressOf", { n: done }), since].filter(Boolean).join(", ");
    r.button.title = [name, machine, how, step].filter(Boolean).join(" · ");
    r.button.setAttribute("aria-pressed", String(S.agent === agent.id));
    r.button.setAttribute("aria-label", t(title === null ? "agentFilter" : "conversationFilter", { name: [name, machine].filter(Boolean).join(", "), state: how }) + (doing ? " " + doing : ""));
    return r.el;
  });
  const box = byId("agent-list");
  box.dataset.rows = String(rows);
  reconcile(box, els);
  if (focused !== document.activeElement && focused.isConnected) focused.focus({ preventScroll: true }); // changing place takes the keyboard off it
  for (const [id] of nodes.agents) if (!S.agents.has(id)) nodes.agents.delete(id);
  byId("agents-none").hidden = !!list.length;
  byId("agents").classList.toggle("none", !list.length);
  // One line that stays on top however long the crew is: how many of them ask, and a press leaves only those on the board.
  const line = byId("crew-calls"), n = calls.length;
  line.hidden = !n && !S.needs;
  if (line.dataset.n !== String(n)) { line.dataset.n = n; redraw(line, icon("you"), h("span", { class: "crew-calls-n", "aria-hidden": "true", text: String(n) }), h("span", { class: "crew-calls-text", text: t("crewCalls", { n }) })); }
  line.setAttribute("aria-pressed", String(S.needs));
  // What they are busy with, in words, where a place in a grid has no room for it.
  const working = order.filter((agent) => agentState(agent.state) === "working" && !standing(agent).alert && !standing(agent).last).length;
  const about = byId("crew-about"), shown = nodes.agents.get(pointed && S.agents.has(pointed) ? pointed : S.agent), words = shown && list.some((agent) => nodes.agents.get(agent.id) === shown) ? shown.about : t("crewSum", { n: working, of: order.length });
  about.hidden = rows || !list.length;
  about.dataset.one = String(!!shown);
  if (about.textContent !== words) about.textContent = words;
  crewEdges();
}
/** A long crew scrolls. The edge it goes on past fades, and a number says how many are beyond it. */
function crewEdges() {
  const box = byId("agent-list"), more = byId("crew-more"), across = box.scrollWidth > box.clientWidth + 1, view = box.getBoundingClientRect();
  // Someone cut by more than a third is out of sight: the name is what goes first.
  const past = [...box.children].filter((li) => { const r = li.getBoundingClientRect(); return across ? r.right - view.right > r.width / 3 : r.bottom - view.bottom > r.height / 3; }).length;
  const before = across ? box.scrollLeft > 2 : box.scrollTop > 2;
  const left = across ? box.scrollWidth - box.clientWidth - box.scrollLeft : box.scrollHeight - box.clientHeight - box.scrollTop;
  box.dataset.past = String(left > 2);
  box.dataset.before = String(before);
  more.hidden = !past;
  const text = "+" + past;
  if (more.textContent !== text) { more.textContent = text; more.title = t("crewMore", { n: past }); }
}
/** On a phone one lane shows at a time: when a filter leaves the one in sight empty, the first lane with something in it shows. */
function inSight(best) {
  if (!isPhone() || !(S.needs || S.agent) || (!best && cardsIn(S.view).length)) return;
  const first = LANES.find((x) => x.id === best && cardsIn(best).length) || LANES.find((x) => cardsIn(x.id).length);
  if (first) show(first.id);
}
/** Leaves on the board only what needs the person, or everything again. `best`: the lane to show first on a phone. */
function onlyNeeds(on, best) { S.needs = on; render(); inSight(best); }

// ---------- what is going on, in four numbers ----------
const STATS = ["shipped", "working", "ready", "you"];
function renderStats() {
  const el = byId("stat-list"), cards = [...S.cards.values()].filter(here), midnight = new Date().setHours(0, 0, 0, 0) + S.skew;
  const n = {
    shipped: cards.filter((card) => lane(card) === "done" && time(card.approvedAt || card.doneAt) >= midnight).length, // the day somebody approved it
    working: cards.filter((card) => card.column === "working" && works(card, card.agent?.state) && counts(card)).length,
    ready: cards.filter((card) => lane(card) === "ready").length,
    you: cards.filter(needs).length,
  };
  if (S.needs && !n.you) S.needs = false; // nothing is left of what was asked for
  if (!el.children.length) {
    el.append(...STATS.map((id) => {
      const inside = [h("span", { class: "stat-n" }), h("span", { class: "stat-name", text: t("stat_" + id) })];
      // Only this one is something to press: it leaves on the board what is up to the person.
      return h("li", { data: { stat: id } }, id === "you" ? h("button", { type: "button", class: "stat", id: "needs", "aria-pressed": "false", on: { click: () => onlyNeeds(!S.needs) } }, ...inside) : h("div", { class: "stat" }, ...inside));
    }));
  }
  for (const li of el.children) {
    const id = li.dataset.stat, number = li.querySelector(".stat-n"), text = S.loaded ? String(n[id]) : "–";
    if (number.textContent !== text) number.textContent = text;
    li.dataset.some = String(S.loaded && n[id] > 0);
  }
  const button = byId("needs");
  button.setAttribute("aria-pressed", String(S.needs));
  button.disabled = !n.you && !S.needs;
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
  el.hidden = !agent && !S.needs;
  const words = agent ? t(conversationOf(agent) === null ? "agentFiltered" : "conversationFiltered", { name: calledAs(agent) }) + (S.needs ? " · " + t("needsFiltered") : "") : S.needs ? t("needsFiltered") : "";
  // One button for both: it stays through a redraw, with the listener it got first.
  once("filter", words, () => redraw(el, ...(words ? [h("span", { text: words }), h("button", { type: "button", class: "button", text: t("showAll"), on: { click: () => { S.agent = null; S.needs = false; render(); byId("board").focus(); } } })] : [])));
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
/** The shape of the board again, for another try at opening it. */
export function opening() { const columns = byId("columns"); delete columns.dataset.opening; columns.replaceChildren(); render(); }
export function render() {
  if (!S.loaded) { renderTop(); renderStats(); renderOpening(); drawPulse(byId("pulse"), undefined, now()); return; }
  const active = document.activeElement, card = active && active.closest(".card"), id = card && card.dataset.id, part = id && active.dataset.part;
  const before = new Map(), held = inUse(), kept = held && held !== S.own ? cardEl(held) : null, spot = kept?.getBoundingClientRect().top, place = kept?.parentNode;
  if (S.glide) for (const [key, r] of nodes.cards) { const rect = seen(r.el); if (rect) before.set(key, [rect, r.el.parentNode]); }
  // The crew comes after the lanes: whose piece is on a card is not at home.
  renderStats(); renderFilter(); renderTop(); renderBar(); renderResting(); renderStored(); renderColumns(); renderAgents(); drawPulse(byId("pulse"), S.pulse, now());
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
  for (const r of nodes.cards.values()) clocks(r.el);
  if (S.loaded) { renderStats(); renderAgents(); drawPulse(byId("pulse"), S.pulse, now()); } // for how long, and what was shipped today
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
/** A notice that leaves by itself. With `action` it has one thing to press. With `focus` the keyboard goes to that button, and the
 *  notice stays for as long as the keyboard or the mouse is on it; when it leaves, or on Escape, the keyboard goes to `back()`. */
export function toast(text, { bad = false, action = null, focus = false, back = null } = {}) {
  const el = h("div", { class: "toast" + (bad ? " bad" : ""), role: bad ? "alert" : "status" }, icon(bad ? "failed" : "done"), h("span", { text }));
  const button = action && h("button", { type: "button", class: "button", text: action.name, on: { click: () => { el.remove(); action.run(); } } });
  const leave = () => { const had = el.contains(document.activeElement); el.remove(); if (had) (back?.() || byId("board")).focus({ preventScroll: true }); };
  const end = () => { if (el.isConnected && el.matches(":focus-within, :hover")) timer = setTimeout(end, 2000); else leave(); };
  if (button) { el.append(button); el.addEventListener("keydown", (event) => { if (event.key === "Escape") { event.stopPropagation(); clearTimeout(timer); leave(); } }); }
  // Inside the open dialog, otherwise the rest of the page is inert and the notice could not be reached.
  const place = document.querySelector("dialog[open]") || document.body, box = byId("toasts");
  if (box.parentNode !== place) place.append(box); // putting it where it already is would take the keyboard off an older notice
  byId("toasts").append(el);
  let timer = setTimeout(end, action ? 9000 : 5000);
  if (button && focus) button.focus({ preventScroll: true });
  return el;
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
    for (let i = columns.indexOf(card.parentNode) + step; i >= 0 && i < columns.length && !to; i += step) if (columns[i].children.length) { to = cardsOf(columns[i])[Math.min(at, cardsOf(columns[i]).length - 1)]; if (isPhone()) show(LANES[i].id); }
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
  for (const column of LANES) columnNode(column);
  show("next");
  byId("resting").addEventListener("click", () => act.resting(""));
  byId("crew-calls").addEventListener("click", () => onlyNeeds(!S.needs, "working")); // it counts agents, and that is where they are
  const crew = byId("agent-list"), point = (event) => { const id = event.type === "pointerleave" || event.type === "focusout" ? null : event.target.closest?.(".agent")?.dataset.agent ?? null; if (id !== pointed) { pointed = id; renderAgents(); } };
  for (const name of ["pointerover", "pointerleave", "focusin", "focusout"]) crew.addEventListener(name, point);
  let edging = 0;
  const edges = () => { cancelAnimationFrame(edging); edging = requestAnimationFrame(crewEdges); };
  crew.addEventListener("scroll", edges, { passive: true });
  addEventListener("resize", edges);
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
