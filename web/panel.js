// The side panel: a card, a new card, or the T3 Code connection. One <dialog>, so focus stays inside and Escape closes it.
import { h, icon, byId, memory, safeUrl, isLoopback, externalLink } from "/util.js";
import { t, when } from "/strings.js";
import { cardForm } from "/form.js";
import { rulesForm } from "/settings.js";
import { S, many, current, spaceName, columnName, agentStateName, reasonName, pullLabel, linkName, stepOf, toast, cardEl, whyLines, missingNames } from "/board.js";

let act = {}, view = null; // view: { kind: "card" | "new" | "t3" | "rules", id, ... }
const drawer = () => byId("drawer");
const button = (key, fn, extra = "") => h("button", { type: "button", class: "button " + extra, text: t(key), on: { click: fn } });

/** What to say when a write fails. The server's own sentence is used only for refused values. */
export function explain(error) {
  if (!error || !("status" in error)) { console.error(error); return t("errOther"); }
  if (error.code === "no_space") return t("spaceGone");
  if ((error.status === 400 || error.status === 422) && error.said) return error.said;
  return [0, 401, 403, 404, 409, 413, 429, 503].includes(error.status) ? t("err" + error.status) : t("errOther");
}

function openWith(next, title, ...content) {
  view = next;
  const close = h("button", { type: "button", class: "button square", "aria-label": t("close"), title: t("close"), on: { click: () => leave() } }, icon("close"));
  drawer().replaceChildren(h("header", { class: "drawer-top" }, h("h2", { id: "drawer-head", text: title }), close), h("div", { class: "drawer-body" }, ...content));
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
  if (card.readOnly) { add("fieldColumn", columnName(card.column)); add("fieldProject", card.project); }
  if (card.agent) { add("agent", card.agent.name); add("model", card.agent.model); add("state", reasonName(card.reason) || agentStateName(card.agent.state)); add("step", stepOf(card)); }
  for (const pull of card.pulls || []) add("pull", externalLink(pull.url, {}, pullLabel(pull)));
  add("created", when(card.createdAt)); add("updated", when(card.updatedAt)); add("finished", card.doneAt && when(card.doneAt));
  return h("dl", { class: "facts" }, ...rows);
}
const fold = (key, ...content) => h("details", { class: "fold" }, h("summary", { text: t(key) }), ...content);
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
export function openCard(id) {
  const card = S.cards.get(id);
  if (!card) return;
  const link = externalLink(card.link, { class: "button" }, icon("out"), h("span", { text: linkName(card) }), h("span", { class: "sr", text: ", " + t("newTab") }));
  if (card.readOnly) {
    const parts = [h("p", { class: "big-title", text: card.title }), card.note && h("p", { class: "note", text: card.note }), link && h("div", { class: "actions" }, link), facts(card), h("p", { class: "hint", text: t(card.source === "t3" ? "mirror" : "readOnly") })];
    openWith({ kind: "card", id, sig: JSON.stringify(card) }, t("card"), ...parts.filter(Boolean));
    return;
  }
  const mine = { kind: "card", id, sig: JSON.stringify(card), version: card.version };
  const f = cardForm(card, async () => {
    const current = S.cards.get(id) || card, changed = f.changes(current);
    if (!Object.keys(changed).length) { f.settle(); return shut(); }
    const now = await act.edit(id, changed, mine.version);
    f.settle(); shut();
    toast(now.missing ? t("draftNeeds", { what: missingNames(now) }) : t(current.missing && now.column === "next" ? "addedQueue" : "saved"));
  }, { space: card.space, explain, shut, extra: (ask) => [button("remove", () => ask("removeAsk", "remove", async () => {
    try { await act.remove(id); f.settle(); shut(); toast(t("removed")); } catch (error) { f.notice.textContent = explain(error); }
  }, "keep"), "danger push")] });
  const why = h("div", { class: "why" }, ...whyLines(card));
  openWith(Object.assign(mine, { dirty: f.dirty, ask: f.ask, form: f }), t("editCard"), ...[why, f.form, link && h("div", { class: "actions" }, link), fold("about", facts(card))].filter(Boolean));
  if (!matchMedia("(pointer: coarse)").matches) f.title.focus(); // on a phone the keyboard would cover the card
}
/** What the space asks of its cards. Only the person changes it. */
export function openSettings() {
  if (!S.spaces.length) return; // the board did not open yet
  const f = rulesForm(current() || memory.get("last-space"), async (space, changes) => { await act.changeRules(space, changes); f.settle(); shut(); toast(t("saved")); }, { explain, shut });
  openWith({ kind: "rules", dirty: f.dirty, ask: f.ask }, t("spaceSettings"), f.form);
}
/** Something changed on the board. Text being typed is never replaced. */
export function refresh() {
  if (!view || !drawer().open) return;
  if (view.kind === "t3") { drawPlaces(); return drawT3(); }
  if (view.kind === "new") return view.form.rules();
  if (view.kind !== "card") return;
  const card = S.cards.get(view.id);
  if (!card) {
    if (view.form && view.dirty()) { view.form.notice.textContent = t("goneElsewhere"); return; }
    if (!view.leaving) { shut(); }
    return;
  }
  const sig = JSON.stringify(card);
  if (view.form) view.form.rules();
  if (sig === view.sig) return;
  view.sig = sig;
  if (!view.form) {
    const spot = drawer().contains(document.activeElement) && document.activeElement.tagName === "A" ? "a" : null;
    openCard(view.id);
    if (spot) drawer().querySelector(".drawer-body a")?.focus();
    return;
  }
  const typed = view.dirty();
  if (!typed) view.form.refill(card);
  else if (card.version !== view.version) view.form.notice.textContent = t("changedElsewhere");
  view.version = card.version; // the person was told, so the next save goes on top of this version
  drawer().querySelector(".facts").replaceWith(facts(card));
  drawer().querySelector(".why").replaceChildren(...whyLines(card));
}

