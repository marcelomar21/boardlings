// What can be checked by reading the files: both languages are complete, and nothing opens a hole in the policy.
import assert from "node:assert/strict";
import { test } from "node:test";
import { readdirSync, readFileSync } from "node:fs";
import { languages } from "../web/strings.js";

const web = new URL("../web/", import.meta.url), files = Object.fromEntries(readdirSync(web).map((f) => [f, readFileSync(new URL(f, web), "utf8")]));
const pages = Object.entries(files).filter(([f]) => /\.(js|html)$/.test(f) && f !== "strings.js");

test("English and Portuguese have the same sentences, with the same blanks", () => {
  const { en, pt } = languages, blanks = (x) => JSON.stringify(x).match(/\{\w+\}/g)?.sort().join() ?? "";
  assert.deepEqual(Object.keys(pt).sort(), Object.keys(en).sort());
  for (const key in en) { assert.equal(typeof pt[key], typeof en[key], key); assert.equal(blanks(pt[key]), blanks(en[key]), key); if (Array.isArray(en[key])) assert.equal(pt[key].length, en[key].length, key); }
});
test("every sentence asked for exists, and none is left over", () => {
  const all = pages.map(([, text]) => text).join("\n"), known = new Set(Object.keys(languages.en));
  for (const [, key] of all.matchAll(/(?:\bt\(|data-t(?:-label|-hint)?=)"(\w+)"/g)) assert.ok(known.has(key) || key === "err", key);
  const left = [...known].filter((key) => !new RegExp(`["']${key}["']`).test(all) && !/^err\d+$/.test(key) && !/^t3\w+(Head|Text)$/.test(key));
  assert.deepEqual(left, []);
});
test("no inline script or style, no markup made from text, nothing from other sites", () => {
  for (const [name, text] of Object.entries(files)) {
    if (/\.html$/.test(name)) { assert.doesNotMatch(text, /<style|\sstyle=|\son\w+=|<script(?![^>]*\ssrc=)/i, name); assert.match(text, /default-src 'none'; script-src 'self'; style-src 'self'/, name); }
    if (/\.js$/.test(name)) assert.doesNotMatch(text, /innerHTML|outerHTML|insertAdjacentHTML|document\.write|\beval\(|new Function|setAttribute\("style"/, name);
    const outside = (text.match(/https?:\/\/[^\s"'`)]+/g) || []).filter((u) => !u.startsWith("http://www.w3.org/") && u !== "https://." && u !== "http://localhost:3773" && u !== "http://localhost:3773.");
    assert.deepEqual(outside, [], name);
  }
});
