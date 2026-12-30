// What can be checked by reading the files: both languages are complete, no text hides outside web/strings.js, and nothing opens a hole in the policy.
import assert from "node:assert/strict";
import { test } from "node:test";
import { readdirSync, readFileSync } from "node:fs";
import { languages } from "../web/strings.js";
import { KINDS } from "../web/characters.js";
import { markup, strings } from "./words.mjs";

const web = new URL("../web/", import.meta.url), files = Object.fromEntries(readdirSync(web).map((f) => [f, readFileSync(new URL(f, web), "utf8")]));
const pages = Object.entries(files).filter(([f]) => /\.(js|html)$/.test(f) && f !== "strings.js");
const rust = (name) => readFileSync(new URL("../src/" + name, import.meta.url), "utf8");
const { en, pt } = languages, literals = pages.filter(([f]) => f.endsWith(".js")).flatMap(([file, text]) => strings(text).map((x) => ({ file, ...x })));
const heads = ["t3NotFound", "t3Found", "t3Connecting", "t3Connected", "t3Lost", "t3Expired"]; // the start of two keys each

// ---- What is allowed. Something stopped here by mistake goes in the narrowest of these. ----
const FREE = new Set(["Boardlings", " · Boardlings", "http://localhost:3773", "t3 auth pairing create --scope orchestration:read"]); // a name, an address and a command: a person reads them, the same in every language
const INSIDE = new Set(["Request failed", "Content-Type", "Head", "Text", "danger push"]); // nobody reads them: a word for the console, a header, the ends of keys and a class
const NAMES = new Set(["boxSizing", "clipPath", "linearGradient", "userSpaceOnUse", "viewBox", "preserveAspectRatio", "gradientUnits", "gradientTransform", "textLength", "nextStep", "personTag"]); // they look like keys, but belong to the browser or are fields of the API
const CODE = /\b(class|rel|"aria-describedby"): ([^,]*[?:] )?$|\b(className|cssText|transform|style\.\w+) = ([^,;(]|\([^()]*\)|\((?![^()]*\)))*$|(matchMedia|querySelector|querySelectorAll|closest|matches|startsWith|Error|super|console\.\w+)\([^()]*$|\.(key|code) [!=]== $|headers: [^}]*$/; // the code before it says that it is not for the screen
const COMPARED = /^(, "[^"]*")*\]\.includes\(/; // the code after it: a list to compare with

/** A key by its looks, wherever it is, that has no sentence. */
const lostKey = ({ text }) => /^[a-z]+\d*[A-Z]\w*$/.test(text) && !(text in en) && !NAMES.has(text) && !heads.includes(text);
const words = /\p{L}{2,}[,.:!?…]*\s+\p{L}{2,}|^\p{Lu}\p{Ll}+/u, part = /(^|\s)\p{L}{3,}(\s|$)/u; // two words, or one with a capital; in a template, a loose word
const shown = /(\b(text|title|placeholder|alt):|"aria-label":|setAttribute\("(aria-label|title|placeholder)",) ([^,;{}]*[?:|] )?$|\.(textContent|title|placeholder|ariaLabel) = ([^;]*[?:|] )?$|\b(say|toast)\($|\bh\("\w+", \{[^{}]*\}, $/;
const svg = /^[MmLlHhVvCcSsQqTtAaZz](?=.*\d)[MmLlHhVvCcSsQqTtAaZz\d\s.,-]+$/, asking = /\bt\(([^()]|\([^()]*\))*$/;
/** A text for the person, written where only code should be. */
const fixedText = ({ text, before, after, template }) => {
  if ((text in en && (asking.test(before) || !shown.test(before))) || FREE.has(text) || INSIDE.has(text) || svg.test(text)) return false;
  return shown.test(before) ? /\p{L}/u.test(text) : !CODE.test(before) && !COMPARED.test(after) && (words.test(text) || (template && part.test(text)));
};

test("English and Portuguese have the same sentences, with the same blanks and the same plurals", () => {
  assert.deepEqual(Object.keys(pt).filter((key) => !(key in en)), [], "only in Portuguese");
  assert.deepEqual(Object.keys(en).filter((key) => !(key in pt)), [], "only in English");
  const blanks = (text) => [...new Set(text.match(/\{\w+\}/g))].sort().join();
  const same = (a, b, key) => {
    assert.equal(typeof b, typeof a, key);
    if (typeof a === "string") { assert.ok(a.trim() && b.trim(), key + " is empty"); assert.equal(blanks(b), blanks(a), key); return; }
    assert.deepEqual(Object.keys(b), Object.keys(a), key + " has other forms");
    for (const form in a) same(a[form], b[form], key + "." + form);
  };
  for (const key in en) same(en[key], pt[key], key);
  for (const [locale, table] of [["en", en], ["pt-BR", pt]]) for (const [key, value] of Object.entries(table)) {
    if (typeof value !== "object" || Array.isArray(value)) continue;
    const forms = new Intl.PluralRules(locale);
    for (const n of [0, 1, 2, 5, 21, 100]) assert.ok(value[forms.select(n)], `${key} has no form for ${n} in ${locale}`);
  }
});
test("a sentence is the same in both languages only when it is on this list", () => {
  const alike = ["changeTo", "demo", "figureCone", "link", "fieldLink", "pull", "t3Title"];
  assert.deepEqual(Object.keys(en).filter((key) => JSON.stringify(en[key]) === JSON.stringify(pt[key])).sort(), alike.sort());
});
test("every sentence asked for exists, and none is left over", () => {
  const all = pages.map(([, text]) => text).join("\n") + rust("http.rs"), known = new Set(Object.keys(en));
  // Where a key goes: t(), what builds buttons, fields, facts and questions from one, and the attributes of the pages.
  const asked = /(?:\bt\(|\bbutton\(|(?<!\.)\badd\(|(?<!\.)\bask\(|\bfield\("\w+", |\bbad\("[^"]+", .*\? |\b(?:hint|empty): |data-t(?:-label|-hint)?=)"(\w+)"/g;
  for (const [, key] of all.matchAll(asked)) assert.ok(known.has(key) || ["err", "t3_"].includes(key), key + " does not exist");
  const lost = literals.filter(lostKey).map((x) => `${x.file}: "${x.text}"`);
  assert.ok(!lost.length, `${lost.join("\n")}\nNot in web/strings.js. If it is not the key of a sentence, allow it in NAMES, in tests-ui/files.test.mjs.`);
  for (const head of heads) for (const part of ["Head", "Text"]) assert.ok(known.has(head + part), head + part);
  for (const n of /STATUS = \[(.+)\]/.exec(files["said.js"])[1].split(", ")) assert.ok(known.has("err" + n), "err" + n);
  const left = [...known].filter((key) => !new RegExp(`["']${key}["']`).test(all) && !/^(err\d+|t3_\w+|example)$/.test(key) && !heads.some((head) => [head + "Head", head + "Text"].includes(key)));
  assert.deepEqual(left, []);
});
test("no text for the person outside web/strings.js", () => {
  for (const [name, text] of pages) if (name.endsWith(".html")) for (const x of markup(text)) assert.ok(x.key ? en[x.key] === x.text : FREE.has(x.text), `${name}: <${x.tag}> "${x.text}"`);
  // The page T3 Code comes back to is written by the server.
  const back = markup(/let page = format!\("(.+)"\);/.exec(rust("http.rs"))[1].replaceAll('\\"', '"')).filter((x) => x.tag !== "title");
  assert.ok(back.length === 2 && back.every((x) => x.key), "src/http.rs");
  for (const [name, text] of Object.entries(files)) if (name.endsWith(".css")) assert.doesNotMatch(text, /content:\s*["'][^"']*\p{L}/u, name);

  const found = literals.filter(fixedText).map((x) => `${x.file}: "${x.text}", after ${x.before.slice(-50)}`);
  assert.ok(!found.length, `${found.join("\n")}\nPut it in web/strings.js. If nobody reads it, allow it in INSIDE, CODE or COMPARED, in tests-ui/files.test.mjs; if it is the same in every language, in FREE.`);
});
test("code that only looks like a text is let through, and a text is not", () => {
  const stopped = (source) => strings(source).filter((x) => fixedText(x) || lostKey(x)).map((x) => x.text);
  for (const source of [
    'console.warn("The line dropped");', 'console.error("Could not read", error);', 'grid.style.gridTemplateColumns = "auto auto";', 'if (event.code === "KeyN") openNew();',
    'if (["Home", "End"].includes(event.key)) return;', 'svg.setAttribute("preserveAspectRatio", "none");', 'el.style.font = pick(1, 2) ? "bold small" : "auto auto";',
  ]) assert.deepEqual(stopped(source), [], source);
  for (const [source, text] of [
    ['toast("Added.");', "Added."], ['el.textContent = "auto auto";', "auto auto"], ['add(["Home", "End"]);', "Home"], ['toast(["Home", "End"].join());', "Home"], ['show("The line dropped");', "The line dropped"], ['t("showEverything");', "showEverything"],
    ['el.style.color = "red", el.append("Card saved");', "Card saved"], ['el.className = "row", el.append("Card saved");', "Card saved"],
  ]) assert.ok(stopped(source).includes(text), source);
  for (const source of ['el.className = "a" + (on ? "wide open" : "");', 'el.style.margin = String(2 * (1 - e)) + " auto auto";']) assert.deepEqual(stopped(source), [], source);
  const start = performance.now(); // a long line takes no longer than a short one
  assert.deepEqual(stopped(`el.style.width = ${"f(1)".repeat(37)}, el.append("Card saved");`), ["Card saved"]);
  assert.ok(performance.now() - start < 500, "slow");
});
test("whatever the server says by itself has a sentence on the page", () => {
  const codes = [...rust("said.rs").matchAll(/\("(\w+)", "[^"]+"\)/g)].map((m) => "t3_" + m[1]);
  assert.ok(codes.length > 10);
  assert.deepEqual(Object.keys(en).filter((key) => key.startsWith("t3_")).sort(), codes.sort());
  // The example, word for word.
  const demo = rust("demo.rs"), told = ["const CARDS", "const STORY"].flatMap((start) => [...demo.slice(demo.indexOf(start), demo.indexOf("\n];", demo.indexOf(start))).matchAll(/"((?:[^"\\]|\\.)*)"/g)]).map((m) => m[1].replace(/\\(.)/g, "$1")).filter((text) => text.includes(" "));
  assert.deepEqual([...new Set(told)].sort(), [...en.example].sort());
  assert.equal(new Set(en.example).size, en.example.length);
  // The steps of an agent that left its card.
  const said = /pub enum Said \{\n(.+?)\n\}/s.exec(rust("store.rs"))[1];
  assert.deepEqual([...said.matchAll(/^ {4}([A-Z]\w+)/gm)].map((m) => m[1]), ["Finished", "Silent"], "say it in web/said.js");
  // Refusals: a sentence of its own, or one of these, where the status says enough or the page never causes it.
  const own = [...files["said.js"].matchAll(/"(\d{3} \w+)": "/g)].map((m) => m[1]);
  const status = ["400 bad_json", "400 not_json", "422 bad_field", "422 bad_column", "422 unknown_field", "422 no_step", "422 bad_name", "422 bad_arguments", "422 bad_for", "422 bad_due", "422 bad_tag", "422 bad_wait", "422 too_many_asks", "422 no_ask_name", "404 not_found", "409 name_taken", "409 main_space", "409 read_only", "409 stale", "409 done", "409 taken", "409 on_a_card", "409 not_ready", "409 only_you", "409 draft", "409 for_stays", "409 for_person", "409 not_done", "409 example_card", "422 bad_proof", "422 bad_color", "422 bad_figure", "422 one_link", "422 nothing", "413 too_large", "429 too_many_tabs", "429 too_many_tries", "503 busy", "503 storage"];
  const sent = new Set(readdirSync(new URL("../src/", import.meta.url)).flatMap((f) => [...rust(f).matchAll(/\b(?:Fail|fail)\((\d{3}), "(\w+)"/g)].map((m) => m[1] + " " + m[2])).filter((x) => !/^40[13] /.test(x)));
  assert.deepEqual([...sent].filter((x) => !own.includes(x) && !status.includes(x)), [], "say it in web/said.js");
  assert.deepEqual([...own, ...status].filter((x) => !sent.has(x)), [], "the server does not send it any more");
});
test("no inline script or style, no markup made from text, nothing from other sites", () => {
  for (const [name, text] of Object.entries(files)) {
    if (/\.html$/.test(name)) { assert.doesNotMatch(text, /<style|\sstyle=|\son\w+=|<script(?![^>]*\ssrc=)/i, name); assert.match(text, /default-src 'none'; script-src 'self'; style-src 'self'/, name); }
    if (/\.js$/.test(name)) assert.doesNotMatch(text, /innerHTML|outerHTML|insertAdjacentHTML|document\.write|\beval\(|new Function|setAttribute\("style"/, name);
    const outside = (text.match(/https?:\/\/[^\s"'`)]+/g) || []).filter((u) => !u.startsWith("http://www.w3.org/") && u !== "https://." && !["https://,", "http://localhost", "http://localhost:3773"].includes(u));
    assert.deepEqual(outside, [], name);
  }
});
test("the colors of the areas and the pieces of the agents are the same in the server and on the page", () => {
  const list = (file, name) => [...new RegExp(`const ${name}: \\[&str; \\d+\\] = \\[([^\\]]*)\\]`).exec(rust(file))[1].matchAll(/"(\w+)"/g)].map((x) => x[1]);
  const keys = (file, name) => [...new RegExp(`const ${name} = \\{([^}]*)\\}`).exec(files[file])[1].matchAll(/(\w+):/g)].map((x) => x[1]);
  const colors = list("areas.rs", "COLORS"), pieces = list("crew.rs", "FIGURES");
  assert.deepEqual(keys("areas.js", "COLORS"), colors);
  assert.deepEqual([...files["style.css"].matchAll(/^\[data-color="(\w+)"\] \{ --area:/gm)].map((x) => x[1]), colors);
  assert.deepEqual(keys("crew.js", "FIGURES"), pieces);
  assert.deepEqual([...KINDS], pieces);
});
