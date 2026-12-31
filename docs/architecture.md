# Architecture

One program, one process, one SQLite file for each space. No account, no cloud, no telemetry, no update check: Boardlings sends nothing out. The only place it talks to is the T3 Code you connect and, if you ask for it with `--sign-in`, the account provider you chose. An agent with a key does read the board, and may send on what it reads. [api.md](api.md) is the contract with the page.

```
T3 Code ──(OAuth + MCP, read only)──▶ t3.rs ─┐
the person ──(page, http.rs)─────────────────┼─▶ store.rs ──▶ numbered events ──▶ /api/live ──▶ page
agents ──(key, http.rs or mcp.rs)────────────┤
programs that report errors ──(password, door.rs)┤
the example (demo.rs) ───────────────────────┘
```

Each space has a `store.rs` of its own. `spaces.rs` keeps them, and the guard in `http.rs` picks which one a request may touch.

| File | What it owns |
|---|---|
| `store.rs` | Cards, agents and events. Every change passes here, inside a transaction, and is announced only once stored |
| `t3.rs` | Finding T3 Code, the sign-in, the reading loop, the linked machines, each on a task of its own, turning conversations into cards. See [t3-code.md](t3-code.md) |
| `http.rs` | Routes, the guard every request passes, protective headers, the live line, the embedded page |
| `leave_out.rs` | Which conversations of T3 Code stay off the board: the rule, how a title is compared, and where a project that is left out is kept |
| `rules.rs` | What a space asks of a card for an agent, whether finishing takes proof, and which cards only the person settles. Works out the column that is shown |
| `mcp.rs` | The eleven tools for agents |
| `door.rs` | The doors for errors: who may knock, what a report may say, and the one answer it gets. See [doors.md](doors.md) |
| `scrub.rs` | Takes private things out of a text that came from outside, or says that it cannot |
| `store/reports.rs` | What a report does to the cards, and the count of what was left out |
| `spaces.rs` | The open spaces, making and deleting one, catching up with what the command line did |
| `access.rs` | Agent keys, the access key and sessions, stored as SHA-256 digests; the list of spaces and which T3 Code project goes where |
| `names.rs` | When two names look the same, and which ones are not of plain letters or are words of the board |
| `people.rs` | The people on the list, what each one opens, their sessions, and what a guest may ask for |
| `signin.rs` | Entering with an account: OpenID Connect, and the check of what the provider answers |
| `backup.rs` | Copying every space while the board runs, and the way back |
| `said.rs` | The notices about the T3 Code connection and about signing in, each with the code the page translates |
| `client.rs` | HTTP to T3 Code and to the account provider: plain on loopback, TLS anywhere else, with the certificates the system trusts. No proxy, no redirects |
| `net.rs` | Accepting connections, with limits on headers, connections and stalled readers |
| `demo.rs` | The made-up team shown on a new board |
| `paths.rs` | The data folder, the lock, private file writes |
| `shell.rs` | Taking the PATH lines of the installer out of the shell files |
| `main.rs` | The command line |

## Events

Each change gets the next number. A page that lost its line sends the last number it saw and receives what it missed, up to 300 events. When it missed more, or some of those events were wiped, it gets `reload` and reads the board again. More than twelve new cards at once arrive as one `reset`. The last 1,000 events are kept.

A character moves only because of an event. An agent that says nothing for 20 minutes is taken off its card, and when T3 Code stops answering its agents are shown as away.

### Four lanes

The server keeps the columns it always had: `you`, `next`, `working`, `waiting` and `done`. The page shows four lanes, and works out the lane of a card when it draws it (`lane`, in `board.js`), so a version of the server that knows nothing about lanes fills them all the same:

| Lane | Cards |
|---|---|
| **To do** | `next`, and `you` when nobody is on the card: a draft, what only the person settles, what the person kept |
| **Working** | `working` and `waiting`, and `you` when an agent stopped to ask or its last run failed (`reason` is `input` or `failed`) |
| **Ready** | `done` with `ready: true`: finished, and nobody approved it |
| **Shipped** | `done` without it |

What needs the person is not a lane: it is a red mark on the card, a number at the top of the lane, and a filter (the **Needs you** counter, or the line at the top of the crew) that leaves only those cards and agents. On a phone, where one lane shows at a time, the filter goes to the first lane that has something to show.

