# T3 Code

Works with T3 Code. Not affiliated with or endorsed by T3 Code.

Boardlings uses the door T3 Code documents for [outside agents](https://github.com/pingdotgg/t3code/blob/main/docs/user/outside-agents.md): OAuth, then MCP. It does not read T3 Code's files, database or internal routes.

## What it reads

Two tools, and no other: `t3_thread_list` (every project, every 3 seconds) and `t3_project_list` (for project names). **It never reads the messages of a conversation.** From each conversation it keeps the title, status, dates, provider, model, project name, links to the conversation and to its pull requests, and how many background tasks it has. The rest of the answer is thrown away.

## Connecting

1. If your `t3` program has the `mcp` command, Boardlings runs `t3 mcp url --json` and uses that address. Otherwise, or if nobody answers there, it tries `http://localhost:3773`. You can also type an address; only addresses on this computer are accepted. `BOARDLINGS_T3_ORIGIN` replaces both.
2. **Connect** opens the approval page of T3 Code.
3. If that browser has never used T3 Code, the page asks for a code. Create it in T3 Code, under Settings, Sharing & access, or with `t3 auth pairing create --scope orchestration:read`. Boardlings never creates it for you.
4. Right before you approve, check that **Read only** is still chosen. The choice can change after you type the code.
5. Boardlings asks for `orchestration:read` and nothing else. If the approval gives more, it refuses the access and gives it back at once. Connect again and check it before you approve. If T3 Code did not take the access back, the board says so: revoke it there, under Settings, Sharing & access.

If the browser blocks the new tab, the board shows a button that opens the approval page.

The sign-in uses PKCE (S256) and a `state` that works once, for ten minutes. T3 Code can only return to `http://127.0.0.1`, on the port of the board. Every address T3 Code announces has to be at the same place where it was found.

The token lives in `t3-token.json`, in the data folder, readable only by you. It is not in the API, in the events or in what the program prints. T3 Code gives it 30 days.

## Who is on the other side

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

A snoozed conversation rests even if it had a question or a failure: it was put off with that in sight. It only comes out when it runs again or when the snooze ends.

A subagent does not get a card: it counts on the card of the conversation that started it. A link that is not `http` or `https` is dropped.

The fields of the answer are not a promise from T3 Code, so each one is read on its own: a missing or new field does not break the rest. If an older version refuses the filters Boardlings sends, it asks again without them.

Agents with a Boardlings key do not see these cards, unless the key was made with `--with-t3`.

## With more than one space

Every project goes to the main space until you choose another one, on the board, under **T3 Code**. The choice takes the conversations it already has along, and the old space keeps nothing about them. A subagent stays with the conversation that started it. Boardlings keeps only the id of the project, and keeps it after you disconnect, so that connecting again does not put a project back in the main space.

## When something goes wrong

| State | Meaning |
|---|---|
| `not_found` | Nobody answered. Boardlings looks again every 30 seconds |
| `lost` | T3 Code stopped answering twice in a row, it was not proven in time that it runs as your user, or another user of this computer answers in its place. The cards stay and the characters stop. Retries go from 6 seconds up to a minute apart, and **Look again** tries at once |
| `expired` | T3 Code ended the access. Boardlings asks it to revoke the token, in case it was still good, then deletes the token and the cards; connect again |

A T3 Code with many conversations takes longer to read, so it is read less often: reading never takes more than a tenth of the time. At most 2,000 conversations are read, newest first.

## Disconnecting

**Disconnect** on the board, or `boardlings disconnect`, deletes the token, the cards and the events that came from T3 Code, and asks T3 Code to revoke the access. If T3 Code is closed, revoke it there later, under Settings, Sharing & access.