// ---------- T3 Code ----------
const HEAD = { not_found: "t3NotFound", found: "t3Found", connecting: "t3Connecting", connected: "t3Connected", lost: "t3Lost", expired: "t3Expired" };
const T3_ICON = { not_found: "search", found: "plug", connecting: "waiting", connected: "done", lost: "failed", expired: "failed" };
let approval = null; // the approval page, known only to the tab that asked for it

export function openT3() {
  openWith({ kind: "t3", key: null }, t("t3Title"),
    h("div", { id: "t3-now" }),
    h("section", { class: "places", id: "t3-places", hidden: true }),
    h("section", { class: "reads" },
      h("div", {}, h("h3", { text: t("t3ReadsHead") }), h("ul", { class: "yes" }, ...t("t3Reads").map((x) => h("li", {}, icon("done"), h("span", { text: x }))))),
      h("div", {}, h("h3", { text: t("t3NeverHead") }), h("ul", { class: "no" }, ...t("t3Never").map((x) => h("li", {}, icon("close"), h("span", { text: x }))))),
      h("div", { class: "local" }, h("p", { text: t("t3Local") }), h("p", { class: "hint", text: t("t3LocalBut") }))),
    h("p", { class: "hint legal", text: t("t3Legal") }));
  drawPlaces();
  drawT3();
}
/** Which space each project goes to. Only where there is more than one. */
async function drawPlaces() {
  const mine = view, box = byId("t3-places"), key = many() && ["connected", "lost"].includes(S.t3.state) ? JSON.stringify([S.spaces.map((x) => [x.id, x.name]), S.t3.state]) : null;
  if (mine.places === key) return;
  mine.places = key;
  box.hidden = !key;
  if (!key) return box.replaceChildren();
  const problem = h("p", { class: "problem", role: "alert" });
  let projects = [];
  try { projects = await act.t3Projects(); } catch (error) { problem.textContent = explain(error); mine.places = null; }
  if (view !== mine || mine.places !== key && mine.places !== null) return;
  box.hidden = !projects.length && !problem.textContent;
  box.replaceChildren(h("h3", { text: t("placesHead") }), h("p", { class: "hint", text: t("placesHint", { name: spaceName("main") }) }), ...projects.map((project, i) => {
    const pick = h("select", { id: "place-" + i }, ...S.spaces.map((x) => h("option", { value: x.id, text: spaceName(x.id) })));
    pick.value = project.space;
    pick.addEventListener("change", async () => {
      problem.textContent = "";
      pick.disabled = true;
      try { await act.t3Send(project.id, pick.value); project.space = pick.value; }
      catch (error) { problem.textContent = explain(error); pick.value = project.space; }
      pick.disabled = false;
      pick.focus();
    });
    return h("div", { class: "place" }, h("label", { for: pick.id, text: project.name }), pick);
  }), problem);
}
async function run(work) {
  const box = byId("t3-now");
  view.busy = true;
  box.setAttribute("aria-busy", "true");
  for (const b of box.querySelectorAll("button")) b.disabled = true;
  let problem = "";
  try { problem = (await work()) || ""; }
  catch (error) { problem = error.code === "example_only" ? t("t3Example") : error.status > 401 && error.said ? error.said : explain(error); }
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
      if (!isLoopback(url)) { if (tab) tab.close(); return t("t3BadUrl"); }
      approval = safeUrl(url);
      if (tab) tab.location.replace(approval);
    } catch (error) { if (tab) tab.close(); throw error; }
  });
}
function codeHelp(open) {
  return h("details", { class: "code-help", open },
    h("summary", { text: t("t3CodeHead") }),
    h("ol", {}, h("li", { text: t("t3Code1") }), h("li", {}, t("t3Code2"), h("code", { tabindex: 0, text: "t3 auth pairing create --scope orchestration:read" }))),
    h("p", { text: t("t3Code3") }));
}
function lookAgain() {
  const input = h("input", { type: "url", id: "t3-origin", autocomplete: "off", inputmode: "url", placeholder: "http://localhost:3773", "aria-describedby": "t3-origin-hint t3-problem" });
  input.value = S.t3.origin || "";
  return h("form", { class: "look", novalidate: true, on: { submit: (event) => {
    event.preventDefault();
    const origin = input.value.trim();
    if (origin && !isLoopback(origin)) { byId("t3-problem").textContent = t("t3AddressBad"); input.focus(); return; }
    run(async () => { await act.t3Find(origin || null); if (origin && S.t3.state === "not_found") return t("t3NoAnswer"); });
  } } }, h("label", { for: "t3-origin", text: t("t3Address") }), h("div", { class: "row" }, input, h("button", { class: "button" + (S.t3.state === "not_found" ? " strong" : ""), text: t("t3Look") })), h("p", { class: "hint", id: "t3-origin-hint", text: t("t3AddressHint") }));
}
function drawT3() {
  const s = { ...S.t3, threads: [...S.cards.values()].filter((card) => card.source === "t3").length }, state = HEAD[s.state] ? s.state : "not_found", box = byId("t3-now");
  if (!box || view.busy) return;
  const key = JSON.stringify([s, approval, view.problem || ""]);
  if (view.key === key) return;
  // Only the count changed: leave the buttons, the focus and any question alone.
  const shape = JSON.stringify([state, s.origin, s.message, approval, view.problem || ""]);
  if (view.key && view.shape === shape) { view.key = key; const p = box.querySelector(".t3-text"); if (state === "connected") p.textContent = t("t3ConnectedText", { n: s.threads }); return; }
  view.key = key; view.shape = shape;
  if (state !== "connecting") approval = null;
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
      s.message && h("p", { class: "hint", text: s.message }))),
    h("p", { class: "problem", id: "t3-problem", role: "alert", text: view.problem || "" }),
    buttons.length && actions, state === "not_found" && lookAgain(),
    ["found", "connecting", "expired"].includes(state) && codeHelp(state === "connecting"),
  ].filter(Boolean));
  if (had) (box.querySelector("button, a, input") || drawer().querySelector("button")).focus();
}

export function mountPanel(actions) {
  act = actions;
  const el = drawer();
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
