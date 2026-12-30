// The machines behind T3 Code: their names, who stopped answering, which space each project goes to and what stays off the board. The names
// only show when there is more than one machine.
import { h, icon, byId, isLoopback, safeUrl } from "/util.js";
import { t, lately } from "/strings.js";
import { S, many, spaceName, toast } from "/board.js";
import { field } from "/form.js";

/** T3 Code names the machines linked to it, never its own. */
const several = () => [...S.cards.values()].some((card) => card.machine != null);
const named = (name) => name || t("machineUnnamed");
function own() {
  if (!isLoopback(S.t3.origin)) return safeUrl(S.t3.origin) ? new URL(S.t3.origin).host : t("machineOwn");
  return t(isLoopback(location.origin) ? "machineHere" : "machineBoard");
}
/** The machine of a conversation, or null when saying it would tell nothing. */
export const machineOf = (card) => (card.source !== "t3" || !several() ? null : card.machine == null ? own() : named(card.machine));
/** A card of a machine without contact is there to be read. Nobody is on it, and it does not ask for anything. */
export const counts = (card) => !card.lostSince || !["you", "working"].includes(card.column);
export const lostText = (card) => card.lostSince && t("machineLostSince", { when: lately(card.lostSince, Date.now() + S.skew) });

const STATE = { connected: ["done", "t3On"], connecting: ["waiting", "liveStarting"], expired: ["failed", "machineExpired"] };
function stateLine({ state, since }) {
  const [sign, key] = STATE[state] || ["failed"];
  return h("p", { class: "machine-state", data: { state } }, icon(sign), h("span", { text: key || !since ? t(key || "machineLost") : t("machineLostSince", { when: lately(since, Date.now() + S.skew) }) }));
}

const OUT = "-"; // in the list of spaces: none of them
/** The machines, and which space each project goes to, or none. `mine` is the open panel. */
export async function drawMachines(mine, isOpen, act, explain) {
  const box = byId("t3-places"), on = ["connected", "lost"].includes(S.t3.state);
  // What is on the board says when to ask again. A machine without cards is seen by asking from time to time.
  const seen = [...new Set([...S.cards.values()].filter((card) => card.source === "t3").map((card) => JSON.stringify([card.machine, card.lostSince])))].sort();
  const key = on ? JSON.stringify([S.spaces.map((x) => [x.id, x.name]), S.t3.state, S.t3.threads, seen, Math.floor(Date.now() / (mine.leave.recent() ? 3000 : 15000))]) : null;
  if (mine.places === key) return;
  mine.places = key;
  if (!key) { box.hidden = true; mine.drawn = null; return box.replaceChildren(); }
  let said = { projects: [], machines: [], leftOut: 0 }, wrong = "";
  try { said = await act.t3Projects(); } catch (error) { wrong = explain(error); mine.places = null; }
  if (!isOpen() || (mine.places !== key && mine.places !== null)) return;
  mine.leave.hear(said.leaveOut);
  // The same answer again leaves the lists, the focus and an open choice alone. How many stay off the board shows somewhere else.
  const answer = JSON.stringify([{ ...said, leaveOut: null }, wrong, S.spaces, many()]);
  if (mine.drawn === answer) return;
  mine.drawn = answer;
  const more = said.machines.length > 1, had = box.contains(document.activeElement) ? document.activeElement.id : null;
  const problem = h("p", { class: "problem", role: "alert", text: wrong });
  const rows = (id) => said.projects.filter((x) => x.machine === id).map((project) => {
    const pick = h("select", { id: "place-" + said.projects.indexOf(project) }, ...S.spaces.map((x) => h("option", { value: x.id, text: many() ? spaceName(x.id) : t("placeIn") })), h("option", { value: OUT, text: t("placeOut") }));
    const put = () => { pick.value = project.left ? OUT : project.space; };
    put();
    pick.addEventListener("change", async () => {
      problem.textContent = "";
      pick.disabled = true;
      try {
        const now = await (pick.value === OUT ? act.t3Leave(project.id) : act.t3Send(project.id, pick.value));
        project.left = pick.value === OUT;
        if (!project.left) project.space = pick.value;
        mine.drawn = null;
        mine.leave.hear(now.leaveOut, true);
      } catch (error) { problem.textContent = explain(error); put(); }
      pick.disabled = false;
      pick.focus();
    });
    return h("div", { class: "place" }, h("label", { for: pick.id, text: project.name }), pick);
  });
  const all = more
    ? said.machines.map((machine, i) => h("div", { class: "machine-group", role: "group", "aria-labelledby": "machine-" + i }, h("h4", { id: "machine-" + i, text: machine.id === "" ? own() : named(machine.name) }), stateLine(machine), ...rows(machine.id)))
    : rows("");
  box.hidden = !all.length && !wrong;
  box.replaceChildren(...[
    h("h3", { text: t(many() ? "placesHead" : more ? "machines" : "placesOne") }), many() && h("p", { class: "hint", text: t("placesHint", { name: spaceName("main") }) }), ...all,
    said.leftOut > 0 && h("p", { class: "hint", text: t("machinesLeftOut", { n: said.leftOut }) }), problem,
  ].filter(Boolean));
  if (had) (byId(had) || box.querySelector("select"))?.focus();
}

