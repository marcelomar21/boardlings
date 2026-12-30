// What the server writes by itself, in the language of the page. What a person or an agent wrote stays as it came: the server says
// which is which, and a text is never judged by its words.
import { t, example } from "./strings.js";

/** `claude-opus-5-6` is "Opus 5.6", `gpt-5.1-codex` is "GPT-5.1 Codex". A model that is not known stays as it came. */
export function modelName(id) {
  if (!id) return id;
  const word = (s) => s[0].toUpperCase() + s.slice(1), wide = id.endsWith("[1m]"), bare = wide ? id.slice(0, -4) : id;
  let m = /^claude-([a-z]+)-(\d{1,2})(?:-(\d{1,2}))?(?:-\d{8}|-latest)?$/.exec(bare), name = m && [m[1], m[2], m[3]];
  if (!name && (m = /^claude-(\d)(?:-(\d{1,2}))?-([a-z]+)(?:-\d{8}|-latest)?$/.exec(bare))) name = [m[3], m[1], m[2]];
  if (name) return `${word(name[0])} ${name[1]}${name[2] ? "." + name[2] : ""}${wide ? " (1M)" : ""}`;
  m = /^gpt-(\d+(?:\.\d+)?)((?:-[a-z]+)*)$/.exec(id);
  return m ? "GPT-" + m[1] + m[2].split("-").map((x) => x && " " + word(x)).join("") : id;
}
export function localAgent(agent) {
  const { id, kind, said } = agent;
  let step = agent.step;
  if (id.startsWith("demo-")) step = example(step);
  if (id.startsWith("t3-")) step = ""; // only repeats the state, which the page says by itself
  if (said) step = said.code === "finished" && said.door ? t("stepFinishedDoor", { name: said.door }) : said.code === "finished" ? t("stepFinished", { title: said.example ? example(said.title) : said.title }) : t("stepSilent");
  const nobody = id.startsWith("t3-") && /^(agent)?([^\p{L}\p{N}]|$)/iu.test(kind); // T3 Code did not say who it is, or only the nickname of the account
  return { ...agent, name: nobody ? t("agent") : agent.name, modelName: modelName(agent.model), step };
}
export function localCard(card) {
  const { untitled, example: ours = [] } = card, words = (field) => (ours.includes(field) ? example(card[field]) : card[field]);
  // On the page it has a place of its own, for `column` says "done" to whoever does not know `resting`.
  return { ...card, column: card.resting ? "resting" : card.column, title: untitled ? t("untitled") : words("title"), note: words("note") };
}
/** The notice that comes with the state of the T3 Code connection. */
export const t3Notice = (t3) => (t3.code ? t("t3_" + t3.code) : t3.message);

// Refusals with a sentence of their own, by status and code. For the others the status is enough.
const REFUSALS = {
  "404 no_door": "doorGone", "404 no_space": "spaceGone", "409 archived": "awayElsewhere", "409 connected": "errT3Connected", "409 example_only": "t3Example", "409 last_owner": "lastOwner", "409 name_taken": "doorTaken", "409 only_you": "errOnlyYou", "422 archive_full": "errArchiveFull", "422 bad_email": "badEmail", "422 bad_hidden": "errHidden", "422 bad_limit": "doorLimitRule", "422 bad_link": "badLink", "422 bad_name": "doorNameRule",
  "422 bad_origin": "t3AddressBad", "422 bad_title": "errLeaveTitles", "422 board_full": "errFull", "422 needs_proof": "needProof", "422 no_spaces": "needSpace", "422 no_text": "needComment", "422 no_title": "needTitle", "422 plain_http": "t3AddressPlain", "422 same_ask": "errSameAsk", "422 too_long": "errTooLong", "422 too_many_comments": "errComments", "422 too_many_doors": "doorsFull",
  "422 too_many_people": "peopleFull", "422 too_many_tags": "errTags", "422 too_many_titles": "errLeaveTitles", "422 unknown_ask": "errRefused", "429 too_many": "errT3Many", "503 no_answer": "t3NoAnswer", "503 not_found": "errT3Missing", "503 t3_refused": "errT3Refused", "503 untrusted": "t3_untrusted",
};
const STATUS = [0, 401, 403, 404, 409, 413, 429, 503];
/** What to say when the server refuses. Its own sentence is in English and is for whoever uses the API. */
export const refusal = ({ status, code }) => t(REFUSALS[status + " " + code] || (STATUS.includes(status) ? "err" + status : "errOther"));