**Ready** has the last one that finished on top. **Shipped** goes by when each card was approved (`approvedAt`), and by `doneAt` for a card from before there were approvals; cards approved together keep the order they had. The **Shipped today** counter and the bars of the last 24 hours count approvals too.

Approving is one request for all the cards (`POST /api/approve`). The page moves them at once, each from its own place, a moment after the one before, and goes back if the server refuses. The same request with `DELETE` is the way back, behind **Undo**. A card dropped on **Ready** is refused where it is dropped: the pointer says so, and a sentence says why.

### A closed card, and the order of what needs the person

A closed card shows up to two tags, and `+N` for the others. The space can leave some out (`hiddenTags`), and those do not count in the N. When the card says that only the person can settle it, the tag that made it so is left out too. All this is decided on the page (`tagsOf`, in `board.js`): the API always gives all the tags, and so do the open card, the archive and the search.

At the top of **To do**, what needs the person goes by what is urgent, in one space and in *Everything* alike:

1. a due date that passed or is today, the oldest first
2. a due date to come, the closest first
3. what only the person can settle
4. everything else, drafts included

Then comes what an agent can take. An agent that stopped to wait for an answer or an approval is in **Working**, below the cards whose agent works. Conversations of a machine out of reach go last.

With `--sign-in` this is the order of whoever is looking. A card that waits for one person comes by its date, or in the third place, to that person and to the owners. To another guest, who cannot settle it, it is in the last one even when it is late.

Inside each one the oldest card goes first. No card is hidden by this. Today is the day where the browser is. The page looks at it every half a minute and when the person comes back to it, so the order also changes at midnight.

A card does not move while the person is on it: under a finger, open in the panel, or with the keyboard on it and in sight. What was above it stays above, what is new goes below, and the page scrolls as much as it takes for the card to stay under the eyes. When the person leaves it, or does nothing for two minutes, everything goes to its place. A change that the person makes on the page moves the card at once.

From the press of a finger or of the mouse button on a card to its release, no card changes place, in any column: a browser loses the click when what was pressed moves meanwhile. What the cards say goes on being new, in every lane. The events that would add, move or take away a card wait in line, and are played when the click arrives, before it is dealt with. The wait also ends when the press is cancelled, the window loses the focus, the mouse comes back without its button down, or nothing is heard of the press for five seconds.

### Who works is in sight

Whoever opens the board sees the agents at work without scrolling. In **Working**, the cards whose agent works go first, then those that need the person, then those with an agent in another state, then those with nobody. Inside each one the oldest goes first, so a step, a comment or another title never changes a place. An agent on a machine out of reach does not count as working.

The crew starts with who works, who waits and who is free, by name, so that starting or stopping never changes a place. Then come those who need the person, those who are away and those on a machine out of reach. An agent keeps the place that its name gave it when it entered the list, whatever the title becomes. Above the list, one line says how many need the person, and turns the filter on. While a card is on its way, nobody in the crew changes place: a piece leaves from where it is seen and comes back to the same spot. Up to six agents, each one has a line that says what it does. With more they are drawn as tiles, and the line below the list says it for the one under the pointer, with the keyboard on it or chosen. A list that does not fit fades at the edge and says how many are past it.

Each agent has a ring. With `progress` it fills that far. Without it, as in every conversation of T3 Code, it is dotted and says for how long the agent has been at it: nothing on the page looks like a percentage that nobody gave. The ring and the words always say the same state. While the piece of an agent is out on a card, its place in the crew shows its shadow.

T3 Code takes a conversation out of **Working** as soon as its run ends or waits, and it may be running again seconds later. So the page waits 6 seconds before it shows that somebody left (`LINGER`, in `app.js`). Meanwhile the card and the agent say what is new, with the piece in its new pose, but keep their place and size. This is only what the page shows: what the person does to the card, and the way back from it, start from where the server has it. If the agent goes on before that, nothing has moved. The time counts from when it stopped, whatever else arrives. Nothing waits when the card needs the person, is done, loses contact or is changed by the person on this page, nor when the agent starts another card. A conversation that starts to stay off the board leaves the page at once too, with what was still to be said about it.

## Cards for agents

The person or an agent says that a card is for an agent. The space says what such a card has to answer. `rules.rs` puts both together when a card is read, and nothing of it is stored: a draft is stored in `next` like any other card, and shows in `you` while an answer is missing. So a change of the rules reaches every card at once, and open pages hear a `reset`. The same goes for the cards that only the person can settle.

