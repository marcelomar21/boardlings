// What the server writes by itself, in the language of the page. What a person or an agent wrote stays as it came.
import { t, example } from "/strings.js";

/** An agent, or whoever is on a card. */
export function localAgent(agent) {
  if (!agent) return agent;
  const { id, kind, said } = agent;
  let step = agent.step;
  if (id.startsWith("demo-")) step = example(step);
  if (id.startsWith("t3-")) step = ""; // only repeats the state, which the page says by itself
  if (said) step = said.code === "finished" ? t("stepFinished", { title: example(said.title) }) : t("stepSilent");
  return { ...agent, name: kind === "" ? t("agent") : agent.name, step }; // T3 Code did not say who it is
}
export function localCard(card) {
  let { title, note } = card;
  if (card.source === "demo") [title, note] = [example(title), example(note)];
  if (card.source === "t3" && title === "Untitled") title = t("untitled"); // T3 Code gave it no title
  return { ...card, title, note, agent: localAgent(card.agent) };
}
/** The notice that comes with the state of the T3 Code connection. */
export const t3Notice = (t3) => (t3.code ? t("t3_" + t3.code) : t3.message);

// Refusals with a sentence of their own, by status and code. For the others the status is enough.
const REFUSALS = {
  "409 connected": "errT3Connected", "409 example_only": "t3Example", "422 bad_link": "badLink", "422 bad_origin": "t3AddressBad", "422 board_full": "errFull",
  "422 no_title": "needTitle", "422 too_long": "errTooLong", "429 too_many": "errT3Many", "503 not_found": "errT3Missing", "503 t3_refused": "errT3Refused",
};
const STATUS = [0, 401, 403, 404, 409, 413, 429, 503];
/** What to say when the server refuses. Its own sentence is in English and is for whoever uses the API. */
export const refusal = ({ status, code }) => t(REFUSALS[status + " " + code] || (STATUS.includes(status) ? "err" + status : "errOther"));
