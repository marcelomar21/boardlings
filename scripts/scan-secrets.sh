#!/bin/sh
# Two scanners over the whole history, or over a folder. Any finding fails. Linux only.
#   scripts/scan-secrets.sh            the history
#   scripts/scan-secrets.sh <folder>   built files
set -eu
GITLEAKS=8.30.1
TRUFFLEHOG=3.101.0
case "$(uname -m)" in
  x86_64)
    g=x64 t=amd64
    GITLEAKS_SHA=551f6fc83ea457d62a0d98237cbad105af8d557003051f41f3e7ca7b3f2470eb
    TRUFFLEHOG_SHA=6e23e5a51c4be627243c31300c3b00f0aa8582d8de691c6be1d0a0b4e4108b67 ;;
  aarch64)
    g=arm64 t=arm64
    GITLEAKS_SHA=e4a487ee7ccd7d3a7f7ec08657610aa3606637dab924210b3aee62570fb4b080
    TRUFFLEHOG_SHA=24238c8ce1fd697755db00a229378c629e1f99bef43649e26632e845c3dcf0ea ;;
  *) echo 'scan-secrets: no scanner for this machine' >&2; exit 1 ;;
esac
# A new folder every time: a scanner left by someone else is never used.
tools=$(mktemp -d)
trap 'rm -rf "$tools"' EXIT
get() { # name, address, checksum
  curl -fsSL --proto '=https' --proto-redir '=https' -o "$tools/$1.tar.gz" "$2"
  echo "$3  $tools/$1.tar.gz" | sha256sum -c - >/dev/null
  tar -xzf "$tools/$1.tar.gz" -C "$tools" "$1"
}
get gitleaks "https://github.com/gitleaks/gitleaks/releases/download/v$GITLEAKS/gitleaks_${GITLEAKS}_linux_$g.tar.gz" "$GITLEAKS_SHA"
get trufflehog "https://github.com/trufflesecurity/trufflehog/releases/download/v$TRUFFLEHOG/trufflehog_${TRUFFLEHOG}_linux_$t.tar.gz" "$TRUFFLEHOG_SHA"
bad=0
# Gitleaks ends well even when it could not read, so its own errors count as a failure.
leaks() {
  "$tools/gitleaks" "$@" --no-banner --no-color --redact 2>"$tools/leaks" || bad=1
  cat "$tools/leaks"
  if grep -qE ' (ERR|FTL|WRN) ' "$tools/leaks"; then bad=1; fi
}
report=$tools/report.json
if [ $# -eq 0 ]; then
  [ "$(git rev-list --all --count)" -gt 0 ]
  [ "$(git rev-parse --is-shallow-repository)" = false ]
  leaks git --log-opts=--all .
  "$tools/trufflehog" git "file://$PWD" --no-verification --no-update --fail --fail-on-scan-errors --json >"$report" 2>"$tools/log" || bad=1
else
  leaks dir "$1"
  "$tools/trufflehog" filesystem "$1" --no-verification --no-update --fail --fail-on-scan-errors --json >"$report" 2>"$tools/log" || bad=1
fi
if [ -s "$report" ]; then
  # The report holds the values, so only the kind and the place are shown.
  jq -r '"trufflehog: \(.DetectorName) in \(.SourceMetadata.Data | (.Git // .Filesystem) | .file)"' "$report"
  bad=1
fi
rm -f "$report"
if [ "$bad" != 0 ]; then echo 'scan-secrets: failed'; exit 1; fi
echo 'scan-secrets: both scanners found nothing'
