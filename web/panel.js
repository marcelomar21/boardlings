// The side panel: a card, a new card, or the T3 Code connection. One <dialog>, so focus stays inside and Escape closes it.
import { h, icon, byId, memory, redraw, safeUrl, isLoopback, externalLink } from "/util.js";
import { t, when } from "/strings.js";
import { refusal, t3Notice } from "/said.js";
import { cardForm, field } from "/form.js";
import { rulesForm } from "/settings.js";
import { doorsView } from "/doors.js";
import { author, comments, history } from "/talk.js";
import { archive, proofOf, storable } from "/archive.js";
import { resting } from "/resting.js";
import { drawMachines, leaveForm, machineOf, lostText } from "/machines.js";
import { S, many, guest, settles, current, lane, spaceName, columnName, agentStateName, reasonName, pullLabel, linkName, stepOf, progressOf, toast, cardEl, whyLines, missingNames } from "/board.js";

let act = {}, view = null; // view: { kind: "card" | "new" | "finish" | "archive" | "resting" | "t3" | "rules" | "doors", id, ... }
const drawer = () => byId("drawer");
const button = (key, fn, extra = "") => h("button", { type: "button", class: "button " + extra, text: t(key), on: { click: fn } });

/** What to say when a write fails. */
export function explain(error) {
  if (!error || !("status" in error)) { console.error(error); return t("errOther"); }
  return refusal(error);
}

export function openWith(next, title, ...content) {
  const again = view && view.kind === "card" && view.id === next.id && !view.form && !next.form; // the same card, with nothing to type in
  view = next;
  const close = h("button", { type: "button", class: "button square", "aria-label": t("close"), title: t("close"), on: { click: () => leave() } }, icon("close"));
  const parts = [h("header", { class: "drawer-top" }, h("h2", { id: "drawer-head", text: title }), close), h("div", { class: "drawer-body" }, ...content)];
  if (again) redraw(drawer(), ...parts); else drawer().replaceChildren(...parts);
  if (!drawer().open) drawer().showModal();
}
function shut() { if (drawer().open) drawer().close(); }
/** Closes, unless there is unsaved text: then it asks first. */
function leave() {
  if (view && view.dirty && view.dirty()) return view.ask();
  shut();
}

// ---------- a card ----------
function facts(card) {
  const rows = [], add = (key, value) => { if (value) rows.push(h("dt", { text: t(key) }), h("dd", {}, value)); };
  add("fieldSpace", many() && spaceName(card.space));
  if (card.readOnly) { add("fieldColumn", columnName(lane(card))); add("fieldProject", card.project); add("machine", machineOf(card)); } // where it is on the page
  if (card.agent) { add("agent", card.agent.name); add("model", card.agent.modelName); add("state", lostText(card) || reasonName(card.reason) || agentStateName(card.agent.state)); add("step", stepOf(card)); add("fieldProgress", progressOf(card) !== null && card.column !== "done" && t("percent", { n: progressOf(card) })); }
  else add("state", lostText(card));
  if (card.door) { add("door", card.door.name); add("doorCount", String(card.door.times)); add("doorFirst", when(card.door.first)); add("doorLast", when(card.door.last)); add("doorRemoved", card.door.removed && String(card.door.removed)); }
  add("fieldResult", card.column === "done" && card.result);
  for (const pull of card.pulls || []) add("pull", externalLink(pull.url, {}, pullLabel(pull)));
  // Only where people have accounts. Without them the board does not know who it was.
  const by = (who) => who && author(who);
  add("created", when(card.createdAt)); add("createdBy", by(card.madeBy)); add("updated", when(card.updatedAt)); add("updatedBy", by(card.changedBy)); add(card.column === "resting" ? "stopped" : "finished", card.doneAt && when(card.doneAt)); add("approvedOn", lane(card) === "done" && card.approvedAt && when(card.approvedAt)); add("provedBy", by(card.provedBy));
  return h("dl", { class: "facts" }, ...rows);
}
const fold = (key, ...content) => h("details", { class: "fold" }, h("summary", { text: t(key) }), ...content);
/** What is ready waits for the person. The panel says so and has the approval, which a conversation takes too, and the way back for a
 *  card that is theirs to change. `unsaved()`: something typed would be lost, and the panel has said so. */
