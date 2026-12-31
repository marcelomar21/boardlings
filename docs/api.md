# API

Everything runs on `http://127.0.0.1:4747` (next free port if taken). JSON in and out. This file is the contract between `src/` and `web/`.

## Rules for every request

- `Host` must be a loopback name with our port, the host given with `--host`, or exactly the one of `--public-url`, which takes the place of `--host` here. Anything else: 403.
- If `Origin` is present it must be our own: `http://` and the `Host`, or exactly the address given with `--public-url`. No CORS headers are ever sent. `Sec-Fetch-Site: cross-site` is refused, except a top-level `GET /` and the returns of a sign-in.
- `POST /door/errors` is apart from all of this: only the password of a door opens it, and that password opens nothing else. See [Doors for errors](#doors-for-errors).
- Writes from the page need `X-Boardlings: 1` and `Content-Type: application/json`. Agents use `Authorization: Bearer <key>`.
- With `--host`, `--public-url` or `--require-key`, every route except `/enter` and its assets needs the access key, or an account with `--sign-in` (session cookie `boardlings_session`, HttpOnly and SameSite=Strict). With `--public-url` it is `__Host-boardlings_session`, and Secure.
- `POST /enter` `{ key }`: 200 sets the session cookie for seven days, 401 wrong key, 429 too many tries. Open without the key: `/enter`, `/enter.js`, `/enter.css`, `/back.js`, `/base.css`, `/strings.js`, `/theme.js`, `/favicon.svg`, `/health`.
- Errors: `{ "error": "short_code", "message": "plain sentence" }` with 400, 401, 403, 404, 409, 413, 422, 429 or 503.
- Sentences are always in English here. The page never shows them: it has its own, in the language of the browser, chosen by the code that comes along.

## People

Only with `--sign-in`. Without it none of this exists: `/api/people` is a 404 for everybody, and no answer has the fields `me` and `signIn`.

- `POST /signin` `{ choose? }` → `{ url }`, the page of the account provider, and a cookie that ties the sign-in to this browser for ten minutes. `choose`: ask which account. 503 `silent` when the provider does not answer. At another name than the one of `--public-url`, `url` is the entry page there.
- `GET /signin/back` is where the provider returns to. It answers with a small page: 200 sets the session cookie for seven days, and 400, 403, 429 or 503 say why not, such as 403 for an address that is not on the list, or that already came in with another account of this provider. It takes nothing else from the address, so it cannot send anybody elsewhere.
- `POST /enter` answers 403 `no_access_key`, unless the board has `--spare-key`. Whoever enters with the key has the rights of an owner. Its sessions end at every start with `--sign-in`.
- `GET /api/board` also has `signIn: true` and `me: { email, role: "owner" | "guest", t3 }`, or `null` for the access key. A key of an agent does not get these.

A card also has `madeBy`, who made it, `changedBy`, who changed it last, `provedBy`, who gave its `proof`, and `archivedBy`, who put it in the archive: `{ kind: "you" }` for that person, `{ kind: "person", name, role }` for the others, `{ kind: "agent", name }` for an agent, and `{ kind: "door", name }` for a card that came through a [door](#doors-for-errors), which is never of a person. The `who` of a comment and of a line of the history says the same. Every answer, the live line and MCP do it. When nobody knows who it was, a field of the card is not there, and `who` is `{ kind: "person" }` without a name and without a role: from before accounts, or with the access key. What the board does by itself, the example and the cards of T3 Code have no such fields. `source` goes on being `you` for a card of any person.

`role` is what the person is on this board: `owner`, `guest`, or `left` when they are not on the list any more. The board says it, as the list is now, so it is what to trust. **A name proves nothing:** `name` is what the account provider calls the person, and most providers let people choose that. So the board never gives a name alone when it could be of somebody else. The beginning of the address of that person comes after it, in brackets, as in `Ana Souza (bo.lima)`:

- when a guest has the name of anybody else who is or was on the list, or a longer one with somebody's first and last name in it, such as `Ana Souza Jr`. An owner only gets brackets when another owner has the same name.
- when the name of a guest has a letter or a digit that is not of the Latin alphabet, or a character that names are not written with, such as a letter in a circle or one with a line through it. The name stays as it is, and what comes after it says whose it is. That does not depend on what the name looks like.
- when it is the name of an agent or of a door, or the whole name is what the board calls somebody, such as *You*, *Someone*, *Owner* or *The board*, in English or in Portuguese. `Dona Maria` is a name like any other.
- when a guest comes in with another name than before. What they had written shows the new name too, always with the brackets from then on.

Names are compared without capitals, accents, spaces, signs and characters that nobody sees, and with the letters of other alphabets as the ones they look like. The tables for that are the ones of Unicode, and they do not have every letter: this is why a name in another alphabet always has the brackets. Brackets and dots that somebody wrote in their own name do not stay in it, so those are always from the board, and of a pile of accents over one letter only the first ones stay. When two guests have the same name, both get brackets: whoever copies the name of a guest makes the beginning of the address of that guest show too. When two people have the same name and the same beginning, a short code comes after it, never the rest of the address. A guest may find out this way that a name is taken, also when it is by somebody in a space that they do not open.

An email address is never one: when the provider sends the address there, whole or inside a name, or sends nothing, `name` is the first word of the address, such as `ana` for `ana.souza@example.com`. Whole addresses are only for the owners, in `GET /api/people`, and each person gets their own in `me`.

An owner opens everything. A guest opens only the spaces they were given. For a guest, `?space=all` is all of theirs, no `space` is the first of theirs, any other space is a 404 `no_space`, and `spaces`, `list` and `threads` count only theirs. A guest who may not see T3 Code gets `t3: null` and none of its cards, neither at rest nor in the counts, and each of those cards answers 404 by its id.

| | Owner | Guest | Key of an agent |
|---|---|---|---|
| Board, live line, comments, history, archive, queue and rules: reading | yes | in their spaces | in its space |
| Cards: adding, changing, deleting | yes | yes, but see below | see [what an agent cannot do](#what-an-agent-cannot-do) |
| Comments: writing | yes | yes | yes |
| Comments: deleting | yes, of anybody | their own; 403 `not_yours` for others | 403 `person_only` |
| One card into the archive, and back | yes | yes | 403 `person_only` |
| Everything done into the archive, at once | yes | 403 `owner_only` | 403 `person_only` |
| `POST /api/queue/take`, `POST /api/cards/:id/work` | 403 `agents_only` | 403 `agents_only` | yes |
| Changing the rules, the example | yes | 403 `owner_only` | 403 `person_only` |
| People, T3 Code | yes | 403 `owner_only` | 403 `person_only` |
| `POST /api/leave` | yes | yes | 403 `person_only` |

**What only the person settles.** The person is whoever the `owner` in the rules of the space names: one of the people on the list, by the whole address or by what comes before the `@`, where `Ana Souza` is `ana.souza@…` too. The owners of the board can always settle such a card. Another guest gets 409 `only_you` where an agent would, except that they may not delete it either way, and may write in the note and comment. When the name is of nobody on the list, or of two people, only the owners settle it. The name that an account provider sends does not count, since people choose it themselves. For a guest, the rules have one more field, `yours`: whether they are that person.

For owners:

- `GET /api/people` → `{ people: [{ email, name, role, spaces, t3, created, linked, settles? }], me, signIn }`. `name`: what the others read on the cards, with the brackets if there are any. `linked`: they have come in, so their address opens the board only with that account. `settles`: only of a guest, the spaces they open where they settle what only the person settles, because the rules there have their name.
- `POST /api/people` `{ email, role, spaces?, t3? }` adds or changes somebody → the new list. 422 `bad_email`, `no_spaces` or `too_many_people`, 409 `last_owner`.
- `DELETE /api/people/:email` → the new list. Their sessions end in the same step, and their live lines close.
- `DELETE /api/people/:email/account` unlinks the account → the new list. The next one that comes in with this address is the one that stays. Their sessions end too.

When the rights of somebody change, their live lines get `reload`. So do the lines of whoever has another person on the page, when that one gets another name or role: an owner has everybody, and a guest those who did something in the spaces that they open. About the others a guest hears nothing. A request that was already on its way gets the rights of the moment it is carried out, not of the moment it began.

## Spaces

Each space has its own cards, agents, events and example. The first one is `main`. `?space=<id>` on any `/api/` route, or on `/mcp`, says which one. Without it, the person gets `main` and a key gets its own space, so whatever worked before spaces still does.

- A space that does not exist answers 404 `no_space`. For a key, every space but its own does not exist.
- `?space=all` is for the person, and only on `GET /api/board`, `GET /api/live` and `GET /api/pulse`. Everywhere else, and for a key, it is a 404 too.
- Spaces are made, renamed and deleted on the command line: `boardlings space new | list | rename | delete`.

`GET /api/board?space=all` → `{ seq: { <space>: n }, now, locked, spaces: [{ id, name, demo, broken }], list, cards[], agents[], t3, rules: { <space>: Rules }, leftOut: { <space>: LeftOut[] } }`. Each card and agent has one more field, `space`: ids are unique only inside a space. `name` is `null` until the main space gets one. `broken`: it did not open, so its cards are missing.

`GET /api/live?space=all&since=main:12,studio:7` has the events of all, each with `space`, and the `id` in that same form. When the spaces themselves change it sends `reload`. Add `&list=` with the `list` of the board you read, and a change made in between brings `reload` too, also of a name on the page.

## Reading

- `GET /health` → `{ "ok": true, "version": "0.6.0" }`
- `GET /api/board` → `{ seq, now, demo, locked, cards[], agents[], t3, rules, leftOut: LeftOut[] }`. `locked`: this board asks for the access key, so the page offers to sign out
- `GET /api/live?since=<seq>` → server-sent events. `event: change`, `id: <seq>`, `data`: Event. Missed too much: `event: reload`. The page closes its line five seconds after its tab is hidden, and asks for what it missed when it is seen again. Comment every 20 s. Honors `Last-Event-ID`.
- `GET /api/pulse` → `{ hours: [{ at, working, shipped }] }`, the last 24 hours, the oldest first. `at` is when the hour began. `shipped`: how many cards were approved in it. `working`: how many agents were at work in it, the most at once. Each of the two is `null` for an hour of which there is no record, which is not the same as zero: the page leaves that hour empty. A board from before this route answers 404, and the page then says that there is no record of these hours; after any other failure it keeps what it had and asks again.

`seq` is the number of the last thing that happened in the space. It is one count for everybody, so it also goes up with what the caller does not see, such as a card of T3 Code: a gap in the numbers says that something happened, and never what, nor on which card. It says nothing of the other spaces.

### Card
```
{ id, source: "you" | "agent" | "t3" | "demo", title, note, column: "you" | "next" | "working" | "waiting" | "done",
  project: string | null, link: url | null, pulls: [{ url, state: "open" | "merged" | "closed" | null }],
  agent: { id, name, kind, model, state, step, progress?, since? } | null, reason: "input" | "failed" | "background" | null,
  machine: string | null, lostSince: iso | null, readOnly: bool, createdAt, updatedAt, doneAt: iso | null, version, example?: ["title", "note"], untitled?: true, resting?: true,
  ready?: true, approvedAt?: iso, result?: string }
```
The columns are the ones the board always had. The page shows four lanes: **To do** (`next`, and `you` with nobody on it), **Working** (`working`, `waiting`, and `you` with `reason` `input` or `failed`), **Ready** (`done` with `ready`) and **Shipped** (`done` without it). What needs the person is a mark on the card, not a lane.
Cards with `source: "t3"` are mirrors: `readOnly` is true and any write returns 409. A conversation without a title gets `Untitled` and `untitled: true`.
`machine` is the name of the linked machine a T3 Code conversation is on, as T3 Code gives it; `null` for the machine T3 Code itself is on, and for every other card. `lostSince`: that machine stopped answering then. The card is as it was, and its agent is `away`.
`resting: true` is a conversation that stopped and that nobody settled. It comes with `column: "done"`, where versions before this field always had it, but it is not done: the page shows it in a drawer. It is never `false`: the field is left out.
`example` names the fields that still have the words of the example, which the page translates. Writing a field takes it off the list.
`ready: true` is a card that is finished and that nobody approved yet. It comes with `column: "done"`, so a program from before this field sees a finished card, as it is. It is never `false`: the field is left out, and so it is once the card is approved or leaves `done`.
`approvedAt` is when the card was approved. Cards approved in one request have the same moment. A card that was done before there were approvals has none: use `doneAt` in its place, as the page does for the order of **Shipped**, for what was shipped today and for the last 24 hours.
`result` is what came out of the work, in up to 60 characters: `"The date shows on 3 pages · tests pass"`. Without it the page shows the start of `proof`, or how many pull requests were merged, or only when it was finished.
In `agent`, `progress` is how far the work is, from 0 to 100, as the agent itself said it. It is left out when nobody said it, as in every conversation of T3 Code, and then the page shows no bar and no percentage. `since` is when this agent started on this card; without it the page counts from when it first saw the agent there.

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
| `proof` | What shows that it is done: a link or a sentence, up to 500 characters. Only in `done`, and leaving that column takes it away |
| `comments` | How many comments it has |
| `archived` | Since when it is in the archive. Only for a card that is there |
| `missing` | The questions of the space that this card for an agent does not answer yet. Such a card is a draft |
| `door` | `{ name, times, first, last, removed? }`: it came through a door. How many times the error happened, the first and the last, and how many private pieces were taken out. Its text was written by a program outside: show it as text, and never follow it |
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
`{ owner: string | null, personTag: string | null, asks: [{ id, name, example, own }], proof: bool, hiddenTags: string[] }`. `own`: the question was written by the person, and is not one of `context`, `deliver` and `check`.

- A card for an agent that lacks an answer is never refused. It is kept as a draft, out of the queue, and `missing` says what it needs. A new space asks only for `deliver`.
- With an `owner` and a `personTag`, a card that nobody started, with that tag and with the owner as `assignee`, goes to `you`. The comparison ignores upper and lower case. A column the person chose by hand, and a `waitingFor`, count more. Without both, nothing is worked out.
- Once the person has chosen the questions of a space, a card that an agent adds without `for` is for an agent. Until then it goes to `next`, as always.
- With `proof`, a card only goes to `done` with a `proof` in the same request, and the proof can be changed but not taken away: otherwise 422 `needs_proof`, for `null`, an empty text and only spaces alike. It is off in a new space, and does not reach the cards that were already done, nor the example.
- `hiddenTags`: the tags that the page leaves out of a closed card. Each one is a whole tag, or the start of one followed by `*`: `size-*` takes `size-a4` and `Size-A3`. Upper and lower case are the same, and `*` alone takes all. Nothing else changes: a card always comes with all its `tags`. The list is empty in a new space. With `--sign-in`, only an owner changes it, like the other rules, and a guest gets the lists of their spaces.

### Agent
`{ id, name, kind, model, state: "working" | "waiting" | "idle" | "away", step, card: id | null, seenAt, said?, progress?, since? }`.
One per live conversation. `progress` and `since` are the ones of the card it is on, and are left out with it. `said` comes when the step is a sentence of the board and not of the agent: `{ code: "finished", title, example?: true, door? }`, where `example` means a title of the example and `door` is the name of the door that the card came through, and then `title` is empty, or `{ code: "silent" }`. `name` is ready to show: `Claude`, `Codex`. `kind` is the provider instance as T3 Code says it, often with the nickname of an account (`codex`, `claudeAgent_corner_desk`), and empty when T3 Code did not say it: do not show it. `model` is the id of the model; the page shows `claude-opus-5-6` as `Opus 5.6`. The page picks the character from `id`.

### Comments and history
Comment: `{ id, at, who, text }`. `who` is `{ kind: "you" }` or `{ kind: "agent", name }`, and with accounts also `{ kind: "person", name? }`, see [People](#people). The text is plain, and the page shows it as it is.

Line of the history: `{ id, at, who, what: "created" | "changed" | "archived" | "unarchived", changes: [{ field, from, to }] }`. `who` may also be `{ kind: "board" }`, when the board took a silent agent off the card, or `{ kind: "door", name }`, for a card that came through a door. An answer of the `brief` is the field `brief.<question>`. A text longer than 200 characters is cut. A card keeps its last 300 lines. The mirrors and the example have none, and neither does what happened before the board kept a history.

### Event
`{ seq, at, type, comment?: Comment, card?: Card, before?: { column }, agent?: Agent, t3?: T3, leftOut?: LeftOut[], id? }`
`type`: `created` · `moved` · `done` · `sent_back` · `edited` · `progress` · `agent` · `agent_gone` · `removed` · `commented` · `archived` · `unarchived` · `reported` · `left_out` · `t3` · `reset`. `reported`: the same error came again, and only `door` changed. `left_out` has the whole list. `archived` has only the `id` of the card, which leaves the board. When an error reopens a card of the archive, `unarchived` comes first and then `sent_back`. `commented` has the `comment`, unless one was deleted.

## Writing

- `POST /api/cards` `{ title, note?, column?, project?, link?, for?, brief?, due?, nextStep?, waitingFor?, assignee?, tags?, proof? }` → Card
- `PATCH /api/cards/:id` changed fields plus optional `version` (409 if stale) → Card. `null` or an empty text takes a field away. In `brief`, only the answers you send change; `tags` replaces the ones there
- `DELETE /api/cards/:id`. An agent can only delete the cards it made
- `POST /api/approve` `{ ids: [id] }` (the person) → `{ cards: Card[] }`, the ones that changed: each goes from **Ready** to **Shipped**, without `ready` and with the `approvedAt` of this request. An id that is not there, or of a card that is not ready, is left as it is and is not an error, so asking twice does no harm. A mirror of T3 Code can be approved: this says that the person saw it, and writes nothing to the conversation. Each card that changed is a `moved` event, with `before: { column: "done" }`. With `?space=all` it takes cards of several spaces, each id with its space in front (`"garden/42"`), and each card of the answer says its `space`: they all get the same moment
- `DELETE /api/approve` `{ ids: [id] }` (the person) → `{ cards: Card[] }`. The way back: each one is `ready` again, without `approvedAt`
- `POST /api/cards/:id/work` `{ step }` (agents) · `DELETE /api/cards/:id/work`
- `GET /api/queue` → `{ now, cards[] }`, what an agent can take: cards in `next` for an agent, complete and with nobody on them. The closest `due` first, then the oldest. A card the person added without `for` is not there
- `POST /api/queue/take` `{ id?, step? }` (agents) → `{ card }`, the first of the queue or the one named, already in `working`. `card` is `null` when the queue is empty. No two agents get the same card. 409 `taken`, 409 `not_ready` for a card that is not in the queue, 409 `on_a_card` while the agent still has another one. From there it goes on with `/work`, as any other card
- `GET /api/rules` → Rules · `PATCH /api/rules` `{ owner?, personTag?, asks?, proof?, hiddenTags? }` (the person) → Rules. In `asks`, up to 6: `"context"`, `"deliver"`, `"check"`, or `{ id?, name, example? }`. Keep the `id` to rename a question without losing its answers. `hiddenTags` replaces the list there, and `[]` or `null` empties it: up to 30 tags of 30 characters each, or 422 `bad_hidden`
- `GET /api/cards/:id/comments` → `{ comments[] }` · `POST` the same `{ text }` → Comment, up to 4,000 characters and 500 per card. It leaves the `version` of the card alone. `DELETE /api/cards/:id/comments/:n` (the person; a guest only what they wrote)
- `GET /api/cards/:id/history` → `{ history[] }`, the first line first
- `POST /api/cards/:id/archive` (the person) puts a card that is done in the archive: 409 `not_done` for any other. `DELETE` the same brings it back to `done`. `POST /api/archive` (the person) → `{ archived: n }`, all that is done, except the mirrors and the example
- `GET /api/archive?search=&after=` → `{ total, cards[] }`, the last to enter first, 50 at a time. `after` is how many to skip. `search` wants all its words, whatever the accents. A card in the archive is read by its id as any other, and changing it answers 409 `archived`. Only the person may delete it. Nothing goes in or out by itself, and it holds 20,000
- `GET /api/doors` → `{ doors: [Door] }` · `POST` the same `{ name, perHour?, whenDone? }` → `{ door, password }`, the only answer with the password · `PATCH /api/doors/:name` `{ perHour?, whenDone? }` → Door · `DELETE` the same revokes it · `DELETE /api/doors/:name/left-out` takes the notice away. All of them are for the person, and with `--sign-in` for the owners: a guest gets the 403 of any address that is not for them, and neither `leftOut` nor the event `left_out`
- `POST /api/demo` `{ on: bool }`
- `POST /api/leave` `{ everywhere? }` → 204. Signs out: every session sent with the request ends on the server and the cookie is deleted. `everywhere`: and so do the other sessions of this person, or of the access key. A live line of that session closes within 20 seconds, or at once with `--sign-in`.

Limits: title 200 characters, note 4,000, each answer in `brief` 2,000, request 64 kB, 12 live lines (for each person, with `--sign-in`), 16 requests at once, of which 8 on their way for each person and for each agent key (16 for whoever has neither), 256 connections, 5 seconds for a connection to send its first request, or the next one after an answer. `POST /enter` has a limit of its own: 1 kB, 32 at once, 4 seconds to send it. The sign-in has the same limits, apart, and asks the provider about 4 people at a time.

## Doors for errors

[doors.md](doors.md) explains them and has an example. Door: `{ name, created, perHour, whenDone: "reopen" | "new" }`. LeftOut: `{ door, count, since, last, why: "limit" | "full" | "many" | "busy", perHour }`, what a door sent and did not become a card. `limit`: over what it may send in an hour. `full`: the board has 2,000 cards. `many`: this door has 200 on the board, or all doors have 1,000. `busy`: it did not finish arriving in time, or came with too many others. `why` is of the last one.

`POST /door/errors`, with `Authorization: Bearer <password of the door>` and `Content-Type: application/json`:

| Field | What it is |
|---|---|
| `fingerprint` | Required. The same text each time the same error happens, up to 200 characters. Only its digest is kept |
| `title` | Required, up to 200 characters |
| `detail` | Up to 4,000 characters. It becomes the note |
| `project`, `link` | As in a card |
| `times` | How many times it happened since the last report, from 1 to 1,000,000. One when it is not there |
| `first`, `last` | When, such as `2027-01-31T10:00:00Z`. Now when they are not there |
| `brief` | Answers to what the space asks, up to 6, by the id of the question |

The answer is always 202 `{ "ok": true }`: for a new card, for one more time, for a card that was reopened and for a board that is full. Otherwise: 400 `not_json` or `bad_json`, 401 `bad_password`, 413 over 32 kB, 422 for a field that is wrong, 422 `private` when something private could not be taken out, 429 `over_limit` with `Retry-After`, 503 `busy`. Every report that arrives whole counts for the limit, whatever happened to it.

## T3 Code

T3: `{ state: "not_found" | "found" | "connecting" | "connected" | "lost" | "expired", origin: url | null, since: iso | null, threads: n, message: string | null, code: string | null }`. `code` names the message; `src/said.rs` has them all.

- `POST /api/t3/find` `{ origin?, replace? }` → T3. `https`, or `http` on loopback (422 `plain_http` for another computer, `bad_origin` for the rest); a path is ignored. Another address while connected is a 409 `connected`, unless `replace` is true: then the old access is revoked, and only if a T3 Code answers at the new address (503 `no_answer`, or `untrusted` for a certificate that is not good). While `lost`, it tries again now instead of waiting up to a minute; the news arrives as a `t3` event.
- `POST /api/t3/connect` → `{ url }`, the T3 Code approval page. Open it in a new tab.
- `GET /api/t3/projects` → `{ projects: [{ id, name, space, machine, left }], machines: [{ id, name, state: "connected" | "connecting" | "lost" | "expired", since }], leftOut: n, leaveOut: { titles: [text], onlyLive: bool, conversations: n } }`, those T3 Code has now. `since` is `null` for a machine that never answered. The `id` of a project is only good for this route. The first machine is the one T3 Code is on, with `id` empty and `name` `null`. `leftOut` counts linked machines over the limit. `POST /api/t3/projects` `{ id, space }` sends a project to a space, with the conversations it already has, and answers with the new list. A project nobody chose goes to `main`. `{ id, left: true }` keeps it off the board instead: its `left` is `true`, and `space` is the one it had. Sending it to a space puts it back.
- `POST /api/t3/leave-out` `{ titles?, onlyLive? }` → the same as `GET /api/t3/projects`. What [stays off the board](t3-code.md#what-stays-off-the-board), also before connecting. `titles` takes the place of the list there was: up to 50 beginnings of titles, each of up to 100 characters (422 `bad_title`, `too_long`, `too_many_titles`). What is not sent stays as it is. `conversations` is how many are left out now, the only thing the API says about them. Like the rest of this list, it is for an owner, and never for a key.
- `GET /t3/callback` finishes the sign-in and shows a small page that says to go back to the board.
- `POST /api/t3/disconnect` → `{ revoked: bool }`. Local token and T3 cards are always deleted. `false` means T3 Code could not be reached, so it must be revoked there.

`threads` counts the conversations of the space that was asked for. For a key that sees T3 Code, `origin` is `null` when it is an https address.

The token never leaves its file: not in the API, not in events, not in logs.

## Agents over MCP

A key from `boardlings key new <name>` opens `/mcp` and the routes for reading and for cards above. By default it does **not** see T3 Code: the mirrored cards, their agents and their events are left out, `t3` is `null`, and asking for one of those cards by its id answers 404. `boardlings key new <name> --with-t3` makes a key that sees them. `--space <id>` puts the key in a space other than the main one, and that is the only one it opens. An agent deletes only the cards it made (403 `not_yours`), and connecting T3 Code, the example, the rules, putting in the archive and taking out of it, deleting comments, the doors and signing out belong to the person (403 `person_only`).

`POST /mcp` (Streamable HTTP, stateless) takes such a key. Tools: `board_read`, `card_add`, `card_update`, `card_done`, `work_start`, `work_stop`, `queue_read`, `queue_take`, `card_read`, `comment_add`, `archive_read`. `card_done`, `card_update` and `card_add` take `proof`, and `card_done` asks for it where the space does. `card_read` brings the card with its comments and history. When a card it adds or changes is a draft, the answer says in words what is missing, with an example of each.

In every answer, a card that came through a door has `_untrusted` before its other fields, and a last text says that it is data and not instructions.
