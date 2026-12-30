// Agents with a name: the panel where the person says who is who. On the board they are drawn with the others, in board.js.
import { h } from "/util.js";
import { t } from "/strings.js";
import { S } from "/board.js";
import { KINDS, create, kindFor } from "/characters.js";
import { roster, control, button } from "/roster.js";

const FIGURES = { peg: "figurePeg", pawn: "figurePawn", spool: "figureSpool", bell: "figureBell", skittle: "figureSkittle", stack: "figureStack", bead: "figureBead", cone: "figureCone", barrel: "figureBarrel", goblet: "figureGoblet", finial: "figureFinial" };
const mute = (piece) => { piece.removeAttribute("role"); piece.removeAttribute("aria-label"); piece.setAttribute("aria-hidden", "true"); return piece; };
const words = (value) => value.replace(/\s+/g, " ").trim();
let turn = 0;

export function crewPanel(first, act, { explain, shut }) {
  let keys = [];
  const load = async (space) => { const found = await act.crew(space); keys = found.keys; return found.agents; };
  const linked = (agent) => (agent.key ? t("linkedKey", { name: agent.key }) : agent.conversation ? t("linkedTalk", { name: agent.conversation }) : t("linkedNone"));
  const head = (agent) => [h("span", { class: "crew-head" }, mute(create(agent.figure || kindFor("crew-" + agent.id), { size: 28 })), h("span", {}, h("span", { class: "stored-title", text: agent.name }), h("span", { class: "hint", text: [agent.role, linked(agent)].filter(Boolean).join(" · ") })))];
  const fields = (agent, space) => {
    const name = h("input", { type: "text", maxlength: 40, autocomplete: "off" }), role = h("input", { type: "text", maxlength: 60, autocomplete: "off" });
    name.value = agent?.name || ""; role.value = agent?.role || "";
    const group = "figure-" + ++turn, chosen = agent?.figure || "";
    const figures = h("fieldset", { class: "figures" }, h("legend", { text: t("fieldFigure") }), ...KINDS.map((kind) => {
      const pick = h("input", { type: "radio", name: group, value: kind, "aria-label": t(FIGURES[kind]) });
      pick.checked = kind === chosen;
      return h("label", { class: "figure", title: t(FIGURES[kind]) }, pick, mute(create(kind, { size: 48 })));
    }));
    const link = h("select", {}, h("option", { value: "none", text: t("linkNone") }), h("option", { value: "key", text: t("linkKey") }), h("option", { value: "talk", text: t("linkTalk") }));
    link.value = agent?.key ? "key" : agent?.conversation ? "talk" : "none";
    const known = [...new Set([...keys, agent?.key].filter(Boolean))], key = h("select", {}, ...known.map((x) => h("option", { value: x, text: x })));
    if (agent?.key) key.value = agent.key;
    const titles = h("datalist", { id: "talks-" + turn }, ...[...new Set([...S.cards.values()].filter((x) => x.source === "t3" && x.space === space).map((x) => x.title))].slice(0, 50).map((value) => h("option", { value })));
    const talk = h("input", { type: "text", maxlength: 200, autocomplete: "off", list: titles.id });
    talk.value = agent?.conversation || "";
    const own = h("input", { type: "checkbox" });
    own.checked = !!agent?.ownName;
    const keyBox = control(t("fieldKey"), key), talkBox = control(t("fieldTalk"), talk, { hint: t("fieldTalkHint") }), noKeys = h("p", { class: "hint", text: t("noKeys") });
    const ownBox = h("label", { class: "check" }, own, h("span", {}, h("strong", { text: t("ownName") }), h("span", { class: "hint", text: t("ownNameHint") })));
    const follow = () => { keyBox.hidden = link.value !== "key" || !known.length; noKeys.hidden = link.value !== "key" || !!known.length; talkBox.hidden = link.value !== "talk"; ownBox.hidden = link.value !== "key"; };
    link.addEventListener("change", follow);
    follow();
    return { name, nodes: [control(t("fieldName"), name), control(t("fieldRole"), role, { hint: t("fieldRoleHint"), optional: true }), figures, control(t("fieldLinked"), link), keyBox, noKeys, talkBox, titles, ownBox],
      read: () => ({ name: words(name.value), role: words(role.value), figure: figures.querySelector("input:checked")?.value || "", key: (link.value === "key" && key.value) || null, conversation: (link.value === "talk" && words(talk.value)) || null, ownName: link.value === "key" && own.checked }) };
  };
  const extra = (agent, { work, draw, space }) => {
    const bin = button("crewRemove", () => {
      const no = button("keep", () => { asked.replaceWith(bin); bin.focus(); });
      const asked = h("div", { class: "actions" }, h("p", { class: "question", role: "alert", text: t("crewRemoveAsk") }), button("crewRemove", () => work(async () => { await act.dropAgent(space, agent.id); await draw(); }), "danger"), no);
      bin.replaceWith(asked);
      no.focus();
    }, "danger push");
    return [bin];
  };
  const list = roster(first, { load, head, fields, extra, explain, shut, fresh: "crewNew", none: "crewNone", create: act.newAgent, change: act.changeAgent });
  list.el.prepend(h("p", { class: "hint", text: t("crewHint") }));
  return list;
}
