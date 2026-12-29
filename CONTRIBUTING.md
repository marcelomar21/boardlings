# Contributing

Small pull requests are the easiest to accept. For a large change, open an issue first. English and Portuguese are both fine.

## Run it

You need [Rust](https://rustup.rs) and Node.js 22 or newer. Node only runs the scripts and the page tests: there is nothing to install with npm.

```sh
git config core.hooksPath .githooks   # refuses a commit with a secret in it
cargo run -- demo                     # an example board; nothing is saved
```

## Before you open the pull request

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
node tests-ui/run.mjs                 # the page, in a Chromium found on your computer
sh scripts/test-install.sh            # only if you changed install.sh
```

## Rules of the project

- Local first: no account, no telemetry, no request to anyone but the T3 Code of the person.
- From T3 Code, read only, and never the messages.
- A character moves because something happened, never as decoration.
- The page is plain HTML, CSS and JavaScript, with no framework and nothing loaded from outside.
- Every text appears in English and Portuguese, in `web/strings.js`.
- Invented data only in examples, tests and pictures. Never real names, addresses or keys.
- Works on macOS, Linux and Windows.

[docs/architecture.md](docs/architecture.md) explains the parts, and [docs/api.md](docs/api.md) is the contract between the server and the page.

By contributing you agree to the [MIT license](LICENSE) and the [code of conduct](CODE_OF_CONDUCT.md).
