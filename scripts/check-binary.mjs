// Fails if a program carries a path of the machine that built it.  node scripts/check-binary.mjs <program>…
import { readFileSync } from "node:fs";

const files = process.argv.slice(2);
if (!files.length) { console.error("usage: check-binary.mjs <program>…"); process.exit(1); }
const paths = [/\/Users\/[\w.-]+/g, /\/home\/[\w.-]+/g, /[A-Z]:\\+Users\\+[\w.-]+/g, /[A-Z]:\\+a\\+\w+/g];
let bad = 0;
for (const f of files) {
  const bytes = readFileSync(f);
  for (const [kind, text] of [["text", bytes.toString("latin1")], ["wide text", bytes.toString("utf16le")], ["wide text, odd", bytes.subarray(1).toString("utf16le")]])
    for (const re of paths) { const n = text.match(re)?.length; if (n) { console.error(`${f}: ${n} machine path(s), ${kind}`); bad++; } }
}
if (bad) process.exit(1);
console.log(`check-binary: ${files.length} program(s), no machine paths`);