const MOST = 50, LONGEST = 100; // as many as the server takes
/** What of T3 Code stays off the board. It is here before the first connection too. */
export function leaveForm(act, { explain, shut }) {
  const titles = h("textarea", { rows: 3, autocomplete: "off", autocapitalize: "none", spellcheck: "false", disabled: true }), live = h("input", { type: "checkbox", disabled: true });
  const box = field("leave", "fieldLeaveTitles", titles, { hint: "fieldLeaveTitlesHint" }), problem = box.querySelector(".problem"), count = h("p", { class: "hint", id: "leave-now" });
  const button = (key, fn, extra = "") => h("button", { type: "button", class: "button " + extra, text: t(key), on: { click: fn } });
  const go = h("button", { class: "button", text: t("save"), disabled: true }), foot = h("div", { class: "actions" }, go);
  const read = () => ({ titles: titles.value.split("\n").map((x) => x.replace(/\s+/g, " ").trim()).filter(Boolean), onlyLive: live.checked });
  let start = null, since = 0;
  const dirty = () => !!start && JSON.stringify(read()) !== JSON.stringify(start);
  /** What the server says there is. Text being typed is never replaced. `own`: after a change made here. What comes back in comes with the
   *  next reading, so the page asks again soon. */
  function hear(now, own) {
    if (!now) return;
    if (own) since = Date.now();
    count.hidden = !now.conversations;
    count.textContent = t("leaveNow", { n: now.conversations });
    if (go.disabled && start) return; // on its way
    if (!dirty()) {
      if (JSON.stringify(read()) !== JSON.stringify({ titles: now.titles, onlyLive: now.onlyLive })) { titles.value = now.titles.join("\n"); live.checked = now.onlyLive; }
      start = read();
    }
    if (go.disabled) problem.textContent = "";
    for (const x of [titles, live, go]) x.disabled = false;
  }
  function ask() {
    const no = button("keepEditing", () => { foot.replaceChildren(go); titles.focus(); });
    foot.replaceChildren(h("p", { class: "question", role: "alert", text: t("discardAsk") }), button("discard", shut, "danger"), no);
    no.focus();
  }
  const form = h("form", { class: "form", novalidate: true, on: {
    input: () => { if (foot.firstChild !== go) foot.replaceChildren(go); },
    submit: async (event) => {
      event.preventDefault();
      if (go.disabled) return;
      const values = read(), changed = Object.fromEntries(Object.entries(values).filter(([key, value]) => JSON.stringify(value) !== JSON.stringify(start[key]))), wrong = values.titles.length > MOST || values.titles.some((x) => [...x].length > LONGEST);
      problem.textContent = wrong ? t("errLeaveTitles") : "";
      if (wrong) return titles.focus();
      if (!dirty()) return toast(t("saved"));
      go.disabled = true;
      try { const now = await act.t3LeaveOut(changed); start = values; go.disabled = false; hear(now.leaveOut, true); toast(t("saved")); }
      catch (error) { problem.textContent = explain(error); }
      go.disabled = false;
    },
  } }, box, h("label", { class: "check" }, live, h("span", {}, h("strong", { text: t("leaveLive") }), h("span", { class: "hint", text: t("leaveLiveHint") }))), count, foot);
  count.hidden = true;
  act.t3Projects().then((said) => hear(said.leaveOut), (error) => { problem.textContent = explain(error); });
  return { el: h("section", { class: "places", id: "t3-leave" }, h("h3", { text: t("leaveHead") }), h("p", { class: "hint", text: t("leaveHint") }), form), hear, dirty, ask, recent: () => Date.now() - since < 20000 };
}
