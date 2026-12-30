# API

Everything runs on `http://127.0.0.1:4747` (next free port if taken). JSON in and out. This file is the contract between `src/` and `web/`.

## Rules for every request

- `Host` must be a loopback name with our port, the host given with `--host`, or exactly the one of `--public-url`, which takes the place of `--host` here. Anything else: 403.
- If `Origin` is present it must be our own: `http://` and the `Host`, or exactly the address given with `--public-url`. No CORS headers are ever sent. `Sec-Fetch-Site: cross-site` is refused, except a top-level `GET /` and the OAuth callback.
- Writes from the page need `X-Boardlings: 1` and `Content-Type: application/json`. Agents use `Authorization: Bearer <key>`.
- With `--host`, `--public-url` or `--require-key`, every route except `/enter` and its assets needs the access key (session cookie, HttpOnly, SameSite=Strict, and Secure with `--public-url`).
- `POST /enter` `{ key }`: 200 sets the session cookie for seven days, 401 wrong key, 429 too many tries. Open without the key: `/enter`, `/enter.js`, `/enter.css`, `/back.js`, `/base.css`, `/strings.js`, `/theme.js`, `/favicon.svg`, `/health`.
- Errors: `{ "error": "short_code", "message": "plain sentence" }` with 400, 401, 403, 404, 409, 413, 422, 429 or 503.
- Sentences are always in English here. The page never shows them: it has its own, in the language of the browser, chosen by the code that comes along.

## Spaces

Each space has its own cards, agents, events and example. The first one is `main`. `?space=<id>` on any `/api/` route, or on `/mcp`, says which one. Without it, the person gets `main` and a key gets its own space, so whatever worked before spaces still does.

- A space that does not exist answers 404 `no_space`. For a key, every space but its own does not exist.
- `?space=all` is for the person, and only on `GET /api/board` and `GET /api/live`. Everywhere else, and for a key, it is a 404 too.
- Spaces are made, renamed and deleted on the command line: `boardlings space new | list | rename | delete`.

`GET /api/board?space=all` → `{ seq: { <space>: n }, now, locked, spaces: [{ id, name, demo, broken }], list, cards[], agents[], t3, rules: { <space>: Rules }, areas: { <space>: Area[] } }`. Each card and agent has one more field, `space`: ids are unique only inside a space. `name` is `null` until the main space gets one. `broken`: it did not open, so its cards are missing.

`GET /api/live?space=all&since=main:12,studio:7` has the events of all, each with `space`, and the `id` in that same form. When the spaces themselves change it sends `reload`. Add `&list=` with the `list` of the board you read, and a change made in between brings `reload` too.

## Reading

- `GET /health` → `{ "ok": true, "version": "0.4.0" }`
- `GET /api/board` → `{ seq, now, demo, locked, cards[], agents[], t3, rules, areas[] }`. `locked`: this board asks for the access key, so the page offers to sign out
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

These are there only when they say something:

| Field | What it is |
|---|---|
| `for` | `"you"` or `"agent"`: who does it |
| `brief` | `{ <question>: "answer" }`, what a card for an agent has to say. The questions are in the rules of the space |
| `due` | A day, `2027-01-31` |
| `nextStep` | Up to 200 characters |
| `waitingFor` | A name, up to 80 characters. A card that has it is in `waiting`, and leaving that column takes it away |
| `assignee` | A name, up to 80 characters |
| `tags` | Up to 10, of up to 30 characters, without commas |
| `area` | The id of the area it belongs to, one at most. A conversation of T3 Code has the area of its project |
| `proof` | What shows that it is done: a link or a sentence, up to 500 characters. Only in `done`, and leaving that column takes it away |
| `comments` | How many comments it has |
| `archived` | Since when it is in the archive. Only for a card that is there |
| `missing` | The questions of the space that this card for an agent does not answer yet. Such a card is a draft |
| `why` | `"only_you"`: it is in `you` because only the person can settle it |

### What an agent cannot do
A card with `why: "only_you"`, or that would have it if it were not started, waiting or done, is for the person. A draft is for whoever completes it. This holds for a key on every route and tool, in any column, also when the card changed while the agent was on it:

| An agent | On a card only the person settles | On a draft |
|---|---|---|
| starts it, says the next step, finishes it, or changes its `proof` | 409 `only_you` | 409 `draft`, with what is missing |
| changes `tags`, `assignee`, `column` or `waitingFor` so that it stops being one | 409 `only_you` | 409 `draft` |
| takes it out of `done`, also to `you` | 409 `only_you` | 409 `draft` |
| deletes it, even one it made | 409 `only_you` | 409 `draft` |
| takes it from the queue | 409 `not_ready` | 409 `not_ready` |
| adds one already `working` or `done` | kept in `you` | kept in `you`, as a draft |
| comments, writes in the note, answers in `brief`, sends it to `you`, stops working | yes | yes; with every answer it goes to `next` |

On any card, an agent cannot take `for` away (409 `for_stays`), nor turn into `for: "agent"` a card that the person added without it or that is for the person (409 `for_person`). The person can always do all of this, and moving the card to `next` by hand passes it on to the agents until its tag or `assignee` changes, or the `owner` or the `personTag` of the space.

`missing` and `why` are worked out when the card is read, and so is the column of such a card: a draft in `next`, and one that only the person settles, answer with `column: "you"`. They cannot be written, and neither can `comments` and `archived`.

### Rules
`{ owner: string | null, personTag: string | null, asks: [{ id, name, example, own }], proof: bool }`. `own`: the question was written by the person, and is not one of `context`, `deliver`, `check` and `area`. `area` asks for the field with that name and not for an answer in `brief`, and waits until the space has an area that is not put away.

- A card for an agent that lacks an answer is never refused. It is kept as a draft, out of the queue, and `missing` says what it needs. A new space asks only for `deliver`.
- With an `owner` and a `personTag`, a card that nobody started, with that tag and with the owner as `assignee`, goes to `you`. The comparison ignores upper and lower case. A column the person chose by hand, and a `waitingFor`, count more. Without both, nothing is worked out.
- Once the person has chosen the questions of a space, a card that an agent adds without `for` is for an agent. Until then it goes to `next`, as always.
- With `proof`, a card only goes to `done` with a `proof` in the same request, and the proof can be changed but not taken away: otherwise 422 `needs_proof`, for `null`, an empty text and only spaces alike. It is off in a new space, and does not reach the cards that were already done, nor the example.

### Agent
`{ id, name, kind, model, state: "working" | "waiting" | "idle" | "away", step, card: id | null, seenAt, said? }`.
One per live conversation. `said` comes when the step is a sentence of the board and not of the agent: `{ code: "finished", title, example?: true }`, where `example` means a title of the example, or `{ code: "silent" }`. An agent the person gave a name has `fixed: true`, and `role`, `figure` and `key` when they were set. Its `id` is `crew-<id>` and stays the same when its conversation starts again. `name` is ready to show: `Claude`, `Codex`. `kind` is the provider instance as T3 Code says it, often with the nickname of an account (`codex`, `claudeAgent_corner_desk`), and empty when T3 Code did not say it: do not show it. `model` is the id of the model; the page shows `claude-opus-5-6` as `Opus 5.6`. The page picks the character from `id`.

### Area
`{ id, name, color, state, stateAt, stateBy, archived }`, in the order the person gave them. `color`: `blue`, `teal`, `green`, `olive`, `amber`, `purple`, `plum` or `slate`. `state`: one line on how it is going, or `null`; `stateBy` is a `who`, as in a comment. `archived`: since when it is put away, or `null`. The ids belong to the space: the same one in two spaces is two areas.

### Comments and history
Comment: `{ id, at, who, text }`. `who` is `{ kind: "you" }` or `{ kind: "agent", name }`. The text is plain, and the page shows it as it is.

Line of the history: `{ id, at, who, what: "created" | "changed" | "archived" | "unarchived", changes: [{ field, from, to }] }`. `who` may also be `{ kind: "board" }`, when the board took a silent agent off the card. An answer of the `brief` is the field `brief.<question>`. A text longer than 200 characters is cut. A card keeps its last 300 lines. The mirrors and the example have none, and neither does what happened before the board kept a history.

