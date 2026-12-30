// The areas of a space: the line that shows how each one is going, the filter, and the panel where the person takes care of them.
// Without an area, nothing of this is on the board.
import { h, icon, byId, reconcile, redraw } from "/util.js";
import { t, when } from "/strings.js";
import { S, many, here, spaceName, author, render } from "/board.js";
import { roster, control, button } from "/roster.js";

const COLORS = { blue: "colorBlue", teal: "colorTeal", green: "colorGreen", olive: "colorOlive", amber: "colorAmber", purple: "colorPurple", plum: "colorPlum", slate: "colorSlate" };
const all = (space) => S.areas[space] || [];
/** Those a card can go to. */
export const areasOf = (space) => all(space).filter((x) => !x.archived);
export const anyArea = (space) => areasOf(space).length > 0;
/** Also one that was put away: the cards still say it. */
export const areaNamed = (space, id) => all(space).find((x) => x.id === id) || { id, name: id, color: "slate" };
export const areaOf = (card) => (card.area ? areaNamed(card.space, card.area) : null);
/** The color goes next to the name, and never says anything by itself. */
export const dot = (area) => h("span", { class: "area-dot", data: { color: area.color }, "aria-hidden": "true" });
const key = (space, id) => space + "/" + id;
export const inArea = (card) => !S.area || (!!card.area && key(card.space, card.area) === S.area);

/** The options of a list to choose from. `now`: the area that is there, even if it was put away. */
export function areaOptions(space, now) {
  const list = all(space).filter((x) => !x.archived || x.id === now);
  return [h("option", { value: "", text: t("areaNone") }), ...list.map((x) => h("option", { value: x.id, text: x.archived ? t("areaAway", { name: x.name }) : x.name }))];
}

// ---------- on the board ----------
const picks = new Map();
let act = {};
export const mountAreas = (actions) => { act = actions; };
/** The one that is chosen, when it is still on the screen. */
export function areaPicked() {
  const list = S.spaces.filter((x) => here({ space: x.id })).flatMap((x) => areasOf(x.id).map((area) => ({ ...area, space: x.id })));
  const found = list.find((x) => key(x.space, x.id) === S.area) || null;
  if (!found) S.area = null;
  return { list, found };
}
export function renderAreas() {
  const { list } = areaPicked(), el = byId("areas"), named = many() && S.space === null;
  el.hidden = !list.length;
  const els = list.map((area) => {
    const id = key(area.space, area.id);
    let r = picks.get(id);
    if (!r) {
      const el = h("button", { type: "button", class: "area-pick", data: { area: id }, on: { click: () => { S.area = S.area === id ? null : id; render(); } } });
      picks.set(id, (r = { el, sig: null }));
    }
    const sig = JSON.stringify([area.name, area.color, area.state, named && spaceName(area.space)]);
    if (r.sig !== sig) {
      r.sig = sig;
      redraw(r.el, h("span", { class: "area-name" }, dot(area), h("span", { text: area.name }), named && h("span", { class: "area-space", text: spaceName(area.space) })), ...(area.state ? [h("span", { class: "area-state", text: area.state })] : []));
      r.el.title = area.state || "";
      r.el.setAttribute("aria-label", t("areaFilter", { name: area.name }) + (named ? " " + spaceName(area.space) + "." : "") + (area.state ? " " + area.state : ""));
    }
    r.el.setAttribute("aria-pressed", String(S.area === id));
    return r.el;
  });
  for (const id of picks.keys()) if (!list.some((x) => key(x.space, x.id) === id)) picks.delete(id);
  if (list.length) els.push((renderAreas.edit ??= h("button", { type: "button", class: "button square area-edit", "aria-haspopup": "dialog", "aria-label": t("areas"), title: t("areas"), on: { click: () => act.areas() } }, icon("draft"))));
  reconcile(el, els);
}
/** What the filter says of the chosen one: the whole state, who wrote it and when. */
export function areaSaid(area) {
  return h("div", { class: "area-said" }, h("span", { class: "area-only" }, dot(area), h("span", { text: t("areaFiltered", { name: area.name }) })),
    area.state && h("p", {}, h("span", { text: area.state }), " ", h("span", { class: "hint", text: [author(area.stateBy, area.space), when(area.stateAt)].join(", ") })));
}

// ---------- in the panel ----------
export function areasPanel(first, act, { explain, shut }) {
  const load = async (space) => areasOf(space);
  const head = (area) => [h("span", { class: "stored-title area-name" }, dot(area), h("span", { text: area.name })), h("span", { class: "hint", text: area.state || t("areaNoState") })];
  const fields = (area) => {
    const name = h("input", { type: "text", maxlength: 40, autocomplete: "off" }), state = h("input", { type: "text", maxlength: 140, autocomplete: "off" });
    const color = h("select", {}, !area && h("option", { value: "", text: t("colorAny") }), ...Object.entries(COLORS).map(([id, word]) => h("option", { value: id, text: t(word) })));
    const sample = dot({ color: area?.color || "" });
    name.value = area?.name || ""; state.value = area?.state || ""; color.value = area?.color || "";
    color.addEventListener("change", () => { sample.dataset.color = color.value; });
    const colors = control(t("fieldColor"), color);
    colors.firstChild.after(h("div", { class: "color-pick" }, sample, color));
    return { name, nodes: [control(t("fieldName"), name), control(t("fieldState"), state, { hint: t("fieldStateHint"), optional: true }), colors],
      read: () => ({ name: name.value.replace(/\s+/g, " ").trim(), color: color.value, state: state.value.replace(/\s+/g, " ").trim() }) };
  };
  const extra = (area, { work, draw, space }) => {
    const ids = areasOf(space).map((x) => x.id), at = ids.indexOf(area.id);
    const move = (word, sign, step) => {
      const b = h("button", { type: "button", class: "button square", "aria-label": t(word, { name: area.name }), title: t(word, { name: area.name }), on: { click: () => work(async () => {
        const order = areasOf(space).map((x) => x.id), from = order.indexOf(area.id), to = from + step;
        if (to < 0 || to >= order.length) return;
        order.splice(to, 0, ...order.splice(from, 1));
        await act.orderAreas(space, order);
        await draw();
        b.focus();
      }) } }, icon(sign));
      b.disabled = at + step < 0 || at + step >= ids.length;
      return b;
    };
    return [move("moveUp", "up", -1), move("moveDown", "down", 1), button("putAway", () => work(async () => { await act.changeArea(space, area.id, { archived: true }); await draw(); }), "push")];
  };
  const after = (space, draw) => {
    const away = all(space).filter((x) => x.archived);
    if (!away.length) return [];
    return [h("details", { class: "fold" }, h("summary", {}, t("areasAway"), h("span", { class: "hint", text: away.length })), h("ul", { class: "put-away" }, ...away.map((area) => {
      const problem = h("p", { class: "problem", role: "alert" });
      return h("li", {}, h("span", { class: "area-name" }, dot(area), h("span", { text: area.name })), h("button", { type: "button", class: "button", "aria-label": t("bringBack") + ": " + area.name, text: t("bringBack"), on: { click: async () => {
        try { await act.changeArea(space, area.id, { archived: false }); await draw(); } catch (error) { problem.textContent = explain(error); }
      } } }), problem);
    })))];
  };
  const clean = (values) => Object.fromEntries(Object.entries(values).filter(([, value]) => value));
  const list = roster(first, { load, head, fields, extra, after, explain, shut, fresh: "areaNew", none: "areasNone", create: (space, values) => act.newArea(space, clean(values)), change: act.changeArea });
  list.el.prepend(h("p", { class: "hint", text: t("areasHint") }));
  return list;
}
