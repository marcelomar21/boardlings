#!/bin/sh
# Boardlings installer for macOS and Linux. No administrator rights needed.
#   curl -fsSL https://github.com/marcelomar21/boardlings/releases/latest/download/install.sh | sh
# Options (after "sh -s --"): --no-start, --uninstall, --help
# BOARDLINGS_VERSION picks a version. BOARDLINGS_BASE_URL picks another origin.
#
# Everything lives in functions and the last line calls main, so a download cut
# in half runs nothing.

ORIGIN='https://github.com/marcelomar21/boardlings/releases' # boardlings:origin

MARK_BEGIN='# >>> boardlings >>>'
MARK_END='# <<< boardlings <<<'
LINE='export PATH="$PATH:$HOME/.local/bin"'
LINE_FISH='set -gx PATH $PATH "$HOME/.local/bin"'

say() { printf '%s\n' "$*"; }
die() { printf 'boardlings: %s\n' "$*" >&2; exit 1; }

usage() {
  say 'Usage: install.sh [--no-start] [--uninstall]'
  say '  --no-start   install without opening Boardlings'
  say '  --uninstall  remove the program and the PATH lines this installer added'
}

target() {
  os=$(uname -s)
  cpu=$(uname -m)
  case "$os" in
    Darwin)
      os=macos
      # A shell running under Rosetta reports x86_64 on Apple silicon.
      if [ "$cpu" = x86_64 ] && [ "$(sysctl -n sysctl.proc_translated 2>/dev/null)" = 1 ]; then cpu=arm64; fi
      ;;
    Linux) os=linux ;;
    *) die "$os is not supported by this script. On Windows, use install.ps1." ;;
  esac
  case "$cpu" in
    arm64 | aarch64) cpu=arm64 ;;
    x86_64 | amd64) cpu=x64 ;;
    *) die "there is no build for $cpu yet. You can build from source." ;;
  esac
  say "$os-$cpu"
}

# Only https, or plain http to this same machine. Redirects obey the same rule.
protocols() {
  case "$1" in
    *[!A-Za-z0-9:/._~%-]*) die 'the download address has characters that are not allowed.' ;;
    https://?*) say '=https' ;;
    http://127.0.0.1 | http://127.0.0.1[:/]* | http://localhost | http://localhost[:/]*) say '=http' ;;
    *) die 'the download address must use https.' ;;
  esac
}

fetch() {
  curl -fsSL --proto "$protos" --proto-redir "$protos" --retry 2 --connect-timeout 20 -o "$2" "$1" ||
    die "could not download $1. Check your connection and try again."
}

sha256() {
  if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1"
  elif command -v shasum >/dev/null 2>&1; then shasum -a 256 "$1"
  else die 'neither sha256sum nor shasum was found, so the download cannot be verified.'
  fi | awk '{ print $1; exit }'
}

# Stops unless the list has exactly one entry for the file and it matches.
verify() {
  want=$(awk -v f="$2" '$2 == f || $2 == "*" f { print $1 }' "$3")
  case "$want" in
    '') die "SHA256SUMS has no entry for $2. Nothing was installed." ;;
    *[!0-9a-f]*) die "SHA256SUMS has a bad entry for $2. Nothing was installed." ;;
  esac
  [ "${#want}" -eq 64 ] || die "SHA256SUMS has a bad entry for $2. Nothing was installed."
  got=$(sha256 "$1") || exit 1
  if [ "$got" != "$want" ]; then
    rm -f "$1"
    die "the checksum of $2 does not match. The download was deleted and nothing was installed."
  fi
}

shell_file() {
  case "${SHELL##*/}" in
    zsh) say "${ZDOTDIR:-$HOME}/.zshrc" ;;
    bash) if [ "$(uname -s)" = Darwin ]; then say "$HOME/.bash_profile"; else say "$HOME/.bashrc"; fi ;;
    fish) say "${XDG_CONFIG_HOME:-$HOME/.config}/fish/config.fish" ;;
    *) say "$HOME/.profile" ;;
  esac
}

ends_with_newline() { [ -z "$(tail -c 1 "$1")" ]; }

add_path() {
  case ":$PATH:" in *":$bin_dir:"*) return 0 ;; esac
  file=$(shell_file)
  if [ -f "$file" ] && grep -qF "$MARK_BEGIN" "$file"; then
    say "Open a new terminal to use the boardlings command."
    return 0
  fi
  # The note lets --uninstall give the file back exactly as it was.
  note=''
  if [ ! -e "$file" ]; then
    mkdir -p "$(dirname "$file")" || die "could not create the folder of $file"
    note=' new file'
  elif [ -s "$file" ] && ! ends_with_newline "$file"; then
    note=' no final newline'
    printf '\n' >>"$file" || die "could not write to $file"
  fi
  case "$file" in
    *.fish) line=$LINE_FISH ;;
    *) line=$LINE ;;
  esac
  printf '%s%s\n%s\n%s\n' "$MARK_BEGIN" "$note" "$line" "$MARK_END" >>"$file" || die "could not write to $file"
  say "Added $bin_dir to your PATH in $file. Open a new terminal to use the boardlings command."
}

# Writes over a file, in place, to keep links and permissions. That empties the file first, so until the new
# text is all there a copy stays next to it, for a full disk or a computer that turns off halfway.
replace() { # file, new text
  backup="$1.boardlings-backup"
  if ! (umask 077; cp -p "$1" "$backup") || ! cmp -s "$1" "$backup"; then
    rm -f "$backup"
    die "could not keep a copy of $1, so it was not changed. Remove the Boardlings lines by hand."
  fi
  if cat "$2" >"$1" && cmp -s "$2" "$1"; then
    rm -f "$backup"
    return 0
  fi
  if cmp -s "$backup" "$1" || { cp "$backup" "$1" && cmp -s "$backup" "$1"; }; then
    rm -f "$backup"
    die "could not write to $1, so it was left as it was. Remove the Boardlings lines by hand."
  fi
  die "could not write to $1. Your file, as it was, is in $backup"
}