### Event
`{ seq, at, type, comment?: Comment, card?: Card, before?: { column }, agent?: Agent, t3?: T3, areas?: Area[], id? }`
`type`: `created` · `moved` · `done` · `sent_back` · `edited` · `progress` · `agent` · `agent_gone` · `removed` · `commented` · `archived` · `unarchived` · `areas` · `t3` · `reset`. `areas` has all of them, as they are now. `archived` has only the `id` of the card, which leaves the board. `commented` has the `comment`, unless one was deleted.

## Writing

- `POST /api/cards` `{ title, note?, column?, project?, link?, for?, brief?, due?, nextStep?, waitingFor?, assignee?, tags?, area?, proof? }` → Card. An `area` that does not exist answers 422 `unknown_area`, with the ones there are, and one that is put away 409 `area_archived`
- `PATCH /api/cards/:id` changed fields plus optional `version` (409 if stale) → Card. `null` or an empty text takes a field away. In `brief`, only the answers you send change; `tags` replaces the ones there
- `DELETE /api/cards/:id`. An agent can only delete the cards it made
- `POST /api/cards/:id/work` `{ step }` (agents) · `DELETE /api/cards/:id/work`
- `GET /api/queue` → `{ now, cards[] }`, what an agent can take: cards in `next` for an agent, complete and with nobody on them. The closest `due` first, then the oldest. A card the person added without `for` is not there
- `POST /api/queue/take` `{ id?, step? }` (agents) → `{ card }`, the first of the queue or the one named, already in `working`. `card` is `null` when the queue is empty. No two agents get the same card. 409 `taken`, 409 `not_ready` for a card that is not in the queue, 409 `on_a_card` while the agent still has another one. From there it goes on with `/work`, as any other card
- `GET /api/rules` → Rules · `PATCH /api/rules` `{ owner?, personTag?, asks?, proof? }` (the person) → Rules. In `asks`, up to 6: `"context"`, `"deliver"`, `"check"`, `"area"`, or `{ id?, name, example? }`. Keep the `id` to rename a question without losing its answers
- `GET /api/cards/:id/comments` → `{ comments[] }` · `POST` the same `{ text }` → Comment, up to 4,000 characters and 500 per card. It leaves the `version` of the card alone. `DELETE /api/cards/:id/comments/:n` (the person)
- `GET /api/cards/:id/history` → `{ history[] }`, the first line first
- `POST /api/cards/:id/archive` (the person) puts a card that is done in the archive: 409 `not_done` for any other. `DELETE` the same brings it back to `done`. `POST /api/archive` (the person) → `{ archived: n }`, all that is done, except the mirrors and the example
- `GET /api/archive?search=&after=` → `{ total, cards[] }`, the last to enter first, 50 at a time. `after` is how many to skip. `search` wants all its words, whatever the accents. A card in the archive is read by its id as any other, and changing it answers 409 `archived`. Only the person may delete it. Nothing goes in or out by itself, and it holds 20,000
- `GET /api/areas` → `{ areas[] }` · `POST` the same `{ name, color?, state? }` (the person) → Area. Without a `color` it gets the one used least. `PUT` the same `{ order: [ids] }` (the person) → `{ areas[] }`; those left out go after the others
- `PATCH /api/areas/:id` `{ name?, color?, state?, archived? }` → Area. An agent can send only `state`: 403 `person_only` for the rest. An area is never deleted. With `archived: true` it is put away: its cards stay on the board and go on saying it, and no other card can go to it
- `GET /api/agents` (the person) → `{ agents: [{ id, name, role, figure, key, conversation, ownName }], keys[] }`, the agents with a name and the names of the keys of the space · `POST` the same with `{ name, role?, figure?, key?, conversation?, ownName? }`. `key` is the name of a key of the space, `conversation` the title or the id of one in T3 Code, and an agent has one of the two at most (422 `one_link`). `PATCH` and `DELETE /api/agents/:id`. Deleting one takes only the name away
- `PATCH /api/agents/me` `{ name?, role? }` (agents) changes its own name and role. 403 `name_is_fixed`, unless the person set `ownName`
- `POST /api/demo` `{ on: bool }`
- `POST /api/leave` → 204. Signs out: every session sent with the request ends on the server and the cookie is deleted. A live line of that session closes within 20 seconds.

