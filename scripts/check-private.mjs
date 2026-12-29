// Looks for personal data and keys. Never prints what it found, only where.
//   node scripts/check-private.mjs             tracked files, the whole history and the tags
//   node scripts/check-private.mjs --staged    only what is about to be committed
//   --names <file>   also refuses the words in this file, one per line. Keep it outside the
//                    repository. `git config boardlings.names <file>` makes it the default.
import { spawnSync } from "node:child_process";
import { lstatSync, readFileSync, readlinkSync } from "node:fs";

// What git says, byte by byte: one latin1 character each, so nothing is lost before it is read.
const git = (...a) => {
  const r = spawnSync("git", a, { encoding: "latin1", maxBuffer: 1 << 29 });
  if (r.error || r.status !== 0) { console.error(`check-private: git ${a[0]} failed`); process.exit(2); }
  return r.stdout;
};
const utf8 = (raw) => Buffer.from(raw, "latin1").toString("utf8");
const args = process.argv.slice(2);
const staged = args.includes("--staged");
const at = args.indexOf("--names");
const configured = spawnSync("git", ["config", "--get", "boardlings.names"], { encoding: "utf8" }).stdout?.trim();
const namesFile = at >= 0 ? args[at + 1] : configured;
if (at >= 0 && !namesFile) { console.error("check-private: --names needs a file"); process.exit(2); }

const emailOk = /@(users\.noreply\.github\.com|noreply\.github\.com|(.+\.)?example(\.(com|org|net|test))?|(.+\.)?test)$|^(noreply@(anthropic|github)\.com|git@github\.com)$/i;
const placeholder = /^(you|user|username|name|runner|me)$/i;
const rules = [
  ["email", /[\w.+-]+@[\w-]+(?:\.[\w-]+)*\.[a-z]{2,}/gi, (m) => !emailOk.test(m[0])],
  ["machine path", /(?:\/Users|\/home|[A-Z]:\\+Users)[\\/]+([\w.-]+)/g, (m) => !placeholder.test(m[1])],
  ["key", /\b(?:gh[pousr]_\w{30,}|github_pat_\w{30,}|sk-[\w-]{24,}|(?:AKIA|ASIA)[A-Z0-9]{16}|xox[abprs]-[\w-]{10,}|AIza[\w-]{35}|ya29\.[\w-]{20,}|eyJ[\w-]{10,}\.eyJ[\w-]{10,}\.[\w-]{10,})/g],
  ["private key", /-----BEGIN [A-Z ]*PRIVATE KEY-----/g],
];
let names = 0;
if (namesFile) {
  let words;
  try { words = readFileSync(namesFile, "utf8").split(/\r?\n/).map((w) => w.trim()).filter((w) => w && !w.startsWith("#")); }
  catch { console.error("check-private: could not read the list of names"); process.exit(2); }
  names = words.length;
  if (names) rules.push(["name on the list", new RegExp(`(?<![\\p{L}\\p{N}])(?:${words.map((w) => w.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")).join("|")})(?![\\p{L}\\p{N}])`, "giu")]);
}

