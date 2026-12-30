// The archive: cards that were done and put away. They are looked for here, read, and brought back.
import { h, icon, memory, safeUrl, externalLink } from "/util.js";
import { t, when, list } from "/strings.js";
import { S, many, spaceName, askName } from "/board.js";
import { comments, history } from "/talk.js";

const button = (key, fn, extra = "") => h("button", { type: "button", class: "button " + extra, text: t(key), on: { click: fn } });
/** What shows that a card is done: a link when it is one, otherwise the sentence. */
export const proofOf = (card, props) => externalLink(card.proof, props, icon("out"), h("span", { text: t("openProof") }), h("span", { class: "sr", text: ", " + t("newTab") }));
/** The cards that can go to the archive: not those of the example, nor those that mirror a conversation. */
export const storable = (card) => card.column === "done" && !card.readOnly && card.source !== "demo";

/** `act`: read(space, search, after), all(space), back(card), drop(card) and what the comments and the history need. */
export function archive(first, act, { explain }) {
  const pick = many() && h("select", { id: "field-space" }, ...S.spaces.map((x) => h("option", { value: x.id, text: spaceName(x.id) })));
  if (pick) { pick.value = first; if (!pick.value) pick.selectedIndex = 0; pick.addEventListener("change", () => { memory.set("last-space", pick.value); rest(); load(); }); }
  const space = () => (pick ? pick.value : S.spaces[0].id);
  const search = h("input", { id: "archive-search", type: "search", maxlength: 80, autocomplete: "off", spellcheck: "false" });
  const found = h("p", { class: "quiet", role: "status" }), problem = h("p", { class: "problem", role: "alert" }), all = h("ul", { class: "stored" });
  const more = h("button", { type: "button", class: "button", hidden: true, on: { click: () => load(true) } }), foot = h("div", { class: "actions" });
  let turn = 0, wait = null, total = 0;

  /** Rows that were already there stay as they are: one of them may be open. */
  async function load(next = false) {
    const mine = ++turn, words = search.value.trim();
    try {
      const page = await act.read(space(), words, next ? all.children.length : 0);
      if (mine !== turn) return;
      const known = new Map([...all.children].map((row) => [row.dataset.id, row])), rows = page.cards.map((card) => known.get(card.id) || row(card)), focused = document.activeElement;
      if (next) all.append(...rows); else all.replaceChildren(...rows);
      if (next && rows.length) rows[0].querySelector("summary").focus();
      else if (focused.isConnected && all.contains(focused)) focused.focus();
      total = page.total;
      found.textContent = total || words ? t("archiveFound", { n: total }) : t("archiveEmpty");
      const left = total - all.children.length;
      more.hidden = left <= 0;
      more.textContent = t("showMore", { n: Math.min(50, left) });
      problem.textContent = "";
    } catch (error) { if (mine === turn) problem.textContent = explain(error); }
  }
  function row(card) {
    const box = h("div", { class: "stored-body" }), trouble = h("p", { class: "problem", role: "alert" }), actions = h("div", { class: "actions" });
    const li = h("li", { data: { id: card.id } }, h("details", { on: { toggle: (event) => { if (event.target.open && !box.childElementCount) open(); } } },
      h("summary", {}, h("span", { class: "stored-title", text: card.title }), h("span", { class: "hint", text: [card.project, t("archivedOn", { when: when(card.archived) })].filter(Boolean).join(" · ") })), box));
    const gone = async (work) => {
      const near = li.nextElementSibling || li.previousElementSibling;
      try { await work(); } catch (error) { trouble.textContent = explain(error); return; }
      li.remove();
      (near ? near.querySelector("summary") : search).focus();
      await load();
    };
    const usual = () => actions.replaceChildren(button("bringBack", () => gone(() => act.back(card))), button("remove", () => {
      const no = button("keep", () => { usual(); actions.lastElementChild.focus(); });
      actions.replaceChildren(h("p", { class: "question", role: "alert", text: t("removeAsk") }), button("remove", () => gone(() => act.drop(card)), "danger"), no);
      no.focus();
    }, "danger push"));
    const fact = (name, value) => (value ? [h("dt", { text: name }), h("dd", { text: value })] : []);
    function open() {
      usual();
      const link = externalLink(card.link, { class: "button" }, icon("out"), h("span", { text: t("openLink") }), h("span", { class: "sr", text: ", " + t("newTab") })), proof = proofOf(card, { class: "button" });
      box.replaceChildren(...[
        card.note && h("p", { class: "note", text: card.note }),
        h("dl", { class: "facts" }, ...Object.entries(card.brief || {}).flatMap(([id, value]) => fact(askName(id, card.space), value)), ...fact(t("fieldProof"), !safeUrl(card.proof) && card.proof),
          ...fact(t("fieldAssignee"), card.assignee), ...fact(t("fieldTags"), card.tags && list(card.tags)), ...fact(t("finished"), card.doneAt && when(card.doneAt))),
        (link || proof) && h("div", { class: "actions" }, ...[proof, link].filter(Boolean)),
        card.comments && comments(card, { read: () => act.comments(card), explain }).el,
        history(card, { read: () => act.history(card), explain }).el, actions, trouble,
      ].filter(Boolean));
    }
    return li;
  }
  const ready = () => [...S.cards.values()].filter((card) => card.space === space() && storable(card)).length;
  /** All that is done, at once. It can be undone only one by one, so it asks. */
  function rest() {
    const n = ready();
    if (foot.querySelector(".question") && n) return;
    foot.replaceChildren(...(n ? [button("archiveAll", () => {
      const no = button("notNow", () => { foot.replaceChildren(); rest(); foot.firstChild?.focus(); });
      foot.replaceChildren(h("p", { class: "question", role: "alert", text: t("archiveAllAsk", { n: ready() }) }), button("archiveAll", async () => {
        try { await act.all(space()); foot.replaceChildren(); search.focus(); rest(); await load(); } catch (error) { problem.textContent = explain(error); }
      }), no);
      no.focus();
    })] : []));
  }
  search.addEventListener("input", () => { clearTimeout(wait); wait = setTimeout(load, 200); });
  const el = h("div", { class: "form" }, pick && h("div", {}, h("label", { for: "field-space", text: t("fieldSpace") }), pick), h("div", {}, h("label", { for: "archive-search", text: t("archiveSearch") }), search), foot, problem, found, all, more);
  rest(); load();
  return { el, search, refresh() { rest(); load(); } };
}
