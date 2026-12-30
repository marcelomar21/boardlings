// The archive: cards that were done and put away. They are looked for here, read, and brought back.
import { h, icon, memory, reconcile, redraw, isLink, linkIn, externalLink } from "/util.js";
import { t, when, list } from "/strings.js";
import { S, many, guest, spaceName, askName } from "/board.js";
import { author, comments, history } from "/talk.js";

const button = (key, fn, extra = "") => h("button", { type: "button", class: "button " + extra, text: t(key), on: { click: fn } });
/** The address in what shows that a card is done. The sentence around it is shown apart. */
export const proofOf = (card, props) => externalLink(linkIn(card.proof), props, icon("out"), h("span", { text: t("openProof") }), h("span", { class: "sr", text: ", " + t("newTab") }));
/** The cards that can go to the archive: not those of the example, nor those that mirror a conversation. */
export const storable = (card) => card.column === "done" && !card.readOnly && card.source !== "demo";

/** `act`: read(space, search, after), all(space), back(card), drop(card) and what the comments and the history need. */
export function archive(first, act, { explain, words = "" }) {
  const pick = many() && h("select", { id: "field-space" }, ...S.spaces.map((x) => h("option", { value: x.id, text: spaceName(x.id) })));
  if (pick) { pick.value = first; if (!pick.value) pick.selectedIndex = 0; pick.addEventListener("change", () => { memory.set("last-space", pick.value); rest(); load(); }); }
  const space = () => (pick ? pick.value : S.spaces[0].id);
  const search = h("input", { id: "archive-search", type: "search", maxlength: 80, autocomplete: "off", spellcheck: "false" });
  const found = h("p", { class: "quiet", role: "status" }), problem = h("p", { class: "problem", role: "alert" }), all = h("ul", { class: "stored" });
  const more = h("button", { type: "button", class: "button", hidden: true, on: { click: () => load({ next: true }) } }), foot = h("div", { class: "actions" });
  let turn = 0, wait = null, soon = null, total = 0, anew = false;
  const shows = new WeakMap(); // for each row, how it shows its card as it is now

  /** Rows that were already there stay as they are: one of them may be open. `keep`: as many as are on the screen, not only the first page. */
  async function load({ next = false, keep = false } = {}) {
    const mine = ++turn, words = search.value.trim(), want = keep ? all.children.length : 0;
    try {
      let page = await act.read(space(), words, next ? all.children.length : 0);
      const cards = new Map(page.cards.map((card) => [card.id, card])); // one that enters meanwhile pushes another into the next page
      for (let read = page.cards.length; mine === turn && read < want && page.cards.length; read += page.cards.length) {
        page = await act.read(space(), words, read);
        for (const card of page.cards) cards.set(card.id, card);
      }
      if (mine !== turn) return;
      if (anew) { anew = false; for (const el of all.children) if (cards.has(el.dataset.id)) shows.get(el)(cards.get(el.dataset.id)); }
      const known = new Map([...all.children].map((row) => [row.dataset.id, row])), focused = document.activeElement, within = all.contains(focused);
      const rows = [...cards.values()].map((card) => known.get(card.id) || row(card));
      if (next) all.append(...rows); else reconcile(all, rows); // a row that stays is not touched, so it keeps the focus
      if (next && rows.length) rows[0].querySelector("summary").focus();
      else if (within && document.activeElement !== focused) (focused.isConnected ? focused : search).focus();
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
      await load({ keep: true });
    };
    const usual = () => actions.replaceChildren(button("bringBack", () => gone(() => act.back(card))), button("remove", () => {
      const no = button("keep", () => { usual(); actions.lastElementChild.focus(); });
      actions.replaceChildren(h("p", { class: "question", role: "alert", text: t("removeAsk") }), button("remove", () => gone(() => act.drop(card)), "danger"), no);
      no.focus();
    }, "danger push"));
    const fact = (name, value) => (value ? [h("dt", { text: name }), h("dd", { text: value })] : []);
    let talk, past;
    const facts = () => h("dl", { class: "facts" }, ...Object.entries(card.brief || {}).flatMap(([id, value]) => fact(askName(id, card.space), value)), ...fact(t("fieldProof"), !isLink(card.proof) && card.proof),
      ...fact(t("fieldAssignee"), card.assignee), ...fact(t("fieldTags"), card.tags && list(card.tags)), ...fact(t("finished"), card.doneAt && when(card.doneAt)), ...fact(t("provedBy"), card.provedBy && author(card.provedBy)), ...fact(t("archivedBy"), card.archivedBy && author(card.archivedBy)));
    // What was opened stays open, and a question about the card too.
    shows.set(li, (now) => {
      card = now;
      if (!box.childElementCount) return;
      redraw(box.querySelector(".facts"), ...facts().childNodes);
      if (talk) talk.refresh(card, true);
      past.refresh(card, true);
    });
    function open() {
      usual();
      talk = card.comments && comments(card, { read: () => act.comments(card), explain }); past = history(card, { read: () => act.history(card), explain });
      const link = externalLink(card.link, { class: "button" }, icon("out"), h("span", { text: t("openLink") }), h("span", { class: "sr", text: ", " + t("newTab") })), proof = proofOf(card, { class: "button" });
      box.replaceChildren(...[
        card.note && h("p", { class: "note", text: card.note }),
        facts(),
        (link || proof) && h("div", { class: "actions" }, ...[proof, link].filter(Boolean)),
        talk && talk.el, past.el, actions, trouble,
      ].filter(Boolean));
    }
    return li;
  }
  const ready = () => [...S.cards.values()].filter((card) => card.space === space() && storable(card)).length;
  /** All that is done, at once. It can be undone only one by one, so it asks. A guest puts them away one by one. */
  function rest() {
    const n = guest() ? 0 : ready();
    if (foot.firstChild && n) return; // the button, or its question: neither depends on how many there are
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
  search.value = words;
  rest(); load();
  return { el, search,
    /** Something changed on the board. Many changes in a row are read once. `again`: somebody may have another name now. */
    refresh(again) { rest(); anew ||= again; soon ??= setTimeout(() => { soon = null; if (el.isConnected) load({ keep: true }); }, 200); },
  };
}
