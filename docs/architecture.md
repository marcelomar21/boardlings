# Architecture

One program, one process, one SQLite file. No account, no cloud, no telemetry, no update check: Boardlings sends nothing out. An agent with a key does read the board, and may send on what it reads. [api.md](api.md) is the contract with the page.

```
T3 Code ──(OAuth + MCP, read only)──▶ t3.rs ─┐
the person ──(page, http.rs)─────────────────┼─▶ store.rs ──▶ numbered events ──▶ /api/live ──▶ page
agents ──(key, http.rs or mcp.rs)────────────┤
the example (demo.rs) ───────────────────────┘
```

| File | What it owns |
|---|---|
| `store.rs` | Cards, agents and events. Every change passes here, inside a transaction, and is announced only once stored |
| `t3.rs` | Finding T3 Code, the sign-in, the reading loop, turning conversations into cards. See [t3-code.md](t3-code.md) |
| `http.rs` | Routes, the guard every request passes, protective headers, the live line, the embedded page |
| `mcp.rs` | The six tools for agents |
| `access.rs` | Agent keys, the access key and sessions, stored as SHA-256 digests |
| `said.rs` | The notices about the T3 Code connection, each with the code the page translates |
| `client.rs` | HTTP to loopback only: no TLS, DNS, proxy or redirects |
| `net.rs` | Accepting connections, with limits on headers, connections and stalled readers |
| `demo.rs` | The made-up team shown on a new board |
| `paths.rs` | The data folder, the lock, private file writes |
| `shell.rs` | Taking the PATH lines of the installer out of the shell files |
| `main.rs` | The command line |

## Events

Each change gets the next number. A page that lost its line sends the last number it saw and receives what it missed, up to 300 events. When it missed more, or some of those events were wiped, it gets `reload` and reads the board again. More than twelve new cards at once arrive as one `reset`. The last 1,000 events are kept.

A character moves only because of an event. An agent that says nothing for 20 minutes is taken off its card, and when T3 Code stops answering its agents are shown as away.

## Who may ask

The board listens on `127.0.0.1`. That alone does not keep out a page open in the same browser, so every request is checked:

- `Host` has to be ours, which stops DNS rebinding.
- `Origin`, when present, has to be ours. No CORS header is ever sent.
- `Sec-Fetch-Site` has to be `same-origin` or `none`. Other ports on this computer count as "same site" for a browser, so `same-site` is refused too. The exception is a top-level visit to `/`, `/enter` or the T3 Code callback.
- Writes need `X-Boardlings: 1`, which a form or a simple cross-site request cannot send.
- The policy for the page allows only our own scripts and styles, none inline, and no frames.

Other programs running as you on this computer can reach the board. They could read its files anyway.

**Other accounts of this computer can reach it too.** `127.0.0.1` belongs to the computer, not to the person, so without a key any account signed in to it can read and change the board, although it cannot read the files. On a computer that several people use, start it with `--require-key`: it still listens only on `127.0.0.1`, and asks for the access key.

`--host` also listens on another address. From then on everything needs the access key, on loopback too, except the exact list in `api.md` and the return of a sign-in that started here, which carries a one-time `state`. The connection is plain HTTP: use it on a network you trust. With `--host 0.0.0.0` any IP address is accepted in `Host`, and no name is.

An agent's key reads the board and changes cards, and what an agent reads goes wherever that agent sends it. So a key does not see what came from T3 Code unless it was made with `--with-t3`, and it deletes only the cards that agent made.

A cookie belongs to an address, not to a port. When you open the board at an address, the browser also sends the session to any other service on that same address, whatever its port, and that service could use it to enter the board. This is why a session lasts seven days and **Sign out** ends it on the server. If you do not trust everything that runs on that address, give the board a name of its own.

`--public-url https://board.example` is for a proxy that adds HTTPS. The board keeps listening on `127.0.0.1` and asks for the access key there too. It accepts that one `Host` and that one origin, only with `https`, and marks the cookie `Secure`. The names of `--host` stop counting. The proxy has to pass on the `Host` it received. Never make it write another `Host`, such as `127.0.0.1:4747`: the check above compares the origin with the `Host`, so a made-up one either breaks every change or, with the origin removed as well, hides which site is asking.

## Data folder

| System | Folder |
|---|---|
| macOS | `~/Library/Application Support/Boardlings` |
| Linux | `$XDG_DATA_HOME/boardlings`, or `~/.local/share/boardlings` |
| Windows | `%LOCALAPPDATA%\Boardlings\data` |

`BOARDLINGS_DATA` changes it. On macOS and Linux the folder is created for its owner only. It holds `board.db`, `t3-token.json` (mode 0600) while T3 Code is connected, and two small files that say a board is running. A second `boardlings` on the same folder opens the first one instead, or stops with an error when it asks for something the first one does not do, such as `--require-key`.

`boardlings demo` keeps everything in memory and cannot connect to anything.

## Working on it

```sh
cargo test
cargo clippy --all-targets
BOARDLINGS_WEB=web cargo run     # debug builds read the page from the folder
```

The tests start real servers on free ports, including a made-up T3 Code. They never touch a real one.
