# API

Everything runs on `http://127.0.0.1:4747` (next free port if taken). JSON in and out. This file is the contract between `src/` and `web/`.

## Rules for every request

- `Host` must be a loopback name with our port, the host given with `--host`, or exactly the one of `--public-url`, which takes the place of `--host` here. Anything else: 403.
- If `Origin` is present it must be our own: `http://` and the `Host`, or exactly the address given with `--public-url`. No CORS headers are ever sent. `Sec-Fetch-Site: cross-site` is refused, except a top-level `GET /` and the returns of a sign-in.
- Writes from the page need `X-Boardlings: 1` and `Content-Type: application/json`. Agents use `Authorization: Bearer <key>`.
- With `--host`, `--public-url` or `--require-key`, every route except `/enter` and its assets needs the access key, or an account with `--sign-in` (session cookie `boardlings_session`, HttpOnly and SameSite=Strict). With `--public-url` it is `__Host-boardlings_session`, and Secure.
- `POST /enter` `{ key }`: 200 sets the session cookie for seven days, 401 wrong key, 429 too many tries. Open without the key: `/enter`, `/enter.js`, `/enter.css`, `/back.js`, `/base.css`, `/strings.js`, `/theme.js`, `/favicon.svg`, `/health`.
- Errors: `{ "error": "short_code", "message": "plain sentence" }` with 400, 401, 403, 404, 409, 413, 422, 429 or 503.
- Sentences are always in English here. The page never shows them: it has its own, in the language of the browser, chosen by the code that comes along.

## People

Only with `--sign-in`. Without it none of this exists: `/api/people` is a 404 for everybody, and no answer has the fields `me` and `signIn`.

- `POST /signin` `{ choose? }` → `{ url }`, the page of the account provider, and a cookie that ties the sign-in to this browser for ten minutes. `choose`: ask which account. 503 `silent` when the provider does not answer. At another name than the one of `--public-url`, `url` is the entry page there.
- `GET /signin/back` is where the provider returns to. It answers with a small page: 200 sets the session cookie for seven days, and 400, 403, 429 or 503 say why not, such as 403 for an address that is not on the list, or that already came in with another account of this provider. It takes nothing else from the address, so it cannot send anybody elsewhere.
- `POST /enter` answers 403 `no_access_key`, unless the board has `--spare-key`. Whoever enters with the key has the rights of an owner.
- `GET /api/board` also has `signIn: true` and `me: { email, role: "owner" | "guest", t3 }`, or `null` for the access key. A key of an agent does not get these.

A card also has `madeBy`, who made it, and `changedBy`, who changed it last: `{ kind: "you" }` for that person, `{ kind: "person", name }` for the others, and `{ kind: "agent", name }`. The answer, the live line and MCP all say it. The field is not there when nobody knows: a card from before accounts, one of the example or of T3 Code, and what was done with the access key or by the board itself. `source` goes on being `you` for a card of any person.

An owner opens everything. A guest opens only the spaces they were given. For a guest, `?space=all` is all of theirs, no `space` is the first of theirs, any other space is a 404 `no_space`, and `spaces`, `list` and `threads` count only theirs. `t3` is `null` for a guest who may not see it. A guest may use the routes for reading and for cards, and `POST /api/leave`. Everywhere else the answer is 403 `owner_only`.

For owners:

- `GET /api/people` → `{ people: [{ email, name, role, spaces, t3, created, linked }], me, signIn }`. `name`: what the others read on the cards. `linked`: they have come in, so their address opens the board only with that account.
- `POST /api/people` `{ email, role, spaces?, t3? }` adds or changes somebody → the new list. 422 `bad_email`, `no_spaces` or `too_many_people`, 409 `last_owner`.
- `DELETE /api/people/:email` → the new list. Their sessions end in the same step, and their live lines close.
- `DELETE /api/people/:email/account` unlinks the account → the new list. The next one that comes in with this address is the one that stays. Their sessions end too.

When the rights of somebody change, their live lines get `reload`. A request that was already on its way gets the rights of the moment it is carried out, not of the moment it began.

## Spaces

Each space has its own cards, agents, events and example. The first one is `main`. `?space=<id>` on any `/api/` route, or on `/mcp`, says which one. Without it, the person gets `main` and a key gets its own space, so whatever worked before spaces still does.

- A space that does not exist answers 404 `no_space`. For a key, every space but its own does not exist.
- `?space=all` is for the person, and only on `GET /api/board` and `GET /api/live`. Everywhere else, and for a key, it is a 404 too.
- Spaces are made, renamed and deleted on the command line: `boardlings space new | list | rename | delete`.

`GET /api/board?space=all` → `{ seq: { <space>: n }, now, locked, spaces: [{ id, name, demo, broken }], list, cards[], agents[], t3 }`. Each card and agent has one more field, `space`: ids are unique only inside a space. `name` is `null` until the main space gets one. `broken`: it did not open, so its cards are missing.

`GET /api/live?space=all&since=main:12,studio:7` has the events of all, each with `space`, and the `id` in that same form. When the spaces themselves change it sends `reload`. Add `&list=` with the `list` of the board you read, and a change made in between brings `reload` too.

## Reading

- `GET /health` → `{ "ok": true, "version": "0.3.0" }`
- `GET /api/board` → `{ seq, now, demo, locked, cards[], agents[], t3 }`. `locked`: this board asks for the access key, so the page offers to sign out
- `GET /api/live?since=<seq>` → server-sent events. `event: change`, `id: <seq>`, `data`: Event. Missed too much: `event: reload`. The page closes its line five seconds after its tab is hidden, and asks for what it missed when it is seen again. Comment every 20 s. Honors `Last-Event-ID`.

