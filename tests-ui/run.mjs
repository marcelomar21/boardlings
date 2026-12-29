// All page tests: node tests-ui/run.mjs [name]. Build the program first (cargo build).
import { run } from "node:test";
import { spec } from "node:test/reporters";
import { readdirSync } from "node:fs";
import { fileURLToPath } from "node:url";
const here = fileURLToPath(new URL(".", import.meta.url));
const files = readdirSync(here).filter((f) => f.endsWith(".test.mjs") && f.includes(process.argv[2] || "")).map((f) => here + f);
run({ files, concurrency: 3 }).on("test:fail", () => { process.exitCode = 1; }).compose(spec).pipe(process.stdout);