function verdict(card, unsaved = () => false) {
  if (lane(card) !== "ready" || !settles(card)) return [];
  const approve = h("button", { type: "button", class: "button strong", data: { part: "approve" }, on: { click: () => { if (unsaved()) return; shut(); act.approve([card.id]); } } }, icon("done"), h("span", { text: t("approve") }));
  const reopen = !card.readOnly && h("button", { type: "button", class: "button", data: { part: "reopen" }, on: { click: () => { if (unsaved()) return; shut(); act.move(card.id, "next"); } } }, icon("retry"), h("span", { text: t("reopen") }));
  return [h("p", { text: t("readyText") }), h("div", { class: "actions" }, approve, reopen)];
}
export function openNew() {
  const space = current(); // with all of them on the screen, the form asks
  const f = cardForm(null, async (values) => {
    const card = await act.create({ space, ...values });
    f.forget(); shut();
    toast(t(card.missing ? "addedDraft" : values.for === "agent" ? "addedQueue" : "added"));
  }, { places: space === null ? S.spaces : null, space, explain, shut });
  openWith({ kind: "new", form: f }, t("newCard"), f.form);
  f.title.focus();
}
/** `words`: what is already being looked for. */
export function openResting(words) {
  const list = resting(words, facts);
  openWith({ kind: "resting", list }, t("resting"), list.el);
  if (!matchMedia("(pointer: coarse)").matches) list.search.focus();
}
export function openCard(id) {
  const card = S.cards.get(id);
  if (!card) return;
  S.opened = id;
  const link = externalLink(card.link, { class: "button" }, icon("out"), h("span", { text: linkName(card) }), h("span", { class: "sr", text: ", " + t("newTab") }));
  if (card.readOnly) {
    const parts = [h("p", { class: "big-title", text: card.title }), card.note && h("p", { class: "note", text: card.note }), h("div", { class: "verdict" }, ...verdict(card)), link && h("div", { class: "actions" }, link), facts(card), h("p", { class: "hint", text: t(card.source !== "t3" ? "readOnly" : card.lostSince ? "mirrorLost" : "mirror") })];
    openWith({ kind: "card", id, sig: JSON.stringify(card) }, t("card"), ...parts.filter(Boolean));
    return;
  }
  const mine = { kind: "card", id, sig: JSON.stringify(card), version: card.version };
  const talk = comments(card, { ...said(card), write: (text) => act.comment(card, text), erase: (n) => act.uncomment(card, n), own: guest() });
  const past = card.source !== "demo" && history(card, said(card, "history")); // the example has none
  const f = cardForm(card, async () => {
    const current = S.cards.get(id) || card, changed = f.changes(), approves = f.approves();
    // A comment that was typed and not sent yet keeps the card open.
    const over = () => { f.settle(); if (!talk.dirty()) return shut(); f.refill(S.cards.get(id) || card); talk.focus(); };
    if (!Object.keys(changed).length) { over(); if (approves) act.approve([id]); return; }
    const now = await act.edit(id, changed, mine.version);
    mine.version = now.version;
    over();
    if (approves) return void act.approve([id]); // from Ready to Shipped: its notice says it, with the way back
    toast(now.missing ? t("draftNeeds", { what: missingNames(now) }) : t(current.missing && now.column === "next" ? "addedQueue" : "saved"));
  }, { space: card.space, explain, shut, extra: (ask) => [storable(card) && button("archiveIt", async () => {
    if (mine.dirty()) { f.notice.textContent = t("saveFirst"); return; }
    try { await act.archive(id); shut(); } catch (error) { f.notice.textContent = explain(error); }
  }), settles(card) && button("remove", () => ask("removeAsk", "remove", async () => {
    try { await act.remove(id); f.settle(); shut(); toast(t("removed")); } catch (error) { f.notice.textContent = explain(error); }
  }, "keep"), "danger push")].filter(Boolean) });
  const unsaved = () => { if (mine.dirty()) f.notice.textContent = t("saveFirst"); return mine.dirty(); };
  const why = h("div", { class: "why" }, ...whyLines(card)), proof = proofOf(card, { class: "button" }), ready = h("div", { class: "verdict" }, ...verdict(card, unsaved));
  const jump = card.comments && h("button", { type: "button", class: "plain jump", on: { click: () => talk.jump() } }, icon("comment"), h("span", { text: t("commentCount", { n: card.comments }) }));
  openWith(Object.assign(mine, { dirty: () => f.dirty() || talk.dirty(), ask: f.ask, form: f, talk, past, unsaved }), t("editCard"),
    ...[why, ready, card.door && h("p", { class: "standing outside" }, icon("door"), h("span", { text: t("doorText", { name: card.door.name }) })), jump, f.form, (link || proof) && h("div", { class: "actions" }, ...[proof, link].filter(Boolean)), talk.el, past && past.el, fold("about", facts(card))].filter(Boolean));
  if (!matchMedia("(pointer: coarse)").matches) f.title.focus(); // on a phone the keyboard would cover the card
}
const said = (card, what = "comments") => ({ read: () => act[what](card), explain });
/** The space asks what shows that a card is done. */
export function openFinish(id) {
  const card = S.cards.get(id);
  if (!card) return;
  S.opened = id;
  const text = h("textarea", { rows: 3, maxlength: 500 }), box = field("proof", "fieldProof", text, { hint: "fieldProofHint" }), problem = box.querySelector(".problem"), go = h("button", { class: "button strong", text: t("complete") });
  const ask = () => {
    const no = button("keepEditing", () => { foot.replaceChildren(go); text.focus(); });
    foot.replaceChildren(h("p", { class: "question", role: "alert", text: t("discardAsk") }), button("discard", shut, "danger"), no);
    no.focus();
  }, foot = h("div", { class: "actions" }, go);
  const form = h("form", { class: "form", novalidate: true, on: { submit: async (event) => {
    event.preventDefault();
    if (go.disabled) return;
    const proof = text.value.replace(/\s+/g, " ").trim();
    problem.textContent = proof ? "" : t("needProof");
    if (!proof) return text.focus();
    go.disabled = true;
    try { if (await act.finish(id, proof)) { text.value = ""; shut(); } else late(); } catch (error) { problem.textContent = explain(error); } finally { go.disabled = false; }
  } } }, h("p", { class: "big-title", text: card.title }), box, foot);
  /** Somebody else finished it first. What was typed stays, to be copied. */
  const late = () => { problem.textContent = t("finishedElsewhere"); };
  openWith({ kind: "finish", id, dirty: () => !!text.value.trim(), ask, late: () => { if (!go.disabled) late(); } }, t("finishCard"), form);
  text.focus();
}
/** Cards that were done and put away. `words`: what is already being looked for, in `space`. */
export function openArchive(words = "", space = current() || memory.get("last-space")) {
  if (!S.spaces.length) return;
  const drawer = archive(space, act, { explain, words });
  openWith({ kind: "archive", drawer }, t("archive"), drawer.el);
  if (!matchMedia("(pointer: coarse)").matches) drawer.search.focus();
}
/** What the space asks of its cards. Only the person changes it. */
export function openSettings() {
  if (!S.spaces.length) return; // the board did not open yet
  const f = rulesForm(current() || memory.get("last-space"), async (space, changes) => { await act.changeRules(space, changes); f.settle(); shut(); toast(t("saved")); }, { explain, shut, doors: openDoors });
  openWith({ kind: "rules", dirty: f.dirty, ask: f.ask }, t("spaceSettings"), f.form);
}
function openDoors(space) {
  const v = doorsView(act.doors(space), { explain, shut });
  openWith({ kind: "doors", dirty: v.dirty, ask: v.ask }, many() ? t("doorsOf", { name: spaceName(space) }) : t("doors"), v.el);
  drawer().querySelector(".drawer-top button").focus();
}
/** Something changed on the board. Text being typed is never replaced. `again`: all of it was read once more, and somebody may have another name now. */
export function refresh(again = false) {
  if (!view || !drawer().open) return;
  if (view.kind === "t3") { drawPlaces(); return drawT3(); }
  if (view.kind === "new") return view.form.rules();
  if (view.kind === "archive") return view.drawer.refresh(again);
  if (view.kind === "finish" && S.cards.get(view.id)?.column === "done") return view.dirty() ? view.late() : shut();
  if (view.kind === "resting") return view.list.draw();
  if (view.kind !== "card") return;
  const card = S.cards.get(view.id);
  if (!card) {
    if (view.form && view.dirty()) { view.form.notice.textContent = t(S.away.has(view.id) ? "awayElsewhere" : "goneElsewhere"); return; }
    if (!view.leaving) { shut(); }
    return;
  }
  const sig = JSON.stringify(card);
  if (view.form) view.form.rules();
  if (again && view.form) {
    view.talk.refresh(card, true);
    if (view.past) view.past.refresh(card, true);
  }
  if (sig === view.sig) return;
  view.sig = sig;
  if (!view.form) {
    const spot = drawer().contains(document.activeElement) && document.activeElement.tagName === "A" ? "a" : null;
    openCard(view.id);
    if (spot && !drawer().contains(document.activeElement)) drawer().querySelector(".drawer-body a")?.focus();
    return;
  }
  if (!again) {
    view.talk.refresh(card);
    if (view.past) view.past.refresh(card);
  }
  if (!view.form.dirty()) view.form.refill(card);
  else if (card.version !== view.version) view.form.notice.textContent = t("changedElsewhere");
  view.version = card.version; // the person was told, so the next save goes on top of this version
  redraw(drawer().querySelector(".facts"), ...facts(card).childNodes);
  redraw(drawer().querySelector(".why"), ...whyLines(card));
  redraw(drawer().querySelector(".verdict"), ...verdict(card, view.unsaved));
}