### Card
```
{ id, source: "you" | "agent" | "t3" | "demo", title, note, column: "you" | "next" | "working" | "waiting" | "done",
  project: string | null, link: url | null, pulls: [{ url, state: "open" | "merged" | "closed" | null }],
  agent: { id, name, kind, model, state, step } | null, reason: "input" | "failed" | "background" | null,
  machine: string | null, lostSince: iso | null, readOnly: bool, createdAt, updatedAt, doneAt: iso | null, version, example?: ["title", "note"], untitled?: true }
```
Cards with `source: "t3"` are mirrors: `readOnly` is true and any write returns 409. A conversation without a title gets `Untitled` and `untitled: true`.
`machine` is the name of the linked machine a T3 Code conversation is on, as T3 Code gives it; `null` for the machine T3 Code itself is on, and for every other card. `lostSince`: that machine stopped answering then. The card is as it was, and its agent is `away`.
`example` names the fields that still have the words of the example, which the page translates. Writing a field takes it off the list.

### Agent
`{ id, name, kind, model, state: "working" | "waiting" | "idle" | "away", step, card: id | null, seenAt, said? }`.
One per live conversation. `said` comes when the step is a sentence of the board and not of the agent: `{ code: "finished", title, example?: true }`, where `example` means a title of the example, or `{ code: "silent" }`. `name` is ready to show: `Claude`, `Codex`. `kind` is the provider instance as T3 Code says it, often with the nickname of an account (`codex`, `claudeAgent_corner_desk`), and empty when T3 Code did not say it: do not show it. `model` is the id of the model; the page shows `claude-opus-5-6` as `Opus 5.6`. The page picks the character from `id`.

### Event
`{ seq, at, type, card?: Card, before?: { column }, agent?: Agent, t3?: T3, id? }`
`type`: `created` · `moved` · `done` · `sent_back` · `edited` · `progress` · `agent` · `agent_gone` · `removed` · `t3` · `reset`.

## Writing

- `POST /api/cards` `{ title, note?, column?, project?, link? }` → Card
- `PATCH /api/cards/:id` changed fields plus optional `version` (409 if stale) → Card
- `DELETE /api/cards/:id`. An agent can only delete the cards it made
- `POST /api/cards/:id/work` `{ step }` (agents) · `DELETE /api/cards/:id/work`
- `POST /api/demo` `{ on: bool }`
- `POST /api/leave` `{ everywhere? }` → 204. Signs out: every session sent with the request ends on the server and the cookie is deleted. `everywhere`: and so do the other sessions of this person, or of the access key. A live line of that session closes within 20 seconds, or at once with `--sign-in`.

Limits: title 200 characters, note 4,000, request 64 kB, 12 live lines (for each person, with `--sign-in`), 16 requests at once, of which 8 on their way for each person and for each agent key (16 for whoever has neither), 256 connections, 5 seconds for a connection to send its first request, or the next one after an answer. `POST /enter` has a limit of its own: 1 kB, 32 at once, 4 seconds to send it. The sign-in has the same limits, apart, and asks the provider about 4 people at a time.

## T3 Code

T3: `{ state: "not_found" | "found" | "connecting" | "connected" | "lost" | "expired", origin: url | null, since: iso | null, threads: n, message: string | null, code: string | null }`. `code` names the message; `src/said.rs` has them all.

- `POST /api/t3/find` `{ origin?, replace? }` → T3. `https`, or `http` on loopback (422 `plain_http` for another computer, `bad_origin` for the rest); a path is ignored. Another address while connected is a 409 `connected`, unless `replace` is true: then the old access is revoked, and only if a T3 Code answers at the new address (503 `no_answer`, or `untrusted` for a certificate that is not good). While `lost`, it tries again now instead of waiting up to a minute; the news arrives as a `t3` event.
- `POST /api/t3/connect` → `{ url }`, the T3 Code approval page. Open it in a new tab.
- `GET /api/t3/projects` → `{ projects: [{ id, name, space, machine }], machines: [{ id, name, state: "connected" | "connecting" | "lost" | "expired", since }], leftOut: n }`, those T3 Code has now. `since` is `null` for a machine that never answered. The `id` of a project is only good for this route. The first machine is the one T3 Code is on, with `id` empty and `name` `null`. `leftOut` counts linked machines over the limit. `POST /api/t3/projects` `{ id, space }` sends a project to a space, with the conversations it already has, and answers with the new list. A project nobody chose goes to `main`.
- `GET /t3/callback` finishes the sign-in and shows a small page that says to go back to the board.
- `POST /api/t3/disconnect` → `{ revoked: bool }`. Local token and T3 cards are always deleted. `false` means T3 Code could not be reached, so it must be revoked there.

`threads` counts the conversations of the space that was asked for. For a key that sees T3 Code, `origin` is `null` when it is an https address.

The token never leaves its file: not in the API, not in events, not in logs.

## Agents over MCP

A key from `boardlings key new <name>` opens `/mcp` and the routes for reading and for cards above. By default it does **not** see T3 Code: the mirrored cards, their agents and their events are left out, `t3` is `null`, and asking for one of those cards by its id answers 404. `boardlings key new <name> --with-t3` makes a key that sees them. `--space <id>` puts the key in a space other than the main one, and that is the only one it opens. An agent deletes only the cards it made (403 `not_yours`), and connecting T3 Code, the example and signing out belong to the person (403 `person_only`).

`POST /mcp` (Streamable HTTP, stateless) takes such a key. Tools: `board_read`, `card_add`, `card_update`, `card_done`, `work_start`, `work_stop`.
