#!/bin/sh
# Builds and packs one target, with no path of this machine inside.  scripts/build.sh <build> <output>
set -eu
build=$1 out=$2 ext=''
case "$build" in
  macos-arm64) target=aarch64-apple-darwin ;;
  macos-x64) target=x86_64-apple-darwin ;;
  linux-x64) target=x86_64-unknown-linux-musl ;;
  linux-arm64) target=aarch64-unknown-linux-musl ;;
  windows-x64) target=x86_64-pc-windows-msvc ext=.exe ;;
  *) echo "unknown build: $build" >&2; exit 1 ;;
esac
rustup target add "$target"
case "$build" in linux-*) command -v musl-gcc >/dev/null 2>&1 || { sudo apt-get update -qq; sudo apt-get install -y -qq musl-tools; } ;; esac
here=$PWD home=$HOME sep=$(printf '\037')
case "$build" in windows-*) here=$(cygpath -w "$PWD") home=$(cygpath -w "$HOME") ;; esac
# The later rule wins, so the longer path comes last.
flags="--remap-path-prefix=$home=/user${sep}--remap-path-prefix=$here=/boardlings"
case "$build" in windows-*)
  flags="$flags${sep}-Ctarget-feature=+crt-static"
  # The same for the C code, which names its own files in its errors, with the long path or with the
  # short one (RUNNER~1). Git Bash must not rewrite them.
  export CFLAGS="-d1trimfile:$home\\ -d1trimfile:$(cygpath -d "$HOME")\\" MSYS2_ENV_CONV_EXCL=CFLAGS ;;
esac
CARGO_ENCODED_RUSTFLAGS=$flags cargo build --release --locked --target "$target"
node scripts/check-binary.mjs "target/$target/release/boardlings$ext"
node scripts/package.mjs "target/$target/release/boardlings$ext" "$build" "$out"
