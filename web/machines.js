// The machines behind T3 Code: their names, who stopped answering, and which space each project goes to. The names only show when there is
// more than one machine: whoever has one never sees any of this.
import { h, icon, byId, isLoopback, safeUrl } from "/util.js";
import { t, lately } from "/strings.js";
import { S, many, spaceName } from "/board.js";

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

/** The machines, and which space each project goes to. Neither is there for whoever has one of each. `mine` is the open panel. */
export async function drawMachines(mine, isOpen, act, explain) {
  const box = byId("t3-places"), on = ["connected", "lost"].includes(S.t3.state);
  // What is on the board says when to ask again. A machine without cards is seen by asking from time to time.
  const seen = [...new Set([...S.cards.values()].filter((card) => card.source === "t3").map((card) => JSON.stringify([card.machine, card.lostSince])))].sort();
  const key = on ? JSON.stringify([S.spaces.map((x) => [x.id, x.name]), S.t3.state, seen, Math.floor(Date.now() / 15000)]) : null;
  if (mine.places === key) return;
  mine.places = key;
  if (!key) { box.hidden = true; mine.drawn = null; return box.replaceChildren(); }
  let said = { projects: [], machines: [], leftOut: 0 }, wrong = "";
  try { said = await act.t3Projects(); } catch (error) { wrong = explain(error); mine.places = null; }
  if (!isOpen() || (mine.places !== key && mine.places !== null)) return;
  // The same answer again leaves the lists, the focus and an open choice alone.
  const answer = JSON.stringify([said, wrong, S.spaces, many()]);
  if (mine.drawn === answer) return;
  mine.drawn = answer;
  const more = said.machines.length > 1, had = box.contains(document.activeElement) ? document.activeElement.id : null;
  const problem = h("p", { class: "problem", role: "alert", text: wrong });
  const rows = (id) => (many() ? said.projects.filter((x) => x.machine === id) : []).map((project) => {
    const pick = h("select", { id: "place-" + said.projects.indexOf(project) }, ...S.spaces.map((x) => h("option", { value: x.id, text: spaceName(x.id) })));
    pick.value = project.space;
    pick.addEventListener("change", async () => {
      problem.textContent = "";
      pick.disabled = true;
      try { await act.t3Send(project.id, pick.value); project.space = pick.value; mine.drawn = null; }
      catch (error) { problem.textContent = explain(error); pick.value = project.space; }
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
    h("h3", { text: t(many() ? "placesHead" : "machines") }), many() && h("p", { class: "hint", text: t("placesHint", { name: spaceName("main") }) }), ...all,
    said.leftOut > 0 && h("p", { class: "hint", text: t("machinesLeftOut", { n: said.leftOut }) }), problem,
  ].filter(Boolean));
  if (had) (byId(had) || box.querySelector("select"))?.focus();
}
