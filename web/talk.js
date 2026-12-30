// What was said about a card and what happened to it. All of it was written by somebody: it is shown as text and never as markup.
import { h, icon, reconcile } from "/util.js";
import { t, day, when, list } from "/strings.js";
import { askName, columnName } from "/board.js";

const button = (key, fn, extra = "") => h("button", { type: "button", class: "button " + extra, text: t(key), on: { click: fn } });
const ROLES = { owner: "roleOwner", guest: "roleGuest", left: "roleLeft" };
/**
 * A person, by the name they chose and by what the board says that they are. It is in words, after a dot that no name has, wherever the
 * name is: nobody passes for an owner by calling themselves one. Of a person from before accounts there is no name.
 */
const person = (who) => [who.name || t("bySomeone"), ROLES[who.role] && t(ROLES[who.role])].filter(Boolean).join(" · ");
/** You, somebody else, an agent or a door by the name, or the board itself. */
export const author = (who) => (who?.kind === "you" ? t("byYou") : who?.kind === "agent" ? who.name : who?.kind === "person" ? person(who) : who?.kind === "door" ? t("byDoor", { name: who.name }) : t("byBoard"));
const signed = (line, ...more) => h("div", { class: "signed" }, h("strong", { dir: "auto", text: author(line.who) }), h("time", { datetime: line.at, text: when(line.at) }), ...more);

/**
 * The comments of a card. `read` brings them, `write` adds one and `erase` takes one out; without those two it is only for reading.
 * `own`: only the comments of whoever is looking can be taken out.
 */
export function comments(card, { read, write, erase, own, explain }) {
  const all = h("ul", { class: "said" }), none = h("p", { class: "quiet", text: t("commentsNone"), hidden: true }), problem = h("p", { class: "problem", role: "alert" }), count = h("span", { class: "hint" });
  const text = h("textarea", { id: "field-comment", rows: 2, maxlength: 4000, "aria-describedby": "problem-comment" }), go = h("button", { class: "button", text: t("commentAdd") });
  problem.id = "problem-comment";
  let shown = -1, turn = 0, last = [];
  const line = (x) => {
    const row = h("li", { data: { comment: x.id } }), words = h("p", { class: "note", text: x.text });
    const bin = erase && (!own || x.who.kind === "you") && h("button", { type: "button", class: "button square small", "aria-label": t("commentRemove", { name: author(x.who) }), title: t("remove"), on: { click: () => {
      const no = button("keep", () => { row.replaceChildren(...line(last.find((y) => y.id === x.id) || x).childNodes); row.querySelector("button").focus(); });
      row.replaceChildren(signed(x), words, h("div", { class: "actions" }, h("p", { class: "question", role: "alert", text: t("commentRemoveAsk") }), button("remove", async () => {
        try { await erase(x.id); await load(); (text.isConnected ? text : summary).focus(); } catch (error) { problem.textContent = explain(error); }
      }, "danger"), no));
      no.focus();
    } } }, icon("close"));
    row.append(signed(x, bin), words);
    return row;
  };
  /** Whoever wrote it may have another name now. */
  const rename = (row, { who }) => {
    const name = row.querySelector("strong"), bin = row.querySelector("button[title]"), now = author(who);
    if (name.textContent === now) return;
    name.textContent = now;
    if (bin) bin.setAttribute("aria-label", t("commentRemove", { name: now }));
  };
  async function load() {
    const mine = ++turn;
    try {
      const found = await read();
      if (mine !== turn) return;
      last = found;
      const known = new Map([...all.children].map((row) => [row.dataset.comment, row]));
      reconcile(all, found.map((x) => known.get(String(x.id)) || line(x))); // those that stay are not touched: a question about one stays open, and a click on one is not lost
      for (const x of found) if (known.has(String(x.id))) rename(known.get(String(x.id)), x);
      shown = found.length;
      count.textContent = shown || "";
      none.hidden = !!shown;
      problem.textContent = "";
    } catch (error) { if (mine === turn) problem.textContent = explain(error); }
  }
  const form = write && h("form", { class: "form", novalidate: true, on: {
    submit: async (event) => {
      event.preventDefault();
      if (go.disabled) return;
      problem.textContent = text.value.trim() ? "" : t("needComment");
      if (!text.value.trim()) return text.focus();
      go.disabled = true;
      const sent = text.value;
      try {
        await write(sent.trim());
        // What was typed while it was on its way is the beginning of the next one.
        if (text.value.startsWith(sent)) text.value = text.value.slice(sent.length).trimStart();
        await load();
      } catch (error) { problem.textContent = explain(error); }
      go.disabled = false;
      text.focus();
    },
    keydown: (event) => { if (event.key === "Enter" && (event.metaKey || event.ctrlKey)) { event.preventDefault(); form.requestSubmit(); } },
  } }, h("div", {}, h("label", { for: "field-comment", text: t("fieldComment") }), text), h("div", { class: "actions" }, go));
  const summary = h("summary", {}, t("comments"), count);
  const el = h("details", { class: "fold talk", open: !!card.comments }, summary, h("div", { class: "talk-body" }, h("div", { role: "log", "aria-label": t("comments") }, all), none, form, problem));
  if (card.comments) load(); else { shown = 0; none.hidden = false; }
  return {
    el, dirty: () => !!text.value.trim(),
    /** `again`: also when there are as many as before. */
    refresh(now, again) { if ((now.comments || 0) !== shown || again && shown) load(); },
    focus() { el.open = true; (write ? text : summary).focus(); },
    /** To the last one, where a conversation is read from. */
    jump() { el.open = true; summary.focus(); (all.lastElementChild || el).scrollIntoView({ block: "nearest" }); },
  };
}

