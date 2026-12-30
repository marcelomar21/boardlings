// A list that opens line by line, each one with its form, and one more to add. The areas and the agents with a name use it.
import { h, reconcile } from "/util.js";
import { t } from "/strings.js";
import { S, many, spaceName, toast } from "/board.js";

export const button = (key, fn, extra = "") => h("button", { type: "button", class: "button " + extra, text: t(key), on: { click: fn } });
let turn = 0;
/** A control with its label. Several forms are open at once, so each id has a number. */
export function control(name, el, { hint, optional } = {}) {
  el.id = "roster-" + ++turn;
  const about = hint && h("p", { class: "hint", id: el.id + "-hint", text: hint });
  if (about) el.setAttribute("aria-describedby", about.id);
  return h("div", { class: "field" }, h("label", { for: el.id }, name, optional && h("span", { class: "optional", text: " " + t("optional") })), el, about);
}

/**
 * `load(space)`: the lines. `head(item)`: what a closed line shows. `fields(item, space)`: { nodes, name, read } for one line, or for a new
 * one without `item`. `create(space, values)`, `change(space, id, changes)`. `extra(item, tools)`: more buttons for a line.
 * `fresh`: the key of the line that adds. `none`: said when there is no line. `after(space)`: what goes below.
 */
export function roster(first, { load, head, fields, create, change, extra, fresh, none, after, explain, shut }) {
  const pick = many() && h("select", {}, ...S.spaces.map((x) => h("option", { value: x.id, text: spaceName(x.id) })));
  if (pick) { pick.value = first; if (!pick.value) pick.selectedIndex = 0; }
  const space = () => (pick ? pick.value : S.spaces[0].id);
  const all = h("ul", { class: "stored" }), empty = h("p", { class: "quiet", text: t(none), hidden: true }), problem = h("p", { class: "problem", role: "alert" }), foot = h("div", { class: "actions keep", hidden: true }), below = h("div", {}), rows = new Map();
  let reading = 0, adding = null;

  function editor(item, over) {
    const f = fields(item, space()), was = f.read(), same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
    const trouble = h("p", { class: "problem", role: "alert" }), go = h("button", { class: "button strong", text: t(item ? "save" : "addLine") });
    const work = async (run) => { if (go.disabled) return; go.disabled = true; trouble.textContent = ""; try { await run(); } catch (error) { trouble.textContent = explain(error); } go.disabled = false; };
    const changes = () => Object.fromEntries(Object.entries(f.read()).filter(([key, value]) => !same(value, was[key])));
    const el = h("form", { class: "form", novalidate: true, on: { submit: (event) => {
      event.preventDefault();
      const values = f.read(), changed = changes();
      trouble.textContent = values.name ? "" : t("needName");
      if (!values.name) return f.name.focus();
      if (item && !Object.keys(changed).length) return over();
      const at = space();
      work(async () => { await (item ? change(at, item.id, changed) : create(at, values)); Object.assign(was, values); toast(t(item ? "saved" : "added")); await draw(); over(); });
    } } }, ...f.nodes, trouble, h("div", { class: "actions" }, go, ...(item && extra ? extra(item, { work, draw, space: space() }) : [])));
    return { el, name: f.name, dirty: () => Object.keys(changes()).length > 0 };
  }
  function line(item) {
    const box = h("div", { class: "stored-body" }), summary = h("summary", {});
    const el = h("details", { on: { toggle: () => { if (el.open && !box.firstChild) fill(); } } }, summary, box), r = { el: h("li", { data: { id: item.id } }, el), item, form: null, summary };
    const fill = () => { r.form = editor(r.item, () => { el.open = false; box.replaceChildren(); r.form = null; summary.focus(); }); box.replaceChildren(r.form.el); };
    r.show = (next) => {
      const key = JSON.stringify(next);
      if (r.key === key) return;
      r.key = key; r.item = next;
      summary.replaceChildren(...head(next));
      if (r.form?.dirty()) return; // what is being typed stays
      if (el.open) { const had = box.contains(document.activeElement); fill(); if (had) r.form.name.focus(); } else { box.replaceChildren(); r.form = null; }
    };
    r.show(item);
    return r;
  }
  function another() {
    adding = editor(null, () => { another(); adding.name.focus(); });
    more.replaceChildren(h("summary", { text: t(fresh) }), h("div", { class: "talk-body" }, adding.el));
  }
  const more = h("details", { class: "fold" });
  async function draw() {
    const mine = ++reading, at = space();
    let list;
    try { list = await load(at); } catch (error) { if (mine === reading) problem.textContent = explain(error); return; }
    if (mine !== reading) return;
    problem.textContent = "";
    for (const id of rows.keys()) if (!list.some((x) => x.id === id)) rows.delete(id);
    for (const item of list) { const r = rows.get(item.id); if (r) r.show(item); else rows.set(item.id, line(item)); }
    const on = document.activeElement;
    reconcile(all, list.map((x) => rows.get(x.id).el));
    if (on !== document.activeElement && on.isConnected) on.focus();
    empty.hidden = !!list.length;
    if (after) below.replaceChildren(...after(at, draw));
    if (!adding) { another(); more.open = !list.length; }
  }
  const dirty = () => !!adding?.dirty() || [...rows.values()].some((r) => r.form?.dirty());
  function ask() {
    const no = button("keepEditing", () => { foot.hidden = true; el.querySelector("summary").focus(); });
    foot.replaceChildren(h("p", { class: "question", role: "alert", text: t("discardAsk") }), button("discard", shut, "danger"), no);
    foot.hidden = false;
    no.focus();
  }
  let was = space();
  pick && pick.addEventListener("change", () => { if (dirty()) { pick.value = was; return ask(); } was = pick.value; rows.clear(); adding = null; draw(); });
  const el = h("div", { class: "form roster" }, pick && control(t("fieldSpace"), pick), all, empty, problem, more, below, foot);
  draw();
  return { el, dirty, ask, refresh: draw };
}
