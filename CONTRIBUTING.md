# Contributing

Small pull requests are the easiest to accept. For a large change, open an issue first. English and Portuguese are both fine.

## Your first pull request

1. Pick a [good first issue](https://github.com/marcelomar21/boardlings/issues?q=is%3Aissue+is%3Aopen+label%3A%22good+first+issue%22), or open an issue with your own idea. Comment that you are taking it.
2. Fork the repository, clone your fork and create a branch.
3. [Run the example board](#run-it) and make your change.
4. [Run the tests](#before-you-open-the-pull-request).
5. Open the pull request. Say what changed and how you tested it.

## Run it

You need [Rust](https://rustup.rs) and Node.js 22 or newer. Node only runs the scripts and the page tests: there is nothing to install with npm.

```sh
git config core.hooksPath .githooks   # refuses a commit with a secret in it
cargo run -- demo                     # an example board; nothing is saved
```

To look at the page without building the program, a small server in Node serves `web/` with invented data, only on your computer:

```sh
node web-proof/board.mjs normal       # or: t3, full, empty, error, offline, loading. Then open http://127.0.0.1:4750
node web-proof/board-shots.mjs out    # a picture of every scene in the folder `out`; with --film, the frames of the story too
node web-proof/board-check.mjs        # measures the page in a browser: where each card starts and lands, the keyboard, sizes, contrast
node web-proof/board-check.mjs "09 "  # only the checks whose name has this in it
```

It answers in the formats the page expects, also where the program does not have them yet: `agent.progress`, `agent.since`, `result`, `ready` and `approvedAt` on a card, `GET /api/pulse` and `POST` or `DELETE /api/approve`. They are described in [docs/api.md](docs/api.md).

## Before you open the pull request

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
node tests-ui/run.mjs                 # the page, in a Chromium found on your computer
sh scripts/test-install.sh            # only if you changed install.sh
```

If you changed the page, run its tests too. They need Chrome, Chromium or Edge, and open it without a window, with a temporary profile. If it is not found, set `BOARDLINGS_CHROME` to the path of the browser program.

```sh
cargo build                           # the page tests use this build
node tests-ui/run.mjs
```

## Rules of the project

- Local first: no telemetry, no account unless the person asks for it with `--sign-in`, and no request to anyone but their T3 Code and, then, the provider they chose.
- From T3 Code, read only, and never the messages.
- A character moves because something happened, never as decoration.
- The page is plain HTML, CSS and JavaScript, with no framework and nothing loaded from outside.
- Every text appears in English and Portuguese, in `web/strings.js`.
- Invented data only in examples, tests and pictures. Never real names, addresses or keys.
- Works on macOS, Linux and Windows.

[docs/architecture.md](docs/architecture.md) explains the parts, and [docs/api.md](docs/api.md) is the contract between the server and the page.

By contributing you agree to the [MIT license](LICENSE) and the [code of conduct](CODE_OF_CONDUCT.md).
