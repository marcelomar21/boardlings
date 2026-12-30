// The form of a card, new or not. A card for an agent has to say what its space asks: the form shows what is missing, one by one,
// and never turns an unfinished card away.
import { h, icon, memory, safeUrl } from "/util.js";
import { t, day, list } from "/strings.js";
import { S, COLUMNS, spaceName, asksOf, askName } from "/board.js";
import { areaNamed, areaOptions } from "/areas.js";

const button = (key, fn, extra = "") => h("button", { type: "button", class: "button " + extra, text: t(key), on: { click: fn } });
export function field(name, labelKey, control, { hint, optional } = {}) {
  return labeled(name, t(labelKey), control, { hint: hint && t(hint), extra: optional && h("span", { class: "optional", text: " " + t("optional") }) });
}
/** The same, for a label that a person wrote. */
function labeled(name, label, control, { hint, extra } = {}) {
  control.id = "field-" + name; control.name = name;
  const problem = h("p", { class: "problem", id: "problem-" + name, role: "alert" });
  control.setAttribute("aria-describedby", (hint ? "hint-" + name + " " : "") + "problem-" + name);
  return h("div", { class: "field" }, h("label", { for: control.id }, label, extra), control, hint && h("p", { class: "hint", id: "hint-" + name, text: hint }), problem);
}

// ---------- the text of a new card, kept until it becomes one ----------
const KEPT = "new-card";
let text = null; // also here, for a browser that remembers nothing
function takeText() {
  if (text) return text;
  try { const kept = JSON.parse(memory.get(KEPT)); return kept && typeof kept === "object" ? kept : null; } catch { return null; }
}
function keepText(values) { text = values; if (values) memory.set(KEPT, JSON.stringify(values)); else memory.drop(KEPT); }
export const forgetText = () => keepText(null);

const words = (value) => value.replace(/\s+/g, " ").trim();
const split = (value) => value.split(",").map(words).filter(Boolean);
const audience = (card) => card.for || (card.source === "agent" ? "agent" : "you");
let turn = 0;

/**
 * `card`: null for a new one. `places`: the spaces to choose from, for a card that has none yet.
 * `submit` gets the values, and what it throws is said without losing anything.
 */