What an agent may not do with such a card is decided in one place, `Rules::open_to_agents` and `Rules::agent_may`, which look at the stored card and not at the column it shows in. Every way to start, change or delete a card passes there, inside the transaction that writes.

The queue is a question to the same table, not a second list. Taking a card is `work_start` in the same transaction that looked for it, and SQLite lets one writer in at a time, so two agents never get the same one. An agent that goes silent for 20 minutes is taken off the card, which returns to the queue.

These fields are in a column of their own, `more`, that version 0.3.0 and the ones before it do not touch. It opens the board and leaves out what it does not know: there, a draft and a card for the person look like any other card in `next`. Back in the new version, the fields are where they were, except the ones that went with a column the card left there: its proof, whom it waited for, and that the person had passed it on.

The tags that a space leaves out of a closed card are not kept with its other rules, but in a line of their own, `hidden-tags`. Version 0.4.0 writes the rules again whole when the person changes one there, and would lose what it does not know. It never touches that line: there the closed cards show all their tags, and back in 0.5.0 the list is as it was.

On the page, what is being written in **New card** stays in the browser until it is added or started over. It is forgotten on **Sign out**.

## What stays with a card

Comments and the history are two tables beside the cards. `save`, where every change of a card passes, compares the card before and after and writes the line of the history in the same transaction, so nothing changes without one. The history is there to understand what happened. It cuts long texts and cannot undo anything.

A card in the archive is the same row with a date in `archived`, and everything that reads the board leaves it out. The number of comments and the date are kept out of the version of the card, so neither gets in the way of somebody who is editing it.

Deleting a card deletes its comments and history, and a card that is not done any more leaves the archive. So is the end of what goes with a column, such as the proof, and of the comments that the stored events quote. These are triggers in the file and not code, because version 0.3.0 knows none of it, nor do the ones before it, and one of them may be what changes the card. In those versions the comments, the history and the proof do not show, and the cards of the archive are back in **Done**. Nothing is lost: back in the new version, a card that it left alone is in the archive again. They have no notion of proof either, so there it is not asked for. They also count the cards of the archive in their limit of 2,000: with that many in all, such a version opens and changes cards but adds none until some are deleted.

Everything that was written, by a person or an agent, reaches the page as text and is put there with `textContent`.

## Spaces

A space is a board apart: its cards, agents, events and example are in its own file. The main one is `board.db`, which is also where the list of spaces and the keys are, so a folder from version 0.1.0 needs no conversion. Version 0.1.0 still opens the folder: it shows the main space and does not know the others.

What keeps them apart:

- A `Store` holds one file and knows nothing about the others. There is no "space" column to forget in a query.
- The space is settled in the guard, before any route runs. Routes receive it, and never read `?space=` themselves.
- A key is made for one space and cannot change. When it names another one, the answer is the 404 of a space that does not exist, on every route, and the list of spaces is not even read. Its digest is stored so that version 0.1.0, which would open the main space to any key, refuses it.
- Live lines listen to the channel of one space. Event numbers count inside a space, and so does the number of conversations in `t3`.
- `?space=all` is for the person, and only to read. `tests/spaces.rs` tries to cross by every way in.

`boardlings space` changes the list in `board.db`. A running board follows the list on each request, and looks at it every second for its open lines. When a space is deleted its keys go in the same step, then its lines close, then its files are deleted. Its id is kept, without the name, and is never used again: a new space with the same name gets `studio-2`, so nothing that still knows the old one reaches the new one. The event numbers of a new space start from the clock, so a number from one space is never taken for one of another.

A conversation that starts to belong to another space leaves the old one without a trace. Its card goes, and with it every event of T3 Code kept there, since old events quote titles. An open page hears only `reset`. If a space cannot be opened, its conversations wait for it and are not shown elsewhere. Version 0.1.0 puts every conversation in the main space, so when a board with more than one space starts, the cards that version wrote are taken out until T3 Code says where each one goes.

### Conversations that stay off the board

The rule is in `board.db`, for all spaces. `T3::heed` reads it and takes out what it covers from what was read, before `deal` puts anything in a space, and keeps only the ids, in memory, to count them and to be sure they are in no space. If the rule cannot be read, nothing is written. A running board looks at the rule every second, so that the terminal can change it.