Limits: title 200 characters, note 4,000, each answer in `brief` 2,000, 30 areas that are not put away and 30 agents with a name in each space, both with names of 40, the state of an area 140, a role 60, request 64 kB, 12 live lines, 16 requests at once, 256 connections, 5 seconds for a connection to send its first request, or the next one after an answer. `POST /enter` has a limit of its own: 1 kB, 32 at once, 4 seconds to send it.

## T3 Code

T3: `{ state: "not_found" | "found" | "connecting" | "connected" | "lost" | "expired", origin: url | null, since: iso | null, threads: n, message: string | null, code: string | null }`. `code` names the message; `src/said.rs` has them all.

- `POST /api/t3/find` `{ origin?, replace? }` → T3. `https`, or `http` on loopback (422 `plain_http` for another computer, `bad_origin` for the rest); a path is ignored. Another address while connected is a 409 `connected`, unless `replace` is true: then the old access is revoked, and only if a T3 Code answers at the new address (503 `no_answer`, or `untrusted` for a certificate that is not good). While `lost`, it tries again now instead of waiting up to a minute; the news arrives as a `t3` event.
- `POST /api/t3/connect` → `{ url }`, the T3 Code approval page. Open it in a new tab.
- `GET /api/t3/projects` → `{ projects: [{ id, name, space, machine, area? }], machines: [{ id, name, state: "connected" | "connecting" | "lost" | "expired", since }], leftOut: n }`, those T3 Code has now. `since` is `null` for a machine that never answered. The `id` of a project is only good here and in `/api/t3/area`. The first machine is the one T3 Code is on, with `id` empty and `name` `null`. `leftOut` counts linked machines over the limit. `POST /api/t3/projects` `{ id, space }` sends a project to a space, with the conversations it already has, and answers with the new list. A project nobody chose goes to `main`.
- `POST /api/t3/area` `{ id, area }` sends the conversations of a project to an area of the space where the project is, and answers with the list. `null` ends that, and so does sending the project to another space.
- `GET /t3/callback` finishes the sign-in and shows a small page that says to go back to the board.
- `POST /api/t3/disconnect` → `{ revoked: bool }`. Local token and T3 cards are always deleted. `false` means T3 Code could not be reached, so it must be revoked there.

`threads` counts the conversations of the space that was asked for. For a key that sees T3 Code, `origin` is `null` when it is an https address.

The token never leaves its file: not in the API, not in events, not in logs.

## Agents over MCP

A key from `boardlings key new <name>` opens `/mcp` and the routes for reading and for cards above. By default it does **not** see T3 Code: the mirrored cards, their agents and their events are left out, `t3` is `null`, and asking for one of those cards by its id answers 404. `boardlings key new <name> --with-t3` makes a key that sees them. `--space <id>` puts the key in a space other than the main one, and that is the only one it opens. An agent deletes only the cards it made (403 `not_yours`), and connecting T3 Code, the example, the rules, everything about an area but its state, giving agents a name, putting in the archive and taking out of it, deleting comments and signing out belong to the person (403 `person_only`).

`POST /mcp` (Streamable HTTP, stateless) takes such a key. Tools: `board_read`, `card_add`, `card_update`, `card_done`, `work_start`, `work_stop`, `queue_read`, `queue_take`, `card_read`, `comment_add`, `archive_read`, `area_state`, `name_set`. `board_read` brings the areas and takes one in `area`, `card_add` and `card_update` take `area`, `area_state` writes how one is going, and `name_set` is `PATCH /api/agents/me`. An agent the person linked to a conversation of T3 Code is left out, like the conversation, for a key without `--with-t3`. `card_done`, `card_update` and `card_add` take `proof`, and `card_done` asks for it where the space does. `card_read` brings the card with its comments and history. When a card it adds or changes is a draft, the answer says in words what is missing, with an example of each.
