#!/bin/sh
# Tests install.sh with a fake program, a local server and a temporary home. Touches nothing else.
#   sh scripts/test-install.sh [shell]     the shell that runs install.sh, for example dash
set -eu
cd "$(dirname "$0")/.."
root=$PWD
runner=${1:-sh}
work=$(mktemp -d)
server=''
trap 'if [ -n "$server" ]; then kill "$server"; wait "$server" 2>/dev/null || :; fi; rm -rf "$work"' EXIT
fails=0
ok() { printf 'ok    %s\n' "$1"; }
bad() { printf 'FAIL  %s\n' "$1"; fails=$((fails + 1)); }
expect() { name=$1; shift; if "$@"; then ok "$name"; else bad "$name"; fi; }
quiet() { "$@" >/dev/null 2>&1; }
refute() { name=$1; shift; if "$@"; then bad "$name"; else ok "$name"; fi; }

sum() { if command -v sha256sum >/dev/null 2>&1; then sha256sum "$@"; else shasum -a 256 "$@"; fi; }
pack() { # version, folder
  mkdir -p "$work/build" "$2"
  cat >"$work/build/boardlings" <<PROGRAM
#!/bin/sh
case "\${1:-}" in
  --version) echo "boardlings $1" ;;
  disconnect) echo called >>"\$HOME/disconnected" ;;
  '') echo started >"\$HOME/started" ;;
esac
PROGRAM
  chmod +x "$work/build/boardlings"
  echo license >"$work/build/LICENSE"
  for t in macos-arm64 macos-x64 linux-x64 linux-arm64; do
    tar -czf "$2/boardlings-$t.tar.gz" -C "$work/build" boardlings LICENSE
  done
  (cd "$2" && sum boardlings-*.tar.gz >SHA256SUMS)
}
site="$work/site"
latest="$site/latest/download"
pack 0.1.0 "$latest"
pack 0.0.9 "$site/download/v0.0.9"
pack 0.1.0 "$work/good"

cat >"$work/server.mjs" <<'SERVER'
import { createServer } from "node:http";
import { readFileSync, writeFileSync } from "node:fs";
const [root, portFile] = process.argv.slice(2);
const s = createServer((q, r) => {
  if (q.url.startsWith("/away/")) return r.writeHead(302, { location: "http://example.test/x" }).end();
  try { r.end(readFileSync(root + q.url)); } catch { r.writeHead(404).end(); }
});
s.listen(0, "127.0.0.1", () => writeFileSync(portFile, String(s.address().port)));
SERVER
node "$work/server.mjs" "$site" "$work/port" &
server=$!
n=0
while [ ! -s "$work/port" ]; do n=$((n + 1)); [ "$n" -lt 100 ] || { echo 'the test server did not start'; exit 1; }; sleep 0.1; done
url="http://127.0.0.1:$(cat "$work/port")"