export function cardForm(card, submit, { places = null, space: home, explain, shut, extra }) {
  const fresh = !card, last = places && (places.find((x) => x.id === memory.get("last-space")) || places[0]), names = "audience-" + ++turn;
  const title = h("textarea", { rows: 2, maxlength: 200, required: true }), note = h("textarea", { rows: fresh ? 3 : 4, maxlength: 4000 });
  const column = h("select", {}, ...COLUMNS.map((x) => h("option", { value: x.id, text: t(x.name) })));
  const nextStep = h("input", { type: "text", maxlength: 200, autocomplete: "off" }), waitingFor = h("input", { type: "text", maxlength: 80, autocomplete: "off", list: "people" });
  const due = h("input", { type: "date", min: "1900-01-01", max: "9999-12-31" }), assignee = h("input", { type: "text", maxlength: 80, autocomplete: "off", list: "people" }), tags = h("input", { type: "text", maxlength: 340, autocomplete: "off" });
  const project = h("input", { type: "text", maxlength: 80, autocomplete: "off", list: "projects" }), link = h("input", { type: "url", maxlength: 2000, autocomplete: "off", inputmode: "url" });
  const proof = h("textarea", { rows: 2, maxlength: 500 });
  const space = places && h("select", {}, ...places.map((x) => h("option", { value: x.id, text: spaceName(x.id) })));
  const controls = { title, note, column, nextStep, waitingFor, due, assignee, tags, project, link, proof, ...(space && { space }) };
  const where = () => (space ? space.value : home);

  // ---- its area ----
  const area = h("select", {}), areaMark = h("span", { class: "mark", data: { ask: "area" } }), areaField = labeled("area", t("fieldArea"), area, { extra: areaMark });
  const areaAsked = () => forAgent() && asksOf(where()).some((x) => x.id === "area");
  let drawnAreas = null;
  /** Where the space has none, there is nothing to choose and nothing to see. */
  function drawAreas(now = area.value) {
    const options = areaOptions(where(), now), key = JSON.stringify([where(), options.map((x) => [x.value, x.text])]);
    if (key !== drawnAreas) { drawnAreas = key; area.replaceChildren(...options); }
    area.value = now;
    if (area.selectedIndex < 0) area.value = "";
    areaField.hidden = options.length < 2;
    // Next to the questions when the space asks for it, and with the optional ones when it does not.
    const home = areaAsked() ? areaSpot : areaRest;
    if (areaField.parentNode !== home) home.append(areaField);
  }
  const areaSpot = h("div", { class: "area-spot" }), areaRest = h("div", { class: "area-spot" });

  // ---- who it is for ----
  const choice = (value, name, hint) => h("label", { class: "choice" }, h("input", { type: "radio", name: names, value }), h("span", {}, h("strong", { text: t(name) }), h("span", { class: "hint", text: t(hint) })));
  const who = h("fieldset", { class: "audience" }, h("legend", { text: t("whoFor") }), choice("you", "forMe", "forMeHint"), choice("agent", "forAgent", "forAgentHint"));
  const forAgent = () => who.querySelector("input:checked")?.value === "agent";
  const setFor = (value) => { for (const x of who.querySelectorAll("input")) x.checked = x.value === value; };

  // ---- what the space asks ----
  const asks = h("div", { class: "asks" }), answers = new Map(); // id → its text area
  let drawnAsks = null;
  function drawAsks() {
    const list = asksOf(where()).filter((x) => x.id !== "area"), key = JSON.stringify([list, forAgent(), fresh]);
    if (key === drawnAsks) return;
    drawnAsks = key;
    // On a card, an answer to something that is not asked any more is still there to be read.
    const shown = [...list, ...(fresh ? [] : [...answers.keys()].filter((id) => answers.get(id).value.trim() && !list.some((x) => x.id === id)).map((id) => ({ id, name: askName(id, where()), old: true })))];
    const on = document.activeElement, at = asks.contains(on) ? [on.id, on.selectionStart] : null;
    for (const [id, area] of answers) if (fresh && !list.some((x) => x.id === id)) {
      // Another space, or another rule: the text goes to the note, where the person sees it.
      if (area.value.trim()) note.value = [note.value.trim(), area.dataset.name + ": " + area.value.trim()].filter(Boolean).join("\n\n");
      answers.delete(id);
    }
    asks.replaceChildren(...shown.map((ask) => {
      const area = answers.get(ask.id) || h("textarea", { rows: 2, maxlength: 2000 });
      area.dataset.name = ask.name;
      answers.set(ask.id, area);
      const mark = ask.old ? null : h("span", { class: "mark", data: { ask: ask.id } });
      return labeled("ask-" + ask.id, ask.name, area, { hint: ask.example && (fresh || !area.value.trim()) && t("exampleIs", { example: ask.example }), extra: mark });
    }));
    if (at) { const again = document.getElementById(at[0]); again?.focus(); again?.setSelectionRange(at[1], at[1]); }
  }
  // As the server counts it: a card that never said who it is for lacks nothing, also when an agent made it.
  let from = {}; // the card as the form shows it
  const asked = () => forAgent() && (fresh || from.for === "agent" || audience(from) === "you");
  const lacking = () => (asked() ? asksOf(where()).filter((x) => (x.id === "area" ? !area.value : !answers.get(x.id)?.value.trim())) : []);

  // ---- the parts that open when wanted ----
  const summary = h("span", { class: "hint" }), more = h("details", { class: "fold extra" }, h("summary", {}, t("more"), summary));
  const waitField = field("waitingFor", "fieldWaitingFor", waitingFor, { optional: true, hint: "fieldWaitingForHint" }), columnField = field("column", "fieldColumn", column), proofField = field("proof", "fieldProof", proof, { hint: "fieldProofHint" });
  /** The space asks for it, and the example is left alone. */
  const proves = () => !!S.rules[where()]?.proof && card?.source !== "demo";
  const status = h("p", { class: "standing", role: "status" });
  const go = h("button", { class: "button strong" }), notice = h("p", { class: "notice", role: "status" }), foot = h("div", { class: "actions keep" });
  const say = (el, value) => { if (el.textContent !== value) el.textContent = value; }; // a screen reader hears it only when it changes
  /** Shows what goes with what was typed so far. */
  function follow() {
    drawAreas(); drawAsks();
    const agent = forAgent(), lacks = lacking(), over = column.value === "done";
    // An answer already written stays in sight, and goes with the card, whoever it is for.
    asks.hidden = !agent && ![...answers.values()].some((x) => x.value.trim()) && !asks.contains(document.activeElement);
    columnField.hidden = fresh && agent;
    waitField.hidden = columnField.hidden || column.value !== "waiting";
    proofField.hidden = columnField.hidden || !over || !(proves() || proof.value.trim() || card?.proof);
    for (const mark of [...asks.querySelectorAll(".mark"), areaMark]) {
      const lack = lacks.some((x) => x.id === mark.dataset.ask), key = lack ? "missingMark" : "readyMark";
      if (mark.dataset.key !== key) { mark.dataset.key = key; mark.dataset.lack = String(lack); mark.replaceChildren(icon(lack ? "draft" : "done"), h("span", { text: t(key) })); }
      mark.hidden = !asked() || over || (mark === areaMark && !areaAsked());
    }
    status.hidden = !agent || over || !["you", "next"].includes(column.value);
    status.dataset.lack = String(!!lacks.length);
    say(status, status.hidden ? "" : lacks.length ? t("stillMissing", { what: list(lacks.map((x) => x.name)) }) : fresh || card.missing ? t("allThere") : "");
    say(go, t(!fresh ? "save" : !agent ? "add" : lacks.length ? "addDraft" : "addQueue"));
    say(summary, [area.value && !areaAsked() && areaNamed(where(), area.value).name, due.value && t("dueOn", { day: day(due.value) }), assignee.value.trim(), ...split(tags.value), project.value.trim()].filter(Boolean).join(" · "));
  }

  // ---- values, as the API takes them ----
  function fill(next) {
    from = next;
    for (const key in controls) controls[key].value = key === "tags" ? (from.tags || []).join(", ") : from[key] || "";
    if (space && !space.value) space.value = last?.id || "";
    setFor(audience(from));
    drawAreas(from.area || "");
    answers.clear();
    for (const [id, value] of Object.entries(from.brief || {})) { const area = h("textarea", { rows: 2, maxlength: 2000 }); area.value = value; area.dataset.name = askName(id, where()); answers.set(id, area); }
    drawnAsks = null;
    follow();
  }
  const read = () => ({
    title: words(title.value), note: note.value.trim(), column: fresh && forAgent() ? "next" : column.value, project: project.value.trim() || null, link: link.value.trim() || null,
    for: forAgent() ? "agent" : "you", due: due.value || null, nextStep: words(nextStep.value) || null, waitingFor: (!waitField.hidden && words(waitingFor.value)) || null, assignee: words(assignee.value) || null, proof: (!proofField.hidden && words(proof.value)) || null, area: area.value || null,
    tags: split(tags.value), brief: Object.fromEntries([...answers].filter(([, x]) => !fresh || x.value.trim()).map(([id, x]) => [id, x.value.trim()])), ...(space && { space: space.value }),
  });
  // With only one area on the screen, a new card is for that one. It can be changed.
  const [on, inIt] = S.area ? S.area.split("/") : [];
  const blank = { title: "", column: "next", for: memory.get("last-for") || "you", space: last?.id, ...(on && on === (last ? last.id : home) && { area: inIt }) };
  const kept = fresh ? takeText() : null;
  fill(card || { ...blank, ...kept });
  let start = read(); // what the form had when it opened, or was last filled
  const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);

  const empty = (v) => ![v.title, v.note, v.nextStep, v.assignee, v.due, v.project, v.link, v.waitingFor, v.proof, ...v.tags, ...Object.values(v.brief)].some(Boolean);
  /** Everything as typed, also what is hidden now, so a change of mind loses nothing. */
  const typed = () => ({ ...read(), title: title.value, note: note.value, link: link.value, waitingFor: waitingFor.value, proof: proof.value, column: column.value, brief: Object.fromEntries([...answers].map(([id, x]) => [id, x.value])) });
  const back = kept && !empty(read()) && h("div", { class: "back" }, h("p", { text: t("textBack") }), button("startOver", () => { forgetText(); fill({ ...blank, for: forAgent() ? "agent" : "you" }); back.remove(); title.focus(); }));

  const actions = () => foot.replaceChildren(go, ...(extra ? extra(ask) : []));
  /** Replaces the buttons with a question; the safe answer takes the focus. */
  function ask(textKey, yesKey, yes, noKey) {
    const no = button(noKey, () => { actions(); go.focus(); });
    foot.replaceChildren(h("p", { class: "question", role: "alert", text: t(textKey) }), button(yesKey, yes, "danger"), no);
    no.focus();
  }
  actions();
  const bad = (name, key) => {
    form.querySelector("#problem-" + name).textContent = key ? t(key) : "";
    controls[name].toggleAttribute("aria-invalid", !!key);
    if (key) { if (more.contains(controls[name])) more.open = true; controls[name].focus(); }
    return !!key;
  };
  more.append(h("div", { class: "form" }, !fresh && who, areaRest, fresh && field("nextStep", "fieldNextStep", nextStep, { optional: true }), field("due", "fieldDue", due, { optional: true }), field("assignee", "fieldAssignee", assignee, { optional: true }),
    field("tags", "fieldTags", tags, { optional: true, hint: "fieldTagsHint" }), field("project", "fieldProject", project, { optional: true }), field("link", "fieldLink", link, { optional: true, hint: "linkHint" })));
  const known = (id, values) => h("datalist", { id }, ...[...new Set(values.filter(Boolean))].sort().slice(0, 50).map((value) => h("option", { value }))), all = [...S.cards.values()];
  const typing = () => { follow(); if (fresh) keepText(empty(typed()) ? null : typed()); };
  const form = h("form", { class: "form", novalidate: true, on: {
    input: typing, change: typing,
    submit: async (event) => {
      event.preventDefault();
      if (go.disabled) return;
      const values = read(), wrongLink = bad("link", values.link && !safeUrl(values.link) ? "badLink" : null), wrongTitle = bad("title", values.title ? null : "needTitle");
      const before = card && (S.cards.get(card.id) || card), lacks = values.column === "done" && proves() && !values.proof && (before?.column !== "done" || !!before.proof);
      if (bad("proof", lacks ? "needProof" : null) || wrongLink || wrongTitle) return;
      go.disabled = true;
      notice.textContent = "";
      if (fresh) memory.set("last-for", values.for);
      try { await submit(values); }
      catch (error) { notice.textContent = error.status === 409 && error.code !== "archived" ? t("changedElsewhere") : explain(error); }
      finally { go.disabled = false; }
    },
  } },
    back, fresh && who, field("title", "fieldTitle", title), space && field("space", "fieldSpace", space), asks, areaSpot,
    !fresh && field("nextStep", "fieldNextStep", nextStep, { optional: true }), field("note", "fieldNote", note, { optional: true }), columnField, waitField, proofField, more,
    known("projects", all.map((x) => x.project)), known("people", [S.rules[where()]?.owner, ...all.flatMap((x) => [x.assignee, x.waitingFor])]), status, notice, foot);
  title.addEventListener("keydown", (event) => { if (event.key === "Enter" && !event.isComposing) { event.preventDefault(); form.requestSubmit(); } });
  const dirty = () => !same(read(), start);
  follow();
  return {
    form, title, notice, dirty,
    refill(next) { fill(next); start = read(); },
    /** What is on the screen is what is stored: nothing to ask before closing. */
    settle() { start = read(); },
    /** Only what the person changed since the form opened, so what anyone else changed meanwhile stays. */
    changes() {
      const values = read(), brief = Object.fromEntries(Object.entries(values.brief).filter(([id, value]) => (start.brief[id] || "") !== value));
      const changed = Object.fromEntries(Object.entries(values).filter(([key, value]) => key !== "brief" && !same(value, start[key])));
      return Object.keys(brief).length ? { ...changed, brief } : changed;
    },
    /** The space may ask for something else now. */
    rules: follow,
    kept: () => fresh && !!takeText(),
    forget: forgetText,
    ask: () => ask("discardAsk", "discard", shut, "keepEditing"),
  };
}