remove_path() {
  for file in "${ZDOTDIR:-$HOME}/.zshrc" "$HOME/.bash_profile" "$HOME/.bashrc" "$HOME/.profile" \
    "${XDG_CONFIG_HOME:-$HOME/.config}/fish/config.fish"; do
    if [ -e "$file.boardlings-backup" ]; then
      say "An earlier removal stopped halfway. Compare $file with $file.boardlings-backup, keep the right one and delete the backup."
      continue
    fi
    [ -f "$file" ] || continue
    grep -qF "$MARK_BEGIN" "$file" || continue
    # Unless it is our line between the two marks, the block was edited by hand: cutting would eat what somebody wrote.
    if ! awk -v b="$MARK_BEGIN" -v e="$MARK_END" -v l="$LINE" -v f="$LINE_FISH" '
      index($0, b) == 1 { o++; from = NR; next }
      $0 == e { c++; to = NR; next }
      from && NR == from + 1 { ours = ($0 == l || $0 == f) }
      END { exit !(o == 1 && c == 1 && ours && to == from + 2) }' "$file"; then
      say "The Boardlings lines in $file were edited, so they were left there. Remove them by hand."
      continue
    fi
    tail_newline=1
    ends_with_newline "$file" || tail_newline=0
    awk -v b="$MARK_BEGIN" -v e="$MARK_END" -v tail_newline="$tail_newline" '
      index($0, b) == 1 { skip = 1; bare = ($0 ~ /no final newline$/); after = 0; next }
      $0 == e && skip { skip = 0; next }
      !skip { if (n++) printf "\n"; printf "%s", $0; after = 1 }
      END { if (n && (after ? tail_newline : !bare)) printf "\n" }' "$file" >"$tmp/shell" || die "could not read $file"
    if [ ! -s "$tmp/shell" ] && grep -qF "$MARK_BEGIN new file" "$file"; then
      rm -f "$file"
    else
      replace "$file" "$tmp/shell"
    fi
    say "Removed the Boardlings lines from $file."
  done
}

uninstall() {
  if [ -x "$bin_dir/boardlings" ]; then
    "$bin_dir/boardlings" disconnect </dev/null >/dev/null 2>&1 ||
      say 'Could not disconnect T3 Code. If it was connected, revoke Boardlings there, in Settings, Sharing & access.'
    rm -f "$bin_dir/boardlings" || die "could not remove $bin_dir/boardlings"
    say "Removed $bin_dir/boardlings."
  else
    say "Boardlings is not in $bin_dir."
  fi
  remove_path
  say 'Your cards were kept. To delete them too, install again and run: boardlings uninstall --purge'
}

main() {
  set -eu
  umask 022
  start=1
  action=install
  for arg in "$@"; do
    case "$arg" in
      --no-start) start=0 ;;
      --uninstall) action=uninstall ;;
      --help | -h) usage; return 0 ;;
      *) usage >&2; die "unknown option: $arg" ;;
    esac
  done
  [ -n "${HOME:-}" ] || die 'HOME is not set.'
  bin_dir="$HOME/.local/bin"
  tmp=$(mktemp -d) || die 'could not create a temporary folder.'
  staged=''
  trap 'rm -rf "$tmp"; if [ -n "$staged" ]; then rm -f "$staged"; fi' EXIT
  trap 'exit 130' INT
  trap 'exit 143' TERM

  if [ "$action" = uninstall ]; then uninstall; return 0; fi

  command -v curl >/dev/null 2>&1 || die 'curl is needed. Install it and try again.'
  origin=${BOARDLINGS_BASE_URL:-$ORIGIN}
  origin=${origin%/}
  protos=$(protocols "$origin") || exit 1
  version=${BOARDLINGS_VERSION:-latest}
  version=${version#v}
  case "$version" in
    '' | *[!0-9A-Za-z.-]*) die 'BOARDLINGS_VERSION should look like 0.1.0.' ;;
    latest) base="$origin/latest/download" ;;
    *) base="$origin/download/v$version" ;;
  esac
  build=$(target) || exit 1
  package="boardlings-$build.tar.gz"

  say "Downloading Boardlings ($version, $build)"
  fetch "$base/SHA256SUMS" "$tmp/SHA256SUMS"
  fetch "$base/$package" "$tmp/$package"
  verify "$tmp/$package" "$package" "$tmp/SHA256SUMS"

  mkdir "$tmp/out"
  tar -xzf "$tmp/$package" -C "$tmp/out" boardlings || die 'could not open the package.'
  if [ ! -f "$tmp/out/boardlings" ] || [ -L "$tmp/out/boardlings" ]; then die 'the package does not have the program.'; fi

  mkdir -p "$bin_dir" || die "could not create $bin_dir"
  staged="$bin_dir/.boardlings.$$"
  cp "$tmp/out/boardlings" "$staged" || die "could not write to $bin_dir"
  chmod 755 "$staged"
  installed=$("$staged" --version </dev/null) || die 'the program does not run on this system. Nothing was changed.'
  mv -f "$staged" "$bin_dir/boardlings" || die "could not write to $bin_dir"
  staged=''
  say "Installed $installed in $bin_dir."
  add_path

  if [ "$start" = 1 ]; then
    rm -rf "$tmp"
    say 'Opening Boardlings. Press Ctrl+C to stop it.'
    exec "$bin_dir/boardlings" </dev/null
  fi
  say 'Run it with: boardlings'
}

main "$@"
