#!/bin/sh
# Writes THIRD_PARTY_NOTICES with the license of every dependency.
set -eu
command -v cargo-about >/dev/null 2>&1 || cargo install cargo-about --version 0.9.3 --locked --features cli
cargo about generate --locked --fail -c scripts/about.toml scripts/about.hbs -o THIRD_PARTY_NOTICES