// ---------- T3 Code ----------
const HEAD = { not_found: "t3NotFound", found: "t3Found", connecting: "t3Connecting", connected: "t3Connected", lost: "t3Lost", expired: "t3Expired" };
const T3_ICON = { not_found: "search", found: "plug", connecting: "waiting", connected: "done", lost: "failed", expired: "failed" };
let approval = null; // the approval page, known only to the tab that asked for it
let blocked = false; // the browser did not open it
const drawPlaces = () => { const mine = view; return drawMachines(mine, () => view === mine, act, explain); };

export function openT3() {
  const leave = leaveForm(act, { explain, shut });
  openWith({ kind: "t3", key: null, leave, dirty: leave.dirty, ask: leave.ask }, t("t3Title"),
    h("div", { id: "t3-now" }),
    leave.el,
    h("section", { class: "places", id: "t3-places", hidden: true }),
    h("section", { class: "reads" },
      h("div", {}, h("h3", { text: t("t3ReadsHead") }), h("ul", { class: "yes" }, ...t("t3Reads").map((x) => h("li", {}, icon("done"), h("span", { text: x }))))),
      h("div", {}, h("h3", { text: t("t3NeverHead") }), h("ul", { class: "no" }, ...t("t3Never").map((x) => h("li", {}, icon("close"), h("span", { text: x }))))),
      h("div", { class: "local" }, h("p", { text: t("t3Local") }), h("p", { class: "hint", text: t("t3LocalBut") }))),
    h("p", { class: "hint legal", text: t("t3Legal") }));
  drawPlaces();
  drawT3();
}
async function run(work) {
  const box = byId("t3-now");
  view.busy = true;
  box.setAttribute("aria-busy", "true");
  for (const b of box.querySelectorAll("button")) b.disabled = true;
  let problem = "";
  try { problem = (await work()) || ""; }
  catch (error) { problem = explain(error); }
  if (!view || view.kind !== "t3") return problem && toast(problem, { bad: true });
  view.busy = false; view.key = null; view.problem = problem;
  drawT3();
  if (drawer().open && !drawer().contains(document.activeElement)) (byId("t3-now").querySelector("button, a, input") || drawer().querySelector("button")).focus();
}
function connect() {
  // Opened inside the click, before the wait, or the browser would block it as a pop-up.
  const tab = window.open("about:blank", "_blank");
  if (tab) tab.opener = null;
  run(async () => {
    try {
      const { url } = await act.t3Connect();
      if (!isLoopback(url) && !isHttps(url)) { if (tab) tab.close(); return t("t3BadUrl"); }
      if (tab) tab.location.replace(safeUrl(url));
      await act.reload(); // the news that it waits for the approval may come after this answer, and the link only shows from there on
      approval = safeUrl(url); blocked = !tab;
    } catch (error) { if (tab) tab.close(); throw error; }
  });
}
function codeHelp(open) {
  return h("details", { class: "code-help", open },
    h("summary", { text: t("t3CodeHead") }),
    h("ol", {}, h("li", { text: t("t3Code1") }), h("li", {}, t("t3Code2"), h("code", { tabindex: 0, text: "t3 auth pairing create --scope orchestration:read" }))),
    h("p", { text: t("t3Code3") }));
}
const isHttps = (value) => /^https:/.test(safeUrl(value) || "");
/** Ends the connection there is, and looks for T3 Code at another address. */
function askMove(origin) {
  const old = S.t3.origin, box = byId("t3-now").querySelector(".look"), stay = button("t3Stay", () => { view.key = null; drawT3(); byId("t3-now").querySelector(".elsewhere summary").focus(); });
  box.replaceChildren(h("p", { class: "question", role: "alert", text: t("t3MoveAsk", { new: origin, old }) }), h("div", { class: "actions" }, button("t3Move", () => run(async () => {
    await act.t3Find(origin, true);
    view.moved = S.t3.code === "revoke_there";
    if (view.moved) return t("t3OldLeft", { old });
  }), "danger"), stay));
  stay.focus();
}
function lookAgain() {
  const input = h("input", { type: "url", id: "t3-origin", autocomplete: "off", inputmode: "url", placeholder: "http://localhost:3773", "aria-describedby": "t3-origin-hint t3-problem" });
  if (S.t3.state !== "connected") input.value = S.t3.origin || "";
  return h("form", { class: "look", novalidate: true, on: { submit: (event) => {
    event.preventDefault();
    const origin = input.value.trim();
    if (origin && !isLoopback(origin) && !isHttps(origin)) { byId("t3-problem").textContent = t(safeUrl(origin) ? "t3AddressPlain" : "t3AddressBad"); input.focus(); return; }
    const other = origin && safeUrl(S.t3.origin) && new URL(origin).origin !== new URL(S.t3.origin).origin;
    if (other && ["connected", "lost"].includes(S.t3.state)) { byId("t3-problem").textContent = ""; return askMove(new URL(origin).origin); }
    run(async () => { await act.t3Find(origin || null); if (origin && S.t3.state === "not_found" && !S.t3.code) return t("t3NoAnswer"); });
  } } }, h("label", { for: "t3-origin", text: t("t3Address") }), h("div", { class: "row" }, input, h("button", { class: "button" + (S.t3.state === "not_found" ? " strong" : ""), text: t(S.t3.state === "not_found" ? "t3Look" : "t3Go") })), h("p", { class: "hint", id: "t3-origin-hint", text: t("t3AddressHint") }));
}
function drawT3() {
  const s = { ...S.t3, threads: [...S.cards.values()].filter((card) => card.source === "t3").length }, state = HEAD[s.state] ? s.state : "not_found", box = byId("t3-now");
  if (!box || view.busy) return;
  if (state !== "connecting") approval = null;
  const problem = view.problem || (approval && blocked ? t("t3Blocked") : ""); // about the link below it, so it goes when the link goes
  const key = JSON.stringify([s, approval, problem]);
  if (view.key === key) return;
  // Only the count changed: leave the buttons, the focus and any question alone.
  const shape = JSON.stringify([state, s.origin, s.message, approval, problem]);
  if (view.key && view.shape === shape) { view.key = key; const p = box.querySelector(".t3-text"); if (state === "connected") p.textContent = t("t3ConnectedText", { n: s.threads }); return; }
  view.key = key; view.shape = shape;
  const off = () => {
    const stay = button("t3Stay", () => { view.key = null; drawT3(); byId("t3-now").querySelector(".t3-off").focus(); });
    actions.replaceChildren(h("p", { class: "question", role: "alert", text: t("t3DisconnectAsk") }), button("t3Disconnect", () => run(async () => {
      const { revoked } = await act.t3Disconnect();
      if (revoked) toast(t("t3Gone")); else return t("t3GoneHalf");
    }), "danger"), stay);
    stay.focus();
  };
  const again = externalLink(approval, { class: "button strong" }, icon("out"), h("span", { text: t("t3OpenAgain") }), h("span", { class: "sr", text: ", " + t("newTab") }));
  const buttons = {
    not_found: [], found: [button("connectT3", connect, "strong")],
    connecting: [again, button("t3Restart", connect, again ? "" : "strong")],
    connected: [button("t3Disconnect", off, "t3-off")],
    lost: [button("t3Look", () => run(() => act.t3Find(null)), "strong"), button("t3Disconnect", off, "t3-off")],
    expired: [button("t3ConnectAgain", connect, "strong"), button("t3Disconnect", off, "t3-off")],
  }[state].filter(Boolean);
  const actions = h("div", { class: "actions" }, ...buttons), had = box.contains(document.activeElement);
  box.dataset.state = state;
  box.removeAttribute("aria-busy");
  box.replaceChildren(...[
    h("div", { class: "t3-status", role: "status" }, icon(T3_ICON[state]), h("div", {},
      h("h3", { text: t(HEAD[state] + "Head") }), h("p", { class: "t3-text", text: t(HEAD[state] + "Text", { n: s.threads }) }),
      state !== "not_found" && s.origin && h("p", { class: "hint", text: [s.origin, s.since && state === "connected" && t("t3Since", { when: when(s.since) })].filter(Boolean).join(" · ") }),
      s.message && !(s.code === "revoke_there" && view.moved) && h("p", { class: "hint told", text: t3Notice(s) }),
      state === "connecting" && !isLoopback(location.origin) && (isLoopback(approval) || location.protocol !== "https:") && h("p", { class: "hint", text: t("t3ApproveThere") }))),
    h("p", { class: "problem", id: "t3-problem", role: "alert", text: problem }),
    buttons.length && actions, state === "not_found" ? lookAgain() : state !== "connecting" && h("details", { class: "elsewhere" }, h("summary", { text: t("t3Elsewhere") }), lookAgain()),
    ["found", "connecting", "expired"].includes(state) && codeHelp(state === "connecting"),
  ].filter(Boolean));
  if (had) (box.querySelector("button, a, input") || drawer().querySelector("button")).focus();
}

export function mountPanel(actions) {
  act = actions;
  const el = drawer();
  setInterval(() => { if (view && view.kind === "t3" && !document.hidden) drawPlaces(); }, 5000);
  el.addEventListener("cancel", (event) => { if (event.target === el && view && view.dirty && view.dirty()) { event.preventDefault(); view.ask(); } });
  el.addEventListener("mousedown", (event) => { if (event.target === el) { const r = el.getBoundingClientRect(); if (event.clientX < r.left || event.clientX > r.right || event.clientY < r.top || event.clientY > r.bottom) { event.preventDefault(); leave(); } } });
  el.addEventListener("close", () => {
    const id = view && view.id, kept = view && view.kind === "new" && view.form.kept();
    view = null;
    if (kept) toast(t("textKept"));
    document.body.append(byId("toasts"));
    // The browser gives focus back to the opener, unless that card was redrawn meanwhile.
    if (id && document.activeElement === document.body) cardEl(id)?.querySelector(".card-open").focus();
  });
}
