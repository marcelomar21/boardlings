#!/bin/sh
# Opens every package in a folder and scans the programs and their text.  scripts/scan-packages.sh <folder>
set -eu
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
count=0
for p in "$1"/boardlings-*.tar.gz "$1"/boardlings-*.zip; do
  [ -f "$p" ] || continue
  d=$work/$(basename "$p"); mkdir "$d"
  case "$p" in
    *.zip) unzip -q "$p" -d "$d"; f=$d/boardlings.exe ;;
    *) tar -xzf "$p" -C "$d"; f=$d/boardlings ;;
  esac
  [ -f "$f" ] || { echo "scan-packages: $(basename "$p") has no program" >&2; exit 1; }
  node scripts/check-binary.mjs "$f"
  # A table of bits (0x55…, 0x33…) that falls next to `StripPrefixError`, and TruffleHog takes the two
  # for a key of a service called Fixer. Only a line that is exactly this table is left out.
  strings -a "$f" | grep -vxF 'UUUUUUUUUUUUUUUU3333333333333333' >"$f.txt"
  strings -a -e l "$f" >"$f.wide.txt"
  count=$((count + 1))
done
[ "$count" -gt 0 ] || { echo 'scan-packages: no package found' >&2; exit 1; }
sh scripts/scan-secrets.sh "$work"
echo "scan-packages: $count program(s)"
