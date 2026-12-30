// The rules of a space: what a card for an agent has to say, and what only the person can settle.
import { h, icon } from "/util.js";
import { t } from "/strings.js";
import { S, KNOWN, many, spaceName, askNamed } from "/board.js";
import { field, split } from "/form.js";

const button = (key, fn, extra = "") => h("button", { type: "button", class: "button " + extra, text: t(key), on: { click: fn } });
const MOST = 6; // as many as the server takes

export function rulesForm(first, submit, { explain, shut, doors }) {
  const pick = many() && h("select", {}, ...S.spaces.map((x) => h("option", { value: x.id, text: spaceName(x.id) })));
  if (pick) { pick.value = first; if (!pick.value) pick.selectedIndex = 0; }
  const space = () => (pick ? pick.value : S.spaces[0].id);
  const boxes = Object.fromEntries(KNOWN.map((id) => [id, h("input", { type: "checkbox", value: id })]));
  const owner = h("input", { type: "text", maxlength: 80, autocomplete: "off" }), tag = h("input", { type: "text", maxlength: 30, autocomplete: "off" });
  const hidden = h("input", { type: "text", maxlength: 1000, autocomplete: "off", autocapitalize: "none", spellcheck: "false" });
  const proof = h("input", { type: "checkbox", id: "field-proof" });
  const own = h("ol", { class: "own" }), plus = button("askAdd", () => { add({}); follow(); own.lastElementChild.querySelector("input").focus(); });
  const notice = h("p", { class: "notice", role: "status" }), problem = h("p", { class: "problem", role: "alert" }), go = h("button", { class: "button strong", text: t("save") }), foot = h("div", { class: "actions keep" }, go);

  function add({ id = "", name = "", example = "" }) {
    const ask = h("input", { type: "text", maxlength: 40, autocomplete: "off", class: "own-name" }), like = h("input", { type: "text", maxlength: 200, autocomplete: "off", class: "own-like" });
    ask.value = name; like.value = example || "";
    const row = h("li", { data: { id } }, h("span", { class: "hint", "aria-hidden": "true" }), ask, like, h("button", { type: "button", class: "button square", on: { click: () => { const near = row.previousElementSibling || row.nextElementSibling; row.remove(); follow(); (near ? near.querySelector("input") : plus).focus(); } } }, icon("close")));
    own.append(row);
  }
  /** Numbers the questions, for whoever does not see where they are. */
  function follow() {
    const rows = [...own.children];
    own.hidden = !rows.length;
    for (const [i, row] of rows.entries()) {
      const [ask, like] = row.querySelectorAll("input"), n = i + 1;
      ask.setAttribute("aria-label", t("askName", { n })); row.querySelector(".hint").textContent = t("askName", { n });
      like.setAttribute("aria-label", t("askLike", { n })); like.placeholder = t("askLike", { n });
      row.querySelector("button").setAttribute("aria-label", t("askRemove", { n })); row.querySelector("button").title = t("askRemove", { n });
    }
    plus.disabled = rows.length + KNOWN.filter((id) => boxes[id].checked).length >= MOST;
  }
  const read = () => ({
    asks: [...KNOWN.filter((id) => boxes[id].checked), ...[...own.children].map((row) => { const [ask, like] = row.querySelectorAll("input"); return { ...(row.dataset.id && { id: row.dataset.id }), name: ask.value.trim(), example: like.value.trim() }; }).filter((x) => x.name || x.example)],
    owner: owner.value.trim() || null, personTag: tag.value.trim() || null, proof: proof.checked, hiddenTags: split(hidden.value),
  });
  let start;
  function fill() {
    const now = S.rules[space()] || { asks: [] };
    for (const id of KNOWN) boxes[id].checked = now.asks.some((x) => x.id === id);
    own.replaceChildren();
    for (const ask of now.asks) if (ask.own) add(ask);
    owner.value = now.owner || ""; tag.value = now.personTag || ""; proof.checked = !!now.proof; hidden.value = (now.hiddenTags || []).join(", ");
    follow();
    start = read();
  }
  const changes = () => { const now = read(); return Object.fromEntries(Object.entries(now).filter(([key, value]) => JSON.stringify(value) !== JSON.stringify(start[key]))); };
  const dirty = () => Object.keys(changes()).length > 0;
  function ask() {
    const no = button("keepEditing", () => { foot.replaceChildren(go); go.focus(); });
    foot.replaceChildren(h("p", { class: "question", role: "alert", text: t("discardAsk") }), button("discard", shut, "danger"), no);
    no.focus();
  }
  let was = space();
  // One space at a time: what was changed in the first is not carried to the second, nor lost without a word.
  pick && pick.addEventListener("change", () => { if (dirty()) { pick.value = was; return ask(); } was = pick.value; fill(); });
  fill();
  const check = (id) => { const words = askNamed({ id }); return h("label", { class: "check" }, boxes[id], h("span", {}, h("strong", { text: words.name }), h("span", { class: "hint", text: t("exampleIs", { example: words.example }) }))); };
  const form = h("form", { class: "form", novalidate: true, on: {
    input: () => { if (foot.firstChild !== go) foot.replaceChildren(go); follow(); },
    submit: async (event) => {
      event.preventDefault();
      if (go.disabled) return;
      const values = read(), unnamed = [...own.children].find((row) => !row.querySelector(".own-name").value.trim() && row.querySelector(".own-like").value.trim());
      problem.textContent = unnamed ? t("askNeedsName") : "";
      if (unnamed) return unnamed.querySelector(".own-name").focus();
      const half = !values.owner !== !values.personTag, empty = values.owner ? tag : owner;
      form.querySelector("#problem-" + empty.name).textContent = half ? t("settingsHalf") : "";
      if (half) return empty.focus();
      if (!dirty()) return shut();
      go.disabled = true;
      try { await submit(space(), changes()); } catch (error) { notice.textContent = explain(error); } finally { go.disabled = false; }
    },
  } },
    pick && field("space", "fieldSpace", pick),
    h("fieldset", { class: "group" }, h("legend", { text: t("settingsAsk") }), h("p", { class: "hint", text: t("settingsAskHint") }), ...KNOWN.map(check), own, problem, h("div", {}, plus)),
    h("fieldset", { class: "group" }, h("legend", { text: t("settingsYou") }), h("p", { class: "hint", text: t("settingsYouHint") }), field("owner", "fieldOwner", owner, { optional: true }), field("personTag", "fieldPersonTag", tag, { optional: true })),
    h("fieldset", { class: "group" }, h("legend", { text: t("settingsTags") }), h("p", { class: "hint", text: t("settingsTagsHint") }), field("hiddenTags", "fieldHiddenTags", hidden, { optional: true, hint: "fieldHiddenTagsHint" })),
    h("fieldset", { class: "group" }, h("legend", { text: t("settingsDone") }), h("label", { class: "check" }, proof, h("span", {}, h("strong", { text: t("settingsProof") }), h("span", { class: "hint", text: t("settingsProofHint") })))),
    h("fieldset", { class: "group" }, h("legend", { text: t("doors") }), h("p", { class: "hint", text: t("doorsHint") }), h("div", {}, button("doorsOpen", () => { if (dirty()) notice.textContent = t("saveFirst"); else doors(space()); }))),
    notice, foot);
  return { form, dirty, ask, settle() { start = read(); } };
}
