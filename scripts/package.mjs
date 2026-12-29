// Packs one build the way the installers expect it.
//   node scripts/package.mjs <program> <build> <output>     build: macos-arm64, linux-x64, windows-x64…
import { spawnSync } from "node:child_process";
import { chmodSync, copyFileSync, existsSync, mkdirSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const [program, build, out] = process.argv.slice(2);
if (!program || !/^(macos|linux|windows)-(arm64|x64)$/.test(build ?? "") || !out) { console.error("usage: package.mjs <program> <build> <output>"); process.exit(1); }
const windows = build.startsWith("windows");
const dir = mkdtempSync(join(tmpdir(), "boardlings-pack-"));
const name = windows ? "boardlings.exe" : "boardlings";
copyFileSync(program, join(dir, name));
chmodSync(join(dir, name), 0o755);
const files = [name];
for (const f of ["LICENSE", "THIRD_PARTY_NOTICES"]) if (existsSync(f)) { copyFileSync(f, join(dir, f)); files.push(f); }
mkdirSync(out, { recursive: true });
const target = resolve(out, `boardlings-${build}.${windows ? "zip" : "tar.gz"}`);
const tar = process.platform === "win32" ? join(process.env.SystemRoot, "System32", "tar.exe") : "tar";
// Owner and group would carry the name of whoever built it.
const owner = process.platform === "linux" ? ["--owner=0", "--group=0", "--numeric-owner"] : ["--uid", "0", "--gid", "0", "--uname", "", "--gname", ""];
const r = spawnSync(tar, windows ? ["-a", "-cf", target, ...files] : ["-czf", target, ...owner, ...files], { cwd: dir, stdio: "inherit", env: { ...process.env, COPYFILE_DISABLE: "1" } });
rmSync(dir, { recursive: true, force: true });
if (r.status !== 0) process.exit(1);
console.log(target);
