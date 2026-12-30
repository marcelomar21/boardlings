# T3 Code

Works with T3 Code. Not affiliated with or endorsed by T3 Code.

Boardlings uses the door T3 Code documents for [outside agents](https://github.com/pingdotgg/t3code/blob/main/docs/user/outside-agents.md): OAuth, then MCP. It does not read T3 Code's files, database or internal routes.

## What it reads

Three tools, and no other: `t3_thread_list` (every project, every 3 seconds), `t3_project_list` (for project names) and `t3_environment_links` (which other machines are linked). **It never reads the messages of a conversation.** From each conversation it keeps the title, status, dates, provider, model, project name, links to the conversation and to its pull requests, and how many background tasks it has. The rest of the answer is thrown away.

## Connecting

1. If your `t3` program has the `mcp` command, Boardlings runs `t3 mcp url --json` and uses that address. Otherwise, or if nobody answers there, it tries `http://localhost:3773`. You can also paste [another address](#another-address). `BOARDLINGS_T3_ORIGIN` replaces both.
2. **Connect** opens the approval page of T3 Code.
3. If that browser has never used T3 Code, the page asks for a code. Create it in T3 Code, under Settings, Sharing & access, or with `t3 auth pairing create --scope orchestration:read`. Boardlings never creates it for you.
4. Right before you approve, check that **Read only** is still chosen. The choice can change after you type the code.
5. Boardlings asks for `orchestration:read` and nothing else. If the approval gives more, it refuses the access and gives it back at once. Connect again and check it before you approve. If T3 Code did not take the access back, the board says so: revoke it there, under Settings, Sharing & access.

If the browser blocks the new tab, the board shows a button that opens the approval page.

The sign-in uses PKCE (S256) and a `state` that works once, for ten minutes. T3 Code returns to `http://127.0.0.1`, on the port of the board, or to the address given with `--public-url`. Every address T3 Code announces (registration, approval, token, revocation and the tools) has to be at the same place where it was found: same scheme, same name, same port. No redirection is ever followed.

The token lives in `t3-token.json`, in the data folder, readable only by you. It is not in the API, in the events or in what the program prints. T3 Code gives it 30 days.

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
| Completed or settled in the last 24 hours | **Done** |
| Anything else, or archived | Not on the board |

A subagent does not get a card: it counts on the card of the conversation that started it. A link that is not `http` or `https` is dropped.

The fields of the answer are not a promise from T3 Code, so each one is read on its own: a missing or new field does not break the rest. If an older version refuses the filters Boardlings sends, it asks again without them.

Agents with a Boardlings key do not see these cards, unless the key was made with `--with-t3`.

## With more than one space

Every project goes to the main space until you choose another one, on the board, under **T3 Code**. The choice takes the conversations it already has along, and the old space keeps nothing about them. A subagent stays with the conversation that started it. Boardlings keeps only the ids of the project and of its machine, and keeps them after you disconnect, so that connecting again does not put a project back in the main space.

## Areas and names

Under **T3 Code**, a project can also go to an area of its space. All its conversations say that area, the new ones too.

In **Space settings**, **Agents with a name** gives a conversation a name, a role and a piece. Write its title or its id. With the title, the agent is the same when you start again in a new conversation with that title, and it stays on the board, idle, when there is none.

## When something goes wrong

| State | Meaning |
|---|---|
| `not_found` | Nobody answered. Boardlings looks again every 30 seconds |
| `lost` | T3 Code stopped answering twice in a row, it was not proven in time that it runs as your user, another user of this computer answers in its place, or the certificate of its address is not good. The cards stay and the characters stop. Retries go from 6 seconds up to a minute apart, or 12 seconds when nobody is at the port on this computer, and **Look again** tries at once |
| `expired` | T3 Code ended the access. Boardlings asks it to revoke the token, in case it was still good, then deletes the token and the cards; connect again |

A T3 Code with many conversations takes longer to read, so it is read less often: reading never takes more than a tenth of the time. At most 2,000 conversations are read, newest first. The time to check who is on the other side does not count.

## Going back to version 0.2.0

It works. That version knows one machine, the one on its own computer: it shows the same cards in the same spaces, and the cards of the other machines leave until you come back. What you chose for their projects stays, and version 0.2.0 does not use it. It cannot use a connection to an https address, and forgets it without giving the access back: disconnect before you go back.

## Disconnecting

**Disconnect** on the board, or `boardlings disconnect`, deletes the token, the cards and the events that came from T3 Code, and asks T3 Code to revoke the access. If T3 Code is closed, revoke it there later, under Settings, Sharing & access.
