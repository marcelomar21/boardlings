// The doors of a space: a program that watches for errors leaves them on the board, and can do nothing else.
// The password of a door is on the screen once, right after it is made, and is never kept by the page.
import { h, icon } from "/util.js";
import { t, when } from "/strings.js";
import { field } from "/form.js";

const button = (key, fn, extra = "") => h("button", { type: "button", class: "button " + extra, text: t(key), on: { click: fn } });
/** What to type in a terminal to send the first one. */
const curl = (password) => `curl ${location.origin}/door/errors \\\n  -H "Authorization: Bearer ${password}" \\\n  -H "Content-Type: application/json" \\\n  -d '${JSON.stringify({ fingerprint: "checkout/timeout", title: t("doorSample") })}'`;

/** `act`: list, make and revoke, each for this space. */
export function doorsView({ list, make, revoke }, { explain, shut }) {
  const all = h("ul", { class: "doors" }), none = h("p", { class: "quiet", text: t("doorsNone"), hidden: true }), problem = h("p", { class: "problem", role: "alert" }), fresh = h("div", { class: "fresh", role: "status" });
  const name = h("input", { type: "text", maxlength: 40, autocomplete: "off", autocapitalize: "none", spellcheck: "false" }), limit = h("input", { type: "number", min: 1, max: 1000, step: 1, inputmode: "numeric" });
  const again = h("select", {}, h("option", { value: "reopen", text: t("doorReopen") }), h("option", { value: "new", text: t("doorNew") }));
  const go = h("button", { class: "button strong", text: t("doorMake") }), foot = h("div", { class: "actions" }, go);
  limit.value = 60;
  const head = h("h3", { text: t("doorsHere"), tabindex: -1 });

  function row(door) {
    const el = h("li", { data: { door: door.name } });
    const draw = () => el.replaceChildren(
      h("div", {}, h("strong", { text: door.name }), h("p", { class: "hint", text: [t("doorTakes", { n: door.perHour }), t(door.whenDone === "new" ? "doorNew" : "doorReopen"), t("doorSince", { when: when(door.created) })].join(" · ") })),
      h("button", { type: "button", class: "button", "aria-label": t("doorRevokeName", { name: door.name }), text: t("doorRevoke"), on: { click: ask } }));
    const ask = () => {
      const no = button("keep", () => { draw(); el.querySelector("button").focus(); });
      el.replaceChildren(h("div", { class: "actions" }, h("p", { class: "question", role: "alert", text: t("doorRevokeAsk", { name: door.name }) }), button("doorRevoke", async () => {
        try { await revoke(door.name); if (fresh.dataset.door === door.name) fresh.replaceChildren(); await load(); head.focus(); } catch (error) { problem.textContent = explain(error); }
      }, "danger"), no));
      no.focus();
    };
    draw();
    return el;
  }
  async function load() {
    try {
      const doors = await list();
      all.replaceChildren(...doors.map(row));
      none.hidden = !!doors.length;
      problem.textContent = "";
    } catch (error) { problem.textContent = explain(error); }
  }
  /** One text to take away, and a button that takes it. */
  function take(label, text) {
    const said = h("span", { class: "hint", role: "status" }), code = h("code", { tabindex: 0, text });
    return h("div", { class: "take" }, h("h4", { text: t(label) }), code, h("div", { class: "actions" }, button("copy", async () => {
      try { await navigator.clipboard.writeText(text); said.textContent = t("copied"); }
      catch { getSelection().selectAllChildren(code); said.textContent = t("copyByHand"); } // a page without https may not write there
    }), said));
  }
  const form = h("form", { class: "form", novalidate: true, on: {
    input: () => { if (foot.firstChild !== go) foot.replaceChildren(go); },
    submit: async (event) => {
      event.preventDefault();
      if (go.disabled) return;
      const wanted = name.value.trim(), n = Number(limit.value), wrong = [[name, /^[A-Za-z0-9][A-Za-z0-9._-]*$/.test(wanted) ? "" : t("doorNameRule")], [limit, Number.isInteger(n) && n >= 1 && n <= 1000 ? "" : t("doorLimitRule")]];
      for (const [input, text] of wrong) form.querySelector("#problem-" + input.name).textContent = text;
      const first = wrong.find((x) => x[1]);
      if (first) return first[0].focus();
      go.disabled = true;
      try {
        const { door, password } = await make({ name: wanted, perHour: n, whenDone: again.value });
        name.value = "";
        fresh.dataset.door = door.name;
        fresh.replaceChildren(h("h3", { text: t("doorMade", { name: door.name }), tabindex: -1 }), h("p", { text: t("doorOnce") }), take("doorPassword", password), take("doorTry", curl(password)));
        await load();
        fresh.firstChild.focus();
      } catch (error) { form.querySelector("#problem-doorName").textContent = explain(error); name.focus(); } finally { go.disabled = false; }
    },
  } }, h("h3", { text: t("doorAdd") }), field("doorName", "doorName", name, { hint: "doorNameHint" }), field("doorLimit", "doorLimit", limit, { hint: "doorLimitHint" }), field("doorAgain", "doorAgain", again), foot);
  const el = h("div", { class: "door-view" },
    h("div", { class: "reads" }, h("p", { text: t("doorsText") }), h("ul", { class: "no" }, h("li", {}, icon("close"), h("span", { text: t("doorsNever") })))),
    fresh, h("section", {}, head, all, none, problem), form);
  load();
  return {
    el, dirty: () => !!name.value.trim(),
    ask() {
      const no = button("keepEditing", () => { foot.replaceChildren(go); name.focus(); });
      foot.replaceChildren(h("p", { class: "question", role: "alert", text: t("discardAsk") }), button("discard", shut, "danger"), no);
      no.focus();
    },
  };
}
