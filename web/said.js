// What the server writes by itself, in the language of the page. What a person or an agent wrote stays as it came: the server says
// which is which, and a text is never judged by its words.
import { t, example } from "./strings.js";

export function localAgent(agent) {
  const { id, kind, said } = agent;
  let step = agent.step;
  if (id.startsWith("demo-")) step = example(step);
  if (id.startsWith("t3-")) step = ""; // only repeats the state, which the page says by itself
  if (said) step = said.code === "finished" ? t("stepFinished", { title: said.example ? example(said.title) : said.title }) : t("stepSilent");
  return { ...agent, name: kind === "" ? t("agent") : agent.name, step }; // T3 Code did not say who it is
}
export function localCard(card) {
  const { untitled, example: ours = [] } = card, words = (field) => (ours.includes(field) ? example(card[field]) : card[field]);
  return { ...card, title: untitled ? t("untitled") : words("title"), note: words("note") };
}
/** The notice that comes with the state of the T3 Code connection. */
export const t3Notice = (t3) => (t3.code ? t("t3_" + t3.code) : t3.message);

// Refusals with a sentence of their own, by status and code. For the others the status is enough.
const REFUSALS = {
  "404 no_space": "spaceGone", "409 archived": "awayElsewhere", "409 agent_name_taken": "errAgentName", "409 area_archived": "errAreaAway", "409 area_name_taken": "errAreaName", "409 link_taken": "errLinkTaken", "409 connected": "errT3Connected", "409 example_only": "t3Example", "422 archive_full": "errArchiveFull", "422 no_agent_name": "needName", "422 no_area_name": "needName", "404 no_agent": "errGone", "404 no_area": "errGone", "422 bad_link": "badLink", "422 bad_origin": "t3AddressBad", "422 board_full": "errFull",
  "422 needs_proof": "needProof", "422 no_text": "needComment", "422 no_title": "needTitle", "422 same_ask": "errSameAsk", "422 too_long": "errTooLong", "422 too_many_comments": "errComments", "422 too_many_tags": "errTags", "422 too_many_agents": "errMost", "422 too_many_areas": "errMost", "422 unknown_area": "errAreaAway", "422 unknown_ask": "errRefused", "422 unknown_key": "errKeyGone", "429 too_many": "errT3Many", "503 not_found": "errT3Missing", "503 t3_refused": "errT3Refused",
};
const STATUS = [0, 401, 403, 404, 409, 413, 429, 503];
/** What to say when the server refuses. Its own sentence is in English and is for whoever uses the API. */
export const refusal = ({ status, code }) => t(REFUSALS[status + " " + code] || (STATUS.includes(status) ? "err" + status : "errOther"));