const FIELDS = new Map([
  ["title", "fieldTitle"], ["note", "fieldNote"], ["column", "fieldColumn"], ["project", "fieldProject"], ["link", "fieldLink"], ["for", "whoFor"], ["due", "fieldDue"],
  ["nextStep", "fieldNextStep"], ["waitingFor", "fieldWaitingFor"], ["assignee", "fieldAssignee"], ["tags", "fieldTags"], ["proof", "fieldProof"], ["agent", "agent"],
]);
const PAGE = 20;
/** One change in words. Long texts only say what they became. */
function change({ field, from, to }, space) {
  const brief = field.startsWith("brief."), name = brief ? askName(field.slice(6), space) : FIELDS.has(field) ? t(FIELDS.get(field)) : field;
  const words = (value) => {
    if (value == null || value === "" || (Array.isArray(value) && !value.length)) return "";
    if (field === "column") return columnName(value);
    if (field === "for") return t(value === "agent" ? "forAgent" : "forMe");
    if (field === "due") return day(value);
    return Array.isArray(value) ? list(value) : String(value);
  };
  const was = words(from), is = words(to);
  if (!is) return t("changeGone", { field: name, from: was });
  return was && !brief && field !== "note" ? t("changeFrom", { field: name, from: was, to: is }) : t("changeTo", { field: name, to: is });
}
const WHAT = { created: "whatCreated", archived: "whatArchived", unarchived: "whatUnarchived" };
/** What changed on a card, who changed it and when, the last first. Read only when somebody opens it. */
export function history(card, { read, explain }) {
  const all = h("ol", { class: "said" }), none = h("p", { class: "quiet", hidden: true }), more = h("button", { type: "button", class: "button", hidden: true, on: { click: () => { limit += PAGE; draw(); } } });
  let lines = [], limit = PAGE, version = null, turn = 0;
  const draw = () => {
    all.replaceChildren(...lines.slice(0, limit).map((x) => h("li", {}, signed(x), ...(WHAT[x.what] ? [h("p", { text: t(WHAT[x.what]) })] : (x.changes || []).map((c) => h("p", { text: change(c, card.space) }))))));
    more.hidden = lines.length <= limit;
    more.textContent = t("showMore", { n: Math.min(PAGE, lines.length - limit) });
    none.hidden = !!lines.length; none.textContent = t("historyNone");
  };
  async function load(of) {
    const mine = ++turn;
    version = of.version;
    try { const found = await read(); if (mine === turn) { lines = found.reverse(); draw(); } }
    catch (error) { if (mine === turn) { none.hidden = false; none.textContent = explain(error); version = null; } }
  }
  let last = card;
  const el = h("details", { class: "fold", on: { toggle: () => { if (el.open && version !== last.version) load(last); } } }, h("summary", { text: t("history") }), h("div", { class: "talk-body" }, all, none, more));
  return { el, refresh(now, again) { last = now; if (again) version = null; if (el.open && version !== now.version) load(now); } };
}