When a conversation goes, SQLite could keep a piece of it: `secure_delete` clears the place of a row, but not a copy that is left behind when rows move inside a page. So `Store::scrub` writes the file again (`VACUUM`) and empties the log beside it, whenever a card of T3 Code leaves a space. If something is in the way, the next reading tries again. `tests/leave_out.rs` looks for the titles in every byte of the data folder, of the copy and of what the program prints.

### Projects of several machines

Ids of T3 Code repeat between machines, so a project is known by its machine and its id. The machine on this computer, the *home*, keeps bare ids, exactly as version 0.2.0 wrote them and still reads them. For any other machine the key is the id of the machine, a separator and the id of the project, in the same table. Version 0.2.0 never asks for such a key, and when it deletes a space those rules go with the others. The card of a conversation elsewhere has an id made from that key, `t3-m.…`, which no conversation at home can have.

Only a T3 Code on loopback can be the home. If the T3 Code on loopback turns out to be another machine, every key is written again in one step, so each rule stays with its machine. A bare rule from before the home was known also holds, once, for whatever machine shows that project: one project too many in a space is a smaller mistake than a conversation in the main space, where more keys look.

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

`--public-url https://board.example` is for a proxy that adds HTTPS. The board keeps listening on `127.0.0.1` and asks for the access key there too. It accepts that one `Host` and that one origin, only with `https`, and marks the cookie `Secure`, with a name that starts with `__Host-`: a browser takes such a cookie only from this very address, so another site under the same domain cannot put a session of its own there. The names of `--host` stop counting. The proxy has to pass on the `Host` it received. Never make it write another `Host`, such as `127.0.0.1:4747`: the check above compares the origin with the `Host`, so a made-up one either breaks every change or, with the origin removed as well, hides which site is asking.

## People

`--sign-in` puts an account in the place of the access key. How to set it up is in [server.md](server.md).

The guard finds out who is calling, and settles two things before any route runs: the spaces, as for a key, and whether a guest may use this route at all. The list of what a guest may do is short and is in one place, `guest_may`. A route that is not on it is closed to guests, so a new one starts closed. `tests/people.rs` has a table with every route, method and role, and fails when one is missing from it.

It also says which kind of person is writing. `Actor::You` settles what only the person settles: an owner, or the guest that the rules of the space name (`Access::called`). Everybody else who has an account is `Actor::Guest`, and `rules.rs` refuses them the same things as an agent there. Only an owner writes the list of people and the rules, so nobody becomes that person on their own. That is why the name from the account provider does not count.

It does this twice. The first time is before it waits for anything, so that a stranger holds no place. The second is when the body has arrived and there is a place to run in, because that can take seconds, and somebody may have been removed meanwhile. A change in the list of people looks once more inside the transaction that writes it. What a caller sends is read in places of their own, so a slow one only holds up themselves.

What a guest must not learn is that there are other spaces. The answer for one is the same as for a space that does not exist, and nothing that is counted, listed or marked as changed includes them. The rights are read from the database on each request, and again before each event of an open line, so a change made on the page or with `boardlings people` counts at once.

The sign-in:

- The board asks for a code, with PKCE, a `state` and a `nonce`. These wait in a cookie of the browser that started, with a mark that only this run of the board can make. The server keeps nothing for a sign-in that did not finish, so there is nothing to fill up.
- The id token has to be signed by a key that the provider publishes, with RS256, RS384, RS512, PS256 or ES256, and be from that provider, for this board alone, in date, with that `nonce`, and with an address that the provider says it verified. Anything else lets nobody in. The log says why, without the token.
- An email address can be given to somebody else, and the `sub` of a provider cannot. The first account that comes in with an address on the list is the only one from then on, until an owner unlinks it. The database has a digest of the provider and the `sub`, one for each provider.
- The address to come back to is made from `--public-url`. Nothing in a request can change where the browser goes.
- The provider is asked for the first time when somebody signs in. If it is down, the board starts, and whoever is inside stays inside.

Cards keep the id of the person who made them, of the one who changed them last, of the one who gave the proof and of the one who put them in the archive, in a column of their own, so that a version that does not know them does not drop them. That version leaves the others behind when it changes a card or its archive, and then they do not count any more. A comment and a line of the history have the id in a column too, and their `who` stays as versions 0.4.0 and 0.5.0 read it. An id never leaves the server: on the way out, `App::sign` puts `you` or a name in its place. A guest gets to know somebody who does not open their space only by the name on a card that they see. The name comes from the provider each time the person comes in. Some providers send the email address there, so `people::shown` is the only way to a stored name: whatever tells the address becomes its first word, and `clean_names` does the same to what was stored before, each time the folder is opened. Whoever leaves the list keeps the name on their cards, and is somebody new if they come back.

