# T3 Code

Works with T3 Code. Not affiliated with or endorsed by T3 Code.

Boardlings uses the door T3 Code documents for [outside agents](https://github.com/pingdotgg/t3code/blob/main/docs/user/outside-agents.md): OAuth, then MCP. It does not read T3 Code's files, database or internal routes.

## What it reads

Three tools, and no other: `t3_thread_list` (every project, every 3 seconds), `t3_project_list` (for project names) and `t3_environment_links` (which other machines are linked). **It never reads the messages of a conversation.** From each conversation it keeps the title, status, dates, provider, model, project name, group name, links to the conversation and to its pull requests, and how many background tasks it has. The rest of the answer is thrown away.

## Connecting

1. If your `t3` program has the `mcp` command, Boardlings runs `t3 mcp url --json` and uses that address. Otherwise, or if nobody answers there, it tries `http://localhost:3773`. You can also paste [another address](#another-address). `BOARDLINGS_T3_ORIGIN` replaces both.
2. **Connect** opens the approval page of T3 Code.
3. If that browser has never used T3 Code, the page asks for a code. Create it in T3 Code, under Settings, Sharing & access, or with `t3 auth pairing create --scope orchestration:read`. Boardlings never creates it for you.
4. Right before you approve, check that **Read only** is still chosen. The choice can change after you type the code.
5. Boardlings asks for `orchestration:read` and nothing else. If the approval gives more, it refuses the access and gives it back at once. Connect again and check it before you approve. If T3 Code did not take the access back, the board says so: revoke it there, under Settings, Sharing & access.

If the browser blocks the new tab, the board shows a button that opens the approval page.

The sign-in uses PKCE (S256) and a `state` that works once, for ten minutes. T3 Code returns to `http://127.0.0.1`, on the port of the board, or to the address given with `--public-url`. Every address T3 Code announces (registration, approval, token, revocation and the tools) has to be at the same place where it was found: same scheme, same name, same port. No redirection is ever followed.

The token lives in `t3-token.json`, in the data folder, readable only by you. It is not in the API, in the events or in what the program prints. T3 Code gives it 30 days.

## What stays off the board

Some conversations are nobody else's business. You can keep them off the board, in three ways that add up:

- **A project**, of one machine.
- **How the title begins.** Capitals, accents and extra spaces make no difference.
- **Only what is going on**: a card only for what works, waits or asks for something. What stopped or was settled stays out, also of the **Resting** drawer.

A conversation that is left out gets no card, in any space. Boardlings takes it out of each reading before anything is written, so nothing of it goes to the files, to the events, to the log, to a copy, to an agent with a key or to a guest. Only an owner sees how many there are now, and not which ones. One that was on the board and starts to be left out goes with everything kept about it, and the file of each space is written again without it.

It is off until you ask for it, and it can be there **before you connect**, so it holds from the first reading. On the board it is under **T3 Code**, for owners. In a terminal, with the board running or not:

```sh
boardlings t3 leave-out --title "[private]"     # once for each beginning
boardlings t3 leave-out --only-live on          # or off
boardlings t3 leave-out --project <id>          # once for each project
boardlings t3 leave-out                         # says what there is
```

What you give is added to what there was. `--title none` and `--project none` take away all there were, and can go in the same command as the new ones. A board that is running follows the change within a second or so, and what comes back in comes with the next reading.

- `--project` takes the id of the project in T3 Code, not its name. A project of a linked machine also takes `--machine` and the id of that machine, the one T3 Code calls `environmentId`. On the board you choose by name.
- While Boardlings does not know which machine it is connected to, a project without `--machine` stays out on every machine that has one with that id.
- Titles change. A conversation that gets another title is judged again in the next reading, by the new one. One that has no title yet shows as "Untitled" until T3 Code gives it one: if that matters, leave out its project.
- Disconnecting and connecting again keeps the choice. So does a [copy](server.md#4-a-copy-in-a-safe-place): the rule goes in it, with the beginnings of titles as you wrote them.
- A copy made before, and anything outside the data folder, still has what it had.

## Which space a conversation is in

If your board has [more than one space](../README.md#more-than-one-space), a conversation goes to the space you chose for its project, on the board. In a terminal you can also choose by how the title begins, or by the group the conversation has in T3 Code:

```sh
boardlings t3 route --title "[garden]" --space garden   # once for each beginning
boardlings t3 route --group "Garden" --space garden     # once for each group
boardlings t3 route                                     # says what there is
```

The first of these that fits decides:

1. What stays off the board stays off it.
2. How the title begins. If two beginnings fit, the longest one wins.
3. The group.
4. The project.
5. Otherwise, the main space.

Capitals, accents and extra spaces make no difference, in titles and in groups. What you give is added to what there was, and the same beginning or group with another `--space` moves it. `--title none` and `--group none` take away all there were, and can go in the same command as new ones.

- It works with the board running or not, and also before you connect. The conversations that are already on the board move at once, and the file of the space they left is written again without them.
- One that gets another title or another group moves with the next reading. Only the space the rule says ever gets it, so the title is never written in another one on the way.
- A machine that does not answer keeps its conversations where they are, until you change the rule.
- T3 Code tells the groups only while **Thread groups** is on there, under Settings, Labs. If no conversation of a machine comes with a group, each one keeps the group it last had, also after a restart, and stays in its space. A conversation that is new meanwhile, that has no card on the board when Boardlings starts, or that comes back after you connect again, goes with its project, or to the main space, until T3 Code tells the groups again. Where that would show something to the wrong people, use a title or a project. It also means that a conversation that leaves the last group there was stays where it is until another one has a group.
- A rule holds the name of a group. If you rename the group in T3 Code, its conversations go with their project, or to the main space, until you give the new name to `route`. You can give it before you rename.
- The name of the group is kept with the card, for the rule. Nobody sees it: neither the pages, nor an agent with a key.
- If you delete a space, the rules that point to it go with it.

## Another address

Paste the address T3 Code shows under Settings, Sharing & access, with or without `/mcp` at the end:

- `https://`, at any name. Use it for a T3 Code on another computer.
- `http://`, only for `localhost`, `127.0.0.1` and `[::1]`. To another computer the access would travel unprotected, so it is refused.

Over https, the certificate says who is on the other side. It has to be in date, made for that name, and trusted by the system Boardlings runs on. There is no option to skip that. A certificate authority of your own works once the system trusts it, or with its file in `SSL_CERT_FILE`. The list of trusted certificates is read once, so after adding one start Boardlings again.

Boardlings holds one connection. To change the address of a connected board, it first looks at the new address, without the token. Only if T3 Code answers there does it give back the old access, take its conversations off the board and wait for your approval at the new address. The old token never goes to the new address. If the old T3 Code does not answer, the board says that the access has to be removed there. Only the person at the board can do this, never an agent with a key, and a key does not learn an https address.

## Several machines

T3 Code can be linked to other machines. Boardlings asks it which ones, every 15 seconds, and reads their conversations through that same connection. It never talks to them directly. There is nothing to set up, and read access is enough. A T3 Code from before this existed works as always, with its own machine only.

- With more than one machine, cards and agents say where they are, and the search finds them by that name. The names come from T3 Code. It does not name its own machine, so the board calls it "This computer", or by its address.
- Under **T3 Code**, on the board, are the machines, how each one is, and which space each of its projects goes to. Ids may repeat between machines: a project is always the project of one machine. A new project goes to the main space.
- **A machine that stops answering** holds up nobody. After two silences its cards stay, marked with the time of the last contact. They do not count as working nor as needing you. When it answers again they go on. The same happens when its link expires: approve it again in T3 Code.
- **A machine you unlink** in T3 Code takes its cards along. Not being able to read the list of machines is not that: everything stays.
- **When the list does not come** right after an approval, the conversations of the connected machine are read all the same. Those of a project that has a chosen space wait for the list: it says whose choice that is.
- Limits: 16 machines, and for each one 500 conversations, 8 MB and 30 seconds a reading. Each machine is read every 15 seconds, or less often when it is slow or does not answer, up to a minute apart.

If you connect Boardlings to the T3 Code of another one of these machines, the choices of spaces stay with the machine they belong to.

## Boardlings on a server of yours

The board can run on a server, with you on another computer. Put a proxy with HTTPS in front of it and start it with that address, as the [README](../README.md) shows:

```sh
boardlings --public-url https://board.example.com
```

The approval of T3 Code then comes back to `https://board.example.com/t3/callback`. That address comes only from `--public-url`, never from a header of a request. On such a server there is no T3 Code to find, so paste the https address of yours. A T3 Code that only listens on your own computer is out of reach of the server.

Without `--public-url` the approval comes back to `127.0.0.1`, so it has to be finished in a browser on the computer where Boardlings runs. The board says so.

## Who is on the other side

This is for `http` addresses, on this computer. Over https, the certificate does this work.

Any program can take the port of T3 Code while it is closed, and the token would go to that program. So, before it sends anything, Boardlings checks that the program holding the other end of that very connection runs as **your own user**, and it keeps the connection open while it reads. Who listens at the port is not enough: T3 Code may have opened after somebody else took the connection. If it is another user, or nothing is proven in about a second, nothing is sent. A connected board becomes `lost`, and its message says which of the two it was.

- **Linux**: it reads the owner of the connection in `/proc/net/tcp` and `/proc/net/tcp6`. On a system without `/proc/net/tcp`, such as some containers, there is no check, and Boardlings goes on. If you share such a computer, disconnect T3 Code when you do not use it.
- **macOS**: it asks `lsof`, which comes with the system. It only shows your own programs, so another user looks the same as a T3 Code too busy to take the connection, and the message says it could be either.
- **Windows**: there is no check, and Boardlings goes on. On a Windows computer that you share, disconnect T3 Code when you do not use it.

A T3 Code that runs as another user, even the administrator, is refused as well. The check does not tell your own programs apart: one of them could read the token file anyway.

## From conversation to card

| Conversation | Card |
|---|---|
| Running, starting or queued | **Working**, with a character on it |
| Waits for your answer | **Needs you**, reason `input` |
| Last run failed, not settled | **Needs you**, reason `failed` |
| Waits on background work or on its subagents | **Waiting**, reason `background` |
| Settled in the last 24 hours | **Done** |
| Stopped and not settled, or snoozed | In the **Resting** drawer, for as long as nobody settles or archives it |
| Settled before that, or archived | Not on the board |

A snoozed conversation rests even if it had a question or a failure: it was put off with that in sight. It only comes out when it runs again or when the snooze ends. What rests on a machine without contact stays in the drawer too.

A subagent never gets a card: it counts on the card of the conversation that started it. If that one is archived or not in the list, the subagent shows nowhere. T3 Code says what a conversation is to the one it came from: a `subagent` is one, and so is a conversation that has a parent without saying how. A `fork` is not: a person opened it and goes on with it, so it gets its own card.

A link that is not `http` or `https` is dropped.

The fields of the answer are not a promise from T3 Code, so each one is read on its own: a missing or new field does not break the rest. If an older version refuses the filters Boardlings sends, it asks again without them.

Agents with a Boardlings key do not see these cards, unless the key was made with `--with-t3`.

## With more than one space

Every project goes to the main space until you choose another one, on the board, under **T3 Code**. The choice takes the conversations it already has along, and the old space keeps nothing about them. A subagent stays with the conversation that started it. Boardlings keeps only the ids of the project and of its machine, and keeps them after you disconnect, so that connecting again does not put a project back in the main space.

## When something goes wrong

| State | Meaning |
|---|---|
| `not_found` | Nobody answered. Boardlings looks again every 30 seconds |
| `lost` | T3 Code stopped answering twice in a row, it was not proven in time that it runs as your user, another user of this computer answers in its place, or the certificate of its address is not good. The cards stay and the characters stop. Retries go from 6 seconds up to a minute apart, or 12 seconds when nobody is at the port on this computer, and **Look again** tries at once |
| `expired` | T3 Code ended the access. Boardlings asks it to revoke the token, in case it was still good, then deletes the token and the cards; connect again |

A T3 Code with many conversations takes longer to read, so it is read less often: reading never takes more than a tenth of the time. At most 2,000 conversations are read, newest first. The time to check who is on the other side does not count.

## Going back to version 0.5.0 or earlier

Going back loses no card and not the choice of what stays off the board. But those versions **do not know that choice**. They still leave out the projects, and they show and store the conversations left out by their titles, the ones that are not going on, and the subagents whose conversation is not in the list. When you come back, the ones left out go before the board opens, and those subagents go with the first reading of their machine. If it matters, disconnect before you go back.

No version up to 0.6.0 knows `boardlings t3 route`. There, a conversation goes with its project or to the main space. If you change what stays off the board there, the beginnings of titles and the groups you gave to `route` are lost, and you have to give them again.

## Going back to version 0.2.0

It works. That version knows one machine, the one on its own computer: it shows the same cards in the same spaces, and the cards of the other machines leave until you come back. What you chose for their projects stays, and version 0.2.0 does not use it. It cannot use a connection to an https address, and forgets it without giving the access back: disconnect before you go back.

## Disconnecting

**Disconnect** on the board, or `boardlings disconnect`, deletes the token, the cards and the events that came from T3 Code, and asks T3 Code to revoke the access. If T3 Code is closed, revoke it there later, under Settings, Sharing & access.
