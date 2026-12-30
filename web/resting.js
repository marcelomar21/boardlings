// The drawer of the conversations at rest: they stopped, and nobody closed them. Here they are looked for, read and opened.
import { h, icon, reconcile, redraw, externalLink } from "/util.js";
import { t, when } from "/strings.js";
import { S, many, here, spaceName, atRest, says } from "/board.js";
import { machineOf, lostText } from "/machines.js";

const STEP = 50; // rows shown at a time

/** `words`: what is already being looked for. `facts(card)`: the list of what is known about a card. */
export function resting(words, facts) {
  const search = h("input", { id: "resting-search", type: "search", maxlength: 200, autocomplete: "off", spellcheck: "false" });
  const found = h("p", { class: "quiet", role: "status" }), list = h("ul", { class: "stored" }), rows = new Map();
  const more = h("button", { type: "button", class: "button", hidden: true, on: { click: () => { const next = limit; limit += STEP; draw(); list.children[next]?.querySelector("summary").focus(); } } });
  let limit = STEP;
  search.value = words;

  /** A row that was already there stays: it may be open. */
  function row(card) {
    let r = rows.get(card.id);
    if (!r) {
      const summary = h("summary"), body = h("div", { class: "stored-body" });
      rows.set(card.id, (r = { el: h("li", { data: { id: card.id } }, h("details", {}, summary, body)), summary, body, sig: null }));
    }
    const sig = JSON.stringify([card, machineOf(card), lostText(card)]);
    if (sig === r.sig) return r.el;
    r.sig = sig;
    const linked = r.body.contains(document.activeElement);
    const link = externalLink(card.link, { class: "button" }, icon("out"), h("span", { text: t("openConversation") }), h("span", { class: "sr", text: ", " + t("newTab") }));
    redraw(r.summary, h("span", { class: "stored-title", text: card.title }),
      h("span", { class: "hint", text: [many() && S.space === null && spaceName(card.space), card.project, machineOf(card), t("stoppedOn", { when: when(card.doneAt || card.updatedAt) }), lostText(card)].filter(Boolean).join(" · ") }));
    redraw(r.body, ...[facts(card), link && h("div", { class: "actions" }, link)].filter(Boolean));
    if (linked && !r.body.contains(document.activeElement)) (r.body.querySelector("a") || r.summary).focus();
    return r.el;
  }
  function draw() {
    const all = atRest(here), some = all.filter((card) => says(card, search.value)), had = document.activeElement, at = [...list.children].findIndex((li) => li.contains(had));
    reconcile(list, some.slice(0, limit).map(row));
    for (const id of rows.keys()) if (!all.some((card) => card.id === id)) rows.delete(id);
    const text = search.value.trim() ? t("restingSome", { n: some.length, total: all.length }) : t("restingAll", { n: all.length });
    if (found.textContent !== text) found.textContent = text;
    more.hidden = some.length <= limit;
    more.textContent = t("showMore", { n: Math.min(STEP, some.length - limit) });
    // The row someone was on left, or changed places: the keyboard stays near.
    if (at >= 0 && document.activeElement !== had) (had.isConnected ? had : list.children[Math.min(at, list.children.length - 1)]?.querySelector("summary") || search).focus();
  }
  search.addEventListener("input", () => { limit = STEP; draw(); });
  draw();
  return {
    search, draw,
    el: h("div", { class: "form" }, h("p", { class: "hint", text: t("restingHint") }), h("div", {}, h("label", { for: "resting-search", text: t("restingSearch") }), search), found, list, more),
  };
}