const found = new Set(), unread = new Set(), read = { files: 0, commits: 0, tags: 0 };
const check = (where, line) => {
  for (const [name, re, keep] of rules) for (const m of line.matchAll(re)) if (!keep || keep(m)) found.add(`${where}: ${name}`);
};
// Every way a line of bytes may read. Bytes come as latin1, one character each. UTF-16 is read from both
// positions, which covers both byte orders: a line cut from the middle of a file does not say where it began.
const texts = (raw) => {
  const bytes = Buffer.from(raw, "latin1");
  if (raw.includes("\0")) return [raw, bytes.toString("utf16le"), bytes.subarray(1).toString("utf16le")];
  const text = bytes.toString("utf8");
  return text.includes("\ufffd") ? [text, raw] : [text];
};
const checkRaw = (where, raw) => { for (const t of texts(raw)) check(where, t); };
// Reads a diff: added lines and file names. A line that starts with NUL names the commit.
const patch = (text, from) => {
  let commit = "", file = "", n = 0, body = false;
  for (const l of text.split("\n")) {
    if (l.startsWith("\0")) { commit = l.slice(1, 11); body = false; continue; }
    if (l.startsWith("diff --git ")) { body = false; checkRaw(`${from}${commit} file name`, l); continue; }
    if (!body && l.startsWith("+++ ")) { file = l.slice(4).replace(/^b\//, ""); continue; }
    const h = /^@@ -\S+ \+(\d+)/.exec(l);
    if (h) { n = +h[1]; body = true; continue; }
    if (body && l.startsWith("+")) checkRaw(`${from}${commit} ${file}:${n++}`, l.slice(1));
  }
};
const diff = ["-c", "core.quotePath=false"], plain = ["--no-color", "--no-ext-diff", "--no-textconv", "--text", "-U0"];

if (staged) {
  read.files = git("diff", "--cached", "--name-only", "-z").split("\0").filter(Boolean).length;
  patch(git(...diff, "diff", "--cached", ...plain), "staged");
} else {
  if (git("rev-parse", "--is-shallow-repository").trim() !== "false") { console.error("check-private: this clone does not have the whole history"); process.exit(2); }
  for (const f of utf8(git("ls-files", "-z")).split("\0").filter(Boolean)) {
    check(`${f} (file name)`, f);
    let bytes;
    try { bytes = lstatSync(f).isSymbolicLink() ? readlinkSync(f, "buffer") : readFileSync(f); } catch { unread.add(`${f}: could not be read`); continue; }
    read.files++;
    const wide = bytes[0] === 0xff && bytes[1] === 0xfe ? bytes : bytes[0] === 0xfe && bytes[1] === 0xff ? Buffer.from(bytes.subarray(0, bytes.length & ~1)).swap16() : null;
    if (wide) wide.toString("utf16le").split("\n").forEach((l, i) => check(`${f}:${i + 1}`, l));
    bytes.toString("latin1").split("\n").forEach((l, i) => checkRaw(`${f}:${i + 1}`, l));
  }
  // Messages and changes are read apart: a message can look like a change, and would hide what follows it.
  const all = new Set(git("rev-list", "--all", "HEAD").split("\n").filter(Boolean));
  for (const c of git("log", "--all", "HEAD", "--no-color", "--format=%x00%H%n%an <%ae>%n%cn <%ce>%n%B").split("\0").slice(1)) {
    const [id, ...lines] = c.split("\n");
    if (all.delete(id)) read.commits++;
    for (const l of lines) checkRaw(`commit ${id.slice(0, 10)} message or author`, l);
  }
  for (const id of all) unread.add(`commit ${id.slice(0, 10)}: could not be read`);
  patch(git(...diff, "log", "--all", "HEAD", "-m", "--root", ...plain, "-p", "--format=%x00%H"), "commit ");
  for (const l of git("for-each-ref", "--format=%(objecttype) %(objectname) %(refname)").split("\n").filter(Boolean)) {
    let [kind, id, ref] = l.split(" ");
    checkRaw(`${utf8(ref)} (name)`, ref);
    // A tag can point at another tag.
    while (kind === "tag") {
      const lines = git("cat-file", "tag", id).split("\n");
      read.tags++;
      for (const x of lines) checkRaw(`${utf8(ref)} tag message or author`, x);
      [id, kind] = [lines[0].replace("object ", ""), lines[1].replace("type ", "")];
    }
    if (kind !== "commit") unread.add(`${utf8(ref)}: points at a ${kind}, which this check does not read`);
  }
}
const count = (n, one) => `${n} ${one}${n === 1 ? "" : "s"}`;
console.log(`check-private: read ${count(read.files, staged ? "staged file" : "file")}${staged ? "" : `, ${count(read.commits, "commit")} and ${count(read.tags, "annotated tag")}`}`);
if (!names) console.warn("check-private: warning: there is no list of names, so names were NOT checked. See --names at the top of this script.");
for (const f of [...found, ...unread]) console.error(f);
if (found.size) console.error(`check-private: ${found.size} place(s) to fix. The values are not shown on purpose.`);
if (unread.size) console.error(`check-private: ${unread.size} place(s) could not be read, so this is not a pass.`);
if (found.size || unread.size) process.exit(found.size ? 1 : 2);
console.log("check-private: nothing found");
