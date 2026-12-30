// The people who may enter, and what each one opens. Only an owner gets here, and the server checks it again on every request.
import { h, icon, byId } from "/util.js";
import { t, list } from "/strings.js";
import { S, many, spaceName, toast } from "/board.js";
import { openWith, explain } from "/panel.js";

let send = null; // talks to the server
const button = (key, fn, extra = "") => h("button", { type: "button", class: "button " + extra, text: t(key), on: { click: fn } });
const path = (email) => "/api/people/" + encodeURIComponent(email);

function whatOpens(person) {
  if (person.role === "owner") return t("peopleOwner");
  const names = person.spaces.map(spaceName).join(", ") || t("peopleNothing");
  return person.t3 ? t("peopleGuestT3", { names }) : t("peopleGuest", { names });
}
/** The spaces that have the name of this guest, who then finishes there what waits for one person alone. */
const settled = (person) => person.settles?.length ? list(person.settles.map(spaceName)) : "";
function choice(id, label, props = {}) {
  const box = h("input", { type: "checkbox", id, ...props });
  return { box, el: h("div", { class: "check" }, box, h("label", { for: id, text: label })) };
}

export async function openPeople() {
  const list = h("ul", { class: "people", id: "people-list" }), wrong = h("p", { class: "problem", role: "alert" }), form = h("div", {});
  openWith({ kind: "people" }, t("people"), h("p", { class: "hint", text: t("peopleHint") }), wrong, list, form);
  const isOpen = () => list.isConnected;
  /** Draws the list the server answered with, and an empty form. `focus`: the keyboard was on something that goes away. */
  const draw = ({ people, me }, focus) => {
    if (!isOpen()) return;
    wrong.textContent = "";
    list.replaceChildren(...people.map((person) => row(person, person.email === me)));
    write(null);
    if (focus) form.querySelector("input").focus();
  };
  const row = (person, mine) => {
    const actions = h("div", { class: "actions" }), name = h("p", { class: "person-name" }, person.email, mine && h("span", { class: "tag", text: t("peopleYou") })), settles = settled(person);
    const problem = h("p", { class: "problem", role: "alert" });
    /** A button that asks first. */
    const asks = (key, question, address, done) => {
      const first = button(key, () => {
        const keep = button("keep", () => { rest(); first.focus(); });
        actions.replaceChildren(h("p", { class: "question", role: "alert", text: question }), button(key, async (event) => {
          event.currentTarget.disabled = true;
          try { draw(await send("DELETE", address), true); toast(t(done)); }
          catch (error) { rest(); problem.textContent = explain(error); first.focus(); }
        }, "danger"), keep);
        keep.focus();
      }, "danger");
      return first;
    };
    const own = { email: person.email }, all = [
      button("peopleChange", () => write(person)),
      person.linked && asks("peopleRelease", t(mine ? "peopleReleaseMe" : "peopleReleaseAsk", own), path(person.email) + "/account", "peopleReleased"),
      asks("peopleRemove", t(mine ? "peopleRemoveMe" : "peopleRemoveAsk", own), path(person.email), "peopleGone"),
    ].filter(Boolean);
    for (const b of all) b.setAttribute("aria-label", b.textContent + ": " + person.email);
    const rest = () => { problem.textContent = ""; actions.replaceChildren(...all); };
    rest();
    return h("li", { class: "person" }, name, h("p", { class: "hint", text: whatOpens(person) }), h("p", { class: "hint", text: t("peopleName", { name: person.name }) }), settles && h("p", { class: "reason", data: { reason: "settles" } }, icon("person"), h("span", { text: t("peopleSettles", { names: settles }) })), problem, actions);
  };
  /** The form, empty or with somebody who is on the list. */
  const write = (person) => {
    const email = h("input", { type: "email", id: "person-email", autocomplete: "off", autocapitalize: "none", spellcheck: "false", maxlength: 254, required: true, "aria-describedby": "person-problem" });
    const role = h("select", { id: "person-role" }, h("option", { value: "guest", text: t("roleGuest") }), h("option", { value: "owner", text: t("roleOwner") }));
    const opens = S.spaces.map((x) => ({ id: x.id, ...choice("person-space-" + x.id, spaceName(x.id)) })), t3 = choice("person-t3", t("peopleT3"));
    const spaces = h("fieldset", { class: "checks" }, h("legend", { text: t("peopleSpaces") }), ...opens.map((x) => x.el)), problem = h("p", { class: "problem", id: "person-problem", role: "alert" });
    const go = h("button", { class: "button strong", text: t(person ? "save" : "peopleAdd") });
    email.value = person?.email || ""; email.readOnly = !!person; role.value = person?.role || "guest"; t3.box.checked = person?.role === "guest" && person.t3;
    // With a single space there is nothing to choose.
    for (const x of opens) x.box.checked = person?.role === "guest" ? person.spaces.includes(x.id) : !many();
    const fit = () => { const guest = role.value === "guest"; spaces.hidden = !guest; t3.el.hidden = !guest; };
    role.addEventListener("change", fit);
    fit();
    form.replaceChildren(h("form", { class: "form", novalidate: true, "aria-labelledby": "person-head", on: { submit: async (event) => {
      event.preventDefault();
      if (go.disabled) return;
      problem.textContent = "";
      email.removeAttribute("aria-invalid");
      const body = { email: email.value.trim(), role: role.value, spaces: opens.filter((x) => x.box.checked).map((x) => x.id), t3: t3.box.checked };
      if (!body.email) { problem.textContent = t("badEmail"); email.setAttribute("aria-invalid", "true"); return email.focus(); }
      if (body.role === "guest" && !body.spaces.length) { problem.textContent = t("needSpace"); return opens[0]?.box.focus(); }
      go.disabled = true;
      try {
        const answer = await send("POST", "/api/people", body), settles = settled(answer.people.find((x) => x.email === body.email.toLowerCase()) || {});
        draw(answer, true);
        // Said out loud too, since the line on the list may be out of sight.
        toast([t(person ? "saved" : "peopleAdded"), settles && t("peopleSettles", { names: settles })].filter(Boolean).join(" "));
      }
      catch (error) { problem.textContent = explain(error); if (error.code === "bad_email") { email.setAttribute("aria-invalid", "true"); email.focus(); } }
      finally { go.disabled = false; }
    } } },
      h("h3", { id: "person-head", text: t(person ? "peopleChange" : "peopleNew") }),
      h("div", { class: "field" }, h("label", { for: "person-email", text: t("email") }), email),
      h("div", { class: "field" }, h("label", { for: "person-role", text: t("role") }), role),
      spaces, t3.el, problem, h("div", { class: "actions" }, go, person && button("cancel", () => { write(null); form.querySelector("input").focus(); }))));
    if (person) { form.scrollIntoView({ block: "nearest" }); role.focus(); }
  };
  try { draw(await send("GET", "/api/people")); } catch (error) { if (isOpen()) wrong.textContent = explain(error); }
}
export function mountPeople(ask) {
  send = ask;
  byId("people").prepend(icon("person"));
  byId("people").addEventListener("click", openPeople);
}