People choose that name, so it is never given out as it came. `List::known`, in `people.rs`, works out how each one is known: the role, which nobody chooses, and the beginning of the address in brackets when the name could be of somebody else, by the rules in `names.rs`. `App::sign` takes both from there, for the page, the API and MCP alike. `names::own` takes out of a name every sign that the board writes around it. The lookalikes come from the tables of Unicode (UTS 39), in the crate `unicode-security`. Those are never complete, so they only decide between names in Latin letters: a guest with any other letter in the name always gets the brackets, whatever it looks like. What a name looks like takes a while to work out, so it is kept, and the names are compared after the lock on `board.db` is free again, on a thread of their own (`App::names`): the ones that answer requests are few.

A page that is open does not keep an old name. Each line knows the names as they were, and when the list of people changes `App::renamed` compares those that are on the page of whoever is on the other side, and sends `reload`. For a guest these are the accounts in the cards, the comments and the history of their spaces (`Store::accounts`), so another name somewhere else is not even noticed. `list` changes with them too, for a page that was not listening.

The people and their sessions are in tables that version 0.2.0 does not read, so if you go back to it they are kept, and none of them can enter there.

## Doors

A door is the opposite of a key: it writes one kind of thing and reads nothing. The guard in `http.rs` hands its address to `door.rs` before it looks for a person or an agent, and no other route knows what the password of a door is. So a new route cannot let one in by mistake.

What the sender could learn from an answer is closed one by one. Every report that is well formed gets the same 202. The limit counts reports and not cards, or a 429 would tell which errors are new. It counts them before they are read, so one that is refused for what it says is not free. Refusals speak only of what was sent: never of the rules of the space, the cards or whether the board is full. And no answer leaves before 100 ms, which covers the difference between adding a card and adding to one. When the board is so busy that a write takes longer than that, the time is not evened out.

The text is cleaned before the transaction, so what was taken out never reaches the file, its events or the search. The digest of the fingerprint is in a table of its own, `door_cards`, beside the cards. Versions up to 0.4.0 do not know these tables and leave them alone: there the doors do not open, and their cards look like any other. Version 0.4.0 writes `more` again without the door it does not know, so a trigger in the file puts the door back: without it, nothing would say here that the text came from outside. The doors themselves are in `board.db`, apart from the keys, so that no earlier version takes the password of one for a key.

A report takes one of the places of the doors only once its body is here, and each door has turns of its own before that, so one that sends slowly holds up nobody else. The door is looked for again in the same transaction that writes: a door revoked meanwhile leaves nothing. For the main space that is the transaction of the card, in the same file. For another space, and for a board in memory, `board.db` stays locked until the card is written. The count of the hour goes by the digest of the password and not by the name of the door, so it ends with the door.

A trigger takes the events of a card away with it, because they repeat its text. A page that was away finds the hole and loads the board again. What an agent finished is told to the others by the name of the door, and not by the title, which nobody checked.

A report that adds to a card does not change its version, as with a comment, so it does not get in the way of somebody who is editing it.

## Data folder

| System | Folder |
|---|---|
| macOS | `~/Library/Application Support/Boardlings` |
| Linux | `$XDG_DATA_HOME/boardlings`, or `~/.local/share/boardlings` |
| Windows | `%LOCALAPPDATA%\Boardlings\data` |

`BOARDLINGS_DATA` changes it. On macOS and Linux the folder is created for its owner only. It holds `board.db`, a `space-<id>.db` for each other space, `t3-token.json` (mode 0600) while T3 Code is connected, and two small files that say a board is running. A second `boardlings` on the same folder opens the first one instead, or stops with an error when it asks for something the first one does not do, such as `--require-key`.

`boardlings demo` keeps everything in memory and cannot connect to anything. A door made there works until the program ends.

## Working on it

```sh
cargo test
cargo clippy --all-targets
BOARDLINGS_WEB=web cargo run     # debug builds read the page from the folder
```

The tests start real servers on free ports, including a made-up T3 Code. They never touch a real one.
