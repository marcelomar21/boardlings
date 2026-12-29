// Makes a copy of a release that installs from another origin.
//   node scripts/bake-origin.mjs <artifacts> <origin> <output>
// The output has the same paths as the public one: <output>/latest/download/<file>.
import { createHash } from "node:crypto";
import { cpSync, existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";

const fail = (m) => { console.error(`bake-origin: ${m}`); process.exit(1); };
const [from, given, out] = process.argv.slice(2);
if (!from || !given || !out) fail("usage: bake-origin.mjs <artifacts> <origin> <output>");

let url;
try { url = new URL(given); } catch { fail("the origin is not a valid address"); }
const local = ["127.0.0.1", "localhost"].includes(url.hostname);
if (url.protocol !== "https:" && !(local && url.protocol === "http:")) fail("the origin must use https");
if (url.search || url.hash || url.username || url.password) fail("the origin must be a plain address");
const origin = given.replace(/\/+$/, "");
if (!/^[A-Za-z0-9:/._~%-]+$/.test(origin)) fail("the origin has characters that are not allowed");

const target = resolve(out);
for (let d = target; ; d = dirname(d)) {
  if (existsSync(join(d, ".git"))) fail("the output is inside a git repository; pick another folder");
  if (d === dirname(d)) break;
}
if (existsSync(target) && readdirSync(target).length) fail("the output folder is not empty");

const files = join(target, "latest", "download");
mkdirSync(files, { recursive: true });
for (const f of readdirSync(from)) cpSync(join(from, f), join(files, f));

const sums = new Map();
for (const name of ["install.sh", "install.ps1"]) {
  const path = join(files, name);
  if (!existsSync(path)) fail(`${name} is missing from the artifacts`);
  const text = readFileSync(path, "utf8");
  const line = /^(\s*\$?\w+ ?= ?)'[^']*'( # boardlings:origin)$/gm;
  if ((text.match(line) ?? []).length !== 1) fail(`${name} should have one origin line`);
  const baked = text.replace(line, (_, a, b) => `${a}'${origin}'${b}`);
  writeFileSync(path, baked);
  sums.set(name, createHash("sha256").update(baked).digest("hex"));
}
const list = join(files, "SHA256SUMS");
if (!existsSync(list)) fail("SHA256SUMS is missing from the artifacts");
writeFileSync(list, readFileSync(list, "utf8").replace(/^[0-9a-f]{64}( [ *])(\S+)$/gm, (l, gap, n) => (sums.has(n) ? sums.get(n) + gap + n : l)));
console.log(`Ready in ${files}`);