new_home() { home="$work/home$1"; mkdir -p "$home"; }
run() { # origin, version, shell, arguments
  o=$1 v=$2 s=$3; shift 3
  env -i HOME="$home" PATH=/usr/bin:/bin:/usr/sbin:/sbin SHELL="$s" BOARDLINGS_BASE_URL="$o" BOARDLINGS_VERSION="$v" \
    "$runner" -s -- "$@" <"$root/install.sh" >"$work/log" 2>&1
}
command -v "$runner" >/dev/null
case "$runner" in /*) ;; *) runner=$(command -v "$runner") ;; esac
program() { [ -x "$home/.local/bin/boardlings" ]; }
says() { grep -qF "$1" "$work/log"; }
clean() { [ -z "$(find "$home" -name '.boardlings.*')" ]; }

new_home 1
printf 'alias a=b\nlast line without newline' >"$home/.zshrc"; cp "$home/.zshrc" "$work/zshrc"
expect 'installs' run "$url" latest /bin/zsh --no-start
expect 'the program is there' program
refute '--no-start does not open it' test -e "$home/started"
expect 'adds the PATH lines' grep -qF '.local/bin' "$home/.zshrc"
expect 'the shell file still works' quiet env -i HOME="$home" PATH=/usr/bin:/bin sh -c '. "$HOME/.zshrc"; command -v boardlings'
expect 'updates' run "$url" 0.0.9 /bin/zsh --no-start
expect 'the version asked for is installed' test "$("$home/.local/bin/boardlings" --version)" = 'boardlings 0.0.9'
expect 'adds the PATH lines only once' test "$(grep -c 'boardlings >>>' "$home/.zshrc")" = 1
expect 'opens it by default, with no terminal' run "$url" latest /bin/zsh
expect 'it was opened' test -e "$home/started"
expect 'uninstalls' run "$url" latest /bin/zsh --uninstall
refute 'the program is gone' program
expect 'disconnects before leaving' test -e "$home/disconnected"
expect 'the shell file is back, byte for byte' cmp -s "$home/.zshrc" "$work/zshrc"

new_home 2
printf 'one\n\n\n' >"$work/rc"; cp "$work/rc" "$home/real"; ln -s real "$home/.zshrc"
run "$url" latest /bin/zsh --no-start; printf 'added later\n' >>"$home/.zshrc"; printf 'added later\n' >>"$work/rc"
run "$url" latest /bin/zsh --uninstall
expect 'keeps what was written after it, and the link' cmp -s "$home/real" "$work/rc"
expect 'the link is still a link' test -L "$home/.zshrc"

new_home 3
run "$url" latest /usr/bin/fish --no-start
expect 'creates the file of a shell without one' test -f "$home/.config/fish/config.fish"
run "$url" latest /usr/bin/fish --uninstall
refute 'and removes the file it created' test -e "$home/.config/fish/config.fish"

new_home 4
printf 'keep\n' >"$home/.zshrc"
run "$url" latest /bin/zsh --no-start
grep -v '<<< boardlings' "$home/.zshrc" >"$work/edited"; printf 'mine\n' >>"$work/edited"; cp "$work/edited" "$home/.zshrc"
run "$url" latest /bin/zsh --uninstall
expect 'an edited block is left alone' cmp -s "$home/.zshrc" "$work/edited"
new_home 12
run "$url" latest /bin/zsh --no-start
awk '/<<< boardlings/ { print "alias mine=1" } { print }' "$home/.zshrc" >"$work/edited"; cp "$work/edited" "$home/.zshrc"
run "$url" latest /bin/zsh --uninstall
expect 'a line somebody wrote inside the block stays' cmp -s "$home/.zshrc" "$work/edited"
expect '  and says so' says 'were edited, so they were left there'

# Writing the file back can fail halfway. A cat and a cp that stop after a few bytes stand in for a full disk.
mkdir "$work/broken"
broken() { # names of the programs that break
  rm -f "$work/broken/"*
  for p in "$@"; do
    printf '#!/bin/sh\nfor last; do :; done\nif [ "$1" = -p ]; then exec /bin/cp "$@"; fi\n' >"$work/broken/$p"
    if [ "$p" = cp ]; then printf 'printf oops >"$last"; exit 1\n' >>"$work/broken/$p"; else printf 'printf oops; exit 1\n' >>"$work/broken/$p"; fi
    chmod +x "$work/broken/$p"
  done
  env -i HOME="$home" PATH="$work/broken:/usr/bin:/bin:/usr/sbin:/sbin" SHELL=/bin/zsh "$runner" -s -- --uninstall <"$root/install.sh" >"$work/log" 2>&1
}
mode() { ls -lL "$1" | cut -c1-10; }
new_home 9
printf 'export A=1\nalias a=b\n' >"$home/real"; chmod 600 "$home/real"; ln -s real "$home/.zshrc"
run "$url" latest /bin/zsh --no-start; cp "$home/real" "$work/before"
refute 'a removal that cannot write is an error' broken cat
expect '  and the shell file is whole' cmp -s "$home/real" "$work/before"
expect '  and says so' says 'left as it was'
refute '  and leaves no copy behind' test -e "$home/.zshrc.boardlings-backup"
refute 'when it cannot be put back either, it is an error' broken cat cp
expect '  and a whole copy stays' cmp -s "$home/.zshrc.boardlings-backup" "$work/before"
expect '  only for its owner' test "$(mode "$home/.zshrc.boardlings-backup")" = '-rw-------'
expect '  and says where' says '.zshrc.boardlings-backup'
expect 'the next removal does not touch either' run "$url" latest /bin/zsh --uninstall
expect '  and the copy is still whole' cmp -s "$home/.zshrc.boardlings-backup" "$work/before"
cp "$work/before" "$home/real"; rm -f "$home/.zshrc.boardlings-backup"
expect 'and with the file back, it works' run "$url" latest /bin/zsh --uninstall
expect '  the lines are gone' test "$(cat "$home/real")" = "$(printf 'export A=1\nalias a=b')"
expect '  the link stays' test -L "$home/.zshrc"
expect '  and so do the permissions' test "$(mode "$home/real")" = '-rw-------'

new_home 5
refused() { # name, words expected
  refute "$1" run "${3:-$url}" latest /bin/zsh --no-start
  expect "  and says why" says "$2"
  refute '  and installs nothing' program
  refute '  and leaves the shell file alone' test -e "$home/.zshrc"
}
restore() { rm -rf "$latest"; cp -R "$work/good" "$latest"; }
rm "$latest/SHA256SUMS"; refused 'stops without SHA256SUMS' 'could not download'; restore
grep -v tar.gz "$latest/SHA256SUMS" >"$work/x" || :; cp "$work/x" "$latest/SHA256SUMS"; refused 'stops without an entry' 'has no entry'; restore
sed 's/boardlings-/old-boardlings-/' "$work/good/SHA256SUMS" >"$latest/SHA256SUMS"; refused 'a similar name is not enough' 'has no entry'; restore
sed 's/^......../00000000/' "$work/good/SHA256SUMS" >"$latest/SHA256SUMS"; refused 'stops on a wrong checksum' 'does not match'; restore
cat "$work/good/SHA256SUMS" "$work/good/SHA256SUMS" >"$latest/SHA256SUMS"; refused 'stops on a repeated entry' 'bad entry'; restore
for f in "$latest"/*.tar.gz; do head -c 200 "$f" >"$work/x"; cp "$work/x" "$f"; done; refused 'stops on a cut package' 'does not match'; restore
refused 'refuses http from another machine' 'must use https' 'http://example.test'
refused 'refuses a lookalike of localhost' 'must use https' 'http://localhost.example.test'
refused 'fails on a redirect that leads nowhere good' 'could not download' "$url/away"

new_home 6
run "$url" 0.0.9 /bin/zsh --no-start
sed 's/^......../00000000/' "$work/good/SHA256SUMS" >"$latest/SHA256SUMS"
refute 'a failed update is an error' run "$url" latest /bin/zsh --no-start; restore
expect 'and keeps the version that worked' test "$("$home/.local/bin/boardlings" --version)" = 'boardlings 0.0.9'
expect 'and leaves nothing behind' clean

# Rosetta, which runs x86 Linux programs on a Mac, creates an empty ~/.cache/rosetta for any program, even ls.
untouched() { case "$(cd "$home" && find . ! -name . | sort | tr '\n' ' ')" in '' | './.cache ./.cache/rosetta ') ;; *) return 1 ;; esac; }
new_home 7
size=$(wc -c <"$root/install.sh"); cut=1000; ran=0
while [ "$cut" -lt "$((size - 12))" ]; do
  head -c "$cut" "$root/install.sh" | env -i HOME="$home" PATH=/usr/bin:/bin SHELL=/bin/zsh BOARDLINGS_BASE_URL="$url" "$runner" >/dev/null 2>&1 || :
  if ! untouched; then ran=1; fi
  cut=$((cut + 401))
done
expect 'a script cut in half does nothing' test "$ran" = 0
new_home 10
mkdir -p "$home/.cache/rosetta"
expect '  not counting what Rosetta leaves' untouched
for f in .zshrc .cache/other .cache/rosetta-2 .cache/rosetta/other; do
  echo x >"$home/$f"; refute "  but counting ~/$f" untouched; rm -f "$home/$f"
done
new_home 11
mkdir "$home/.cache"
refute '  and counting ~/.cache alone' untouched

mkdir "$work/artifacts"; cp "$work"/good/* "$root/install.sh" "$root/install.ps1" "$work/artifacts"
(cd "$work/artifacts" && sum install.sh install.ps1 >>SHA256SUMS)
expect 'bakes another origin' quiet node scripts/bake-origin.mjs "$work/artifacts" "$url/t" "$site/t"
expect 'the new checksums match' sh -c 'cd "$1" && if command -v sha256sum >/dev/null; then sha256sum -c SHA256SUMS; else shasum -a 256 -c SHA256SUMS; fi >/dev/null' - "$site/t/latest/download"
new_home 8
expect 'the baked script needs no setting' quiet env -i HOME="$home" PATH=/usr/bin:/bin:/usr/sbin:/sbin SHELL=/bin/zsh "$runner" "$site/t/latest/download/install.sh" --no-start
expect 'and installs' program
refute 'does not bake into a repository' quiet node scripts/bake-origin.mjs "$work/artifacts" "$url" "$root/out"
refute 'does not bake an http origin' quiet node scripts/bake-origin.mjs "$work/artifacts" http://example.test "$work/o"

[ "$fails" = 0 ] || { printf '%s test(s) failed\n' "$fails"; exit 1; }
echo 'all passed'
