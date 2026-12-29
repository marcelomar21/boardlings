#!/bin/sh
# The Rust version used in CI and releases. Installs rustup too, on a Linux machine that lacks it.
set -eu
RUST=1.101.0
RUSTUP=1.29.4
if ! command -v rustup >/dev/null 2>&1; then
  case "$(uname -sm)" in
    'Linux x86_64') sum=dd881cd289f588cae10e098b675fe77e2dc66cba7246a2ef2381f33a0f363c13 ;;
    'Linux aarch64') sum=62688ed6e38d7331725d3d7d6029811188350be85d74f07f6edf22929a8a9125 ;;
    *) echo 'Install rustup first: https://rustup.rs' >&2; exit 1 ;;
  esac
  init=$(mktemp -d)/rustup-init
  curl -fsSL --proto '=https' -o "$init" "https://static.rust-lang.org/rustup/archive/$RUSTUP/$(uname -m)-unknown-linux-gnu/rustup-init"
  echo "$sum  $init" | sha256sum -c - >/dev/null
  chmod +x "$init"
  "$init" -y --no-modify-path --default-toolchain none
  PATH=$HOME/.cargo/bin:$PATH
  if [ -n "${GITHUB_PATH:-}" ]; then echo "$HOME/.cargo/bin" >>"$GITHUB_PATH"; fi
fi
rustup toolchain install "$RUST" --profile minimal --component clippy,rustfmt --no-self-update
rustup default "$RUST"
