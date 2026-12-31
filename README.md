# Boardlings

[Português](README.pt-BR.md)

**A living board for your coding agents.** Every conversation running in [T3 Code](https://github.com/pingdotgg/t3code) becomes a card, with a small character working on it. You see at a glance who is working, who is waiting and who needs you.

![The board in motion, with invented agents: characters carry their cards from column to column, and one waits for an answer](docs/media/demo-en.webp)

[Download the video](https://github.com/marcelomar21/boardlings/raw/main/docs/media/demo-en.mp4) (MP4, 20 seconds, no sound).

It runs on your computer. No account, no cloud, no telemetry.

> Works with T3 Code. Not affiliated with or endorsed by T3 Code.

## Install

**macOS and Linux**

```sh
curl -fsSL https://github.com/marcelomar21/boardlings/releases/latest/download/install.sh | sh
```

**Windows** (PowerShell)

```powershell
irm https://github.com/marcelomar21/boardlings/releases/latest/download/install.ps1 | iex
```

It downloads one program, checks its SHA-256, installs it in your user folder and opens the board with an example. You need neither Rust nor administrator rights. Want to read the script first? Open the address in the browser.

**Start empty** takes the example away. Ctrl+C stops the board. To run it again, open a new terminal and type `boardlings`, or `boardlings --no-open` to leave the browser alone. To update, install again: your cards stay.

## Connect T3 Code

1. Open T3 Code.
2. On the board, choose **Connect T3 Code**, and again in the panel that opens.
3. T3 Code opens its approval page. Right before you approve, check that **Read only** is still chosen: after you type a code, the choice can change.

Your conversations replace the example in a few seconds. If T3 Code asks for a code, create one in T3 Code under **Settings, Sharing & access**. If the approval gives more than Read only, Boardlings refuses it and gives it back: connect again.

If you linked other machines in T3 Code, their agents show up too, each card with the name of its machine. A machine that stops answering keeps its cards, marked with the time of the last contact.

T3 Code on another computer? In the panel, paste the `https://` address it shows under **Settings, Sharing & access**. Plain `http://` only works on the computer of the board.

Some conversations are not for the board? Under **T3 Code**, or with `boardlings t3 leave-out`, choose what stays off it, also before you connect: by project, by how the title begins, or everything that is not going on. Nothing of them is stored. See [what stays off the board](docs/t3-code.md#what-stays-off-the-board).

To disconnect, choose **Disconnect** on the board or run `boardlings disconnect`. This deletes the access and the cards that came from T3 Code. You can also revoke it in T3 Code, in the same settings page.

## Use it without T3 Code

Add your own cards on the board. Any agent that speaks MCP can move cards too:

```sh
boardlings key new my-agent
```

Point the agent to `http://127.0.0.1:4747/mcp`, with the key in the header `Authorization: Bearer <key>`. If port 4747 is taken, the board uses the next free one: `boardlings status` shows it. The agent sees and changes the cards of the board, but not the ones from T3 Code: for that, create the key with `--with-t3`. The details are in [docs/api.md](docs/api.md).

## The board

Four columns, from left to right:

| Column | What is there |
|---|---|
| **To do** | What nobody started. What needs you is at the top, with a red mark |
| **Working** | What an agent is on, with its character, the step it is at and, when the agent says it, how far it is. An agent that stopped to ask you something stays here, in red |
| **Ready** | What is finished and waits for you to look, with what came out of it in a few words |
| **Shipped** | What you approved, the last one first. **Archive** is here |

**Approve** on a card of **Ready** sends it to **Shipped**. **Approve 4**, at the top of the column, sends all of them at once, and **Undo** brings them back. Dragging a card from **Ready** to **Shipped** approves it too. Nothing gets into **Ready** by hand: only finished work lands there.

On the left, four numbers: shipped today, agents at work, cards to approve, and what needs you. The last one is a button: it leaves on the board only what needs you. Below, the **Crew**: each agent with a ring that fills as the work goes, or that is dotted when nobody knows how far it is. Up to six agents, each one says what it is doing. With more, point at one, or reach it with the keyboard, to read it. Whoever is out on a card leaves a shadow in its place. Then **Last 24 hours**: what was shipped in each hour, as bars, and how many agents were at work, as a line.

On a phone one column shows at a time, with the four of them at the bottom.

## Work for an agent

A new card asks who it is for. **For me** is a reminder. **For an agent** also asks what to deliver, and shows an example. If something is missing, the card stays as a draft at the top of **To do**, marked **Needs you**, and nothing you wrote is lost. When it is complete it joins the rest of **To do**, and an agent can take it: tell yours to use `queue_take`. Two agents never get the same card.

A card can also have a due date, a next step, who it is waiting for, who is in charge and tags. They show only when you fill them in.

Open a card to talk about it with your agents, and to see its history: what changed, who changed it and when. In the **Shipped** column, **Archive** keeps what is finished out of the way. You can search it and bring cards back, and nothing goes there by itself.

The button with the sliders, at the top, opens **Space settings**: what a card for an agent has to say, which cards only you can settle, which tags do not show on a closed card, and whether finishing a card takes proof, a link or a sentence. The same on the command line:

```sh
boardlings space set main --ask context --ask deliver --ask "Budget: Up to 200"
boardlings space set main --owner Ana --person-tag needs-ana
boardlings space set main --proof on
boardlings space set main --hide-tag 'size-*' --hide-tag draft
```

With the second one, a card tagged `needs-ana` and with Ana in charge is marked **Needs you**, and stays out of the queue. An agent cannot start it, finish it or take the tag off. To pass it on, open it and choose **To do** as its column.

With the last one, a closed card does not show `draft` nor the tags that begin with `size-`. They stay in the open card, in the archive and in the search. Keep the quotes, or your terminal reads the `*`. `--hide-tag none` shows them all again. A closed card has room for two tags, and `+3` says how many more there are.

What needs you starts with what is late or due today. Then come the next due dates, what only you can settle, and the rest. An agent that stopped to wait for your answer stays in **Working**, right below the ones at work. The card you are using stays where it is until you leave it.

## Errors from your programs

Let a program that watches for errors leave them on the board as cards. It uses a door: a password that creates error cards and does nothing else. It cannot read the board.

```sh
boardlings door new shop        # prints the password, once
curl http://127.0.0.1:4747/door/errors \
  -H "Authorization: Bearer $DOOR_PASSWORD" \
  -H "Content-Type: application/json" \
  -d '{"fingerprint": "checkout/timeout", "title": "Checkout: the payment took too long"}'
```

The same error again adds to its card instead of making another. Keys, passwords, e-mails, phones and document numbers are taken out before anything is stored. You can also make doors in **Space settings**. [How doors work](docs/doors.md).

## More than one space

Keep home and work apart: each space is a board of its own, with its own cards, agents and file.

```sh
boardlings space new "Studio"                # prints the id: studio
boardlings key new my-agent --space studio   # this agent opens only that space
boardlings space list
boardlings space rename studio "Print shop"
boardlings space delete studio               # asks first; the cards and keys go too
```

With two or more, the top of the board shows them, with how many cards need you in each. **Everything** puts them together, for you only: an agent never sees another space, nor that it exists. The cards you already had are in the main space. Under **T3 Code** you choose where each project goes; the others go to the main one.

## Privacy

- The board listens only on `127.0.0.1`, so other computers cannot reach it. Other accounts of this same computer can: if you share it, stop the board and start it with `boardlings --require-key`.
- From T3 Code it reads the title, status, dates, project, model and pull request links of each conversation. **It never reads your messages.** See [docs/t3-code.md](docs/t3-code.md).
- It uses three tools of T3 Code, to list conversations, projects and linked machines. It asks for read access only, and refuses anything more.
- The access key stays in a file only you can read.
- **Boardlings sends nothing out**: no telemetry and no update check. Only with `--sign-in`, on a server, does it also ask the account provider you chose who is entering. An agent you give a key to can read the board, and what it reads goes wherever that agent sends it.

## On your own server

`boardlings --host <address>` also listens on that address and asks for an access key, shown once. The connection is plain HTTP: use it only on a network you trust.

To reach it from outside, put a proxy with HTTPS on the same computer and tell Boardlings its address:

```sh
boardlings --public-url https://board.example.com
```

It keeps listening only on `127.0.0.1`, asks for the access key and accepts only that address. The proxy has to pass on the `Host` it received, and must not hold back `/api/live`, which stays open. **Never make the proxy rewrite `Host` or remove `Origin` to get past a 403**: that hides which site is asking, and it is what keeps other sites out.

With `--sign-in`, people enter with their own account, from any OpenID Connect provider, and each guest opens only the spaces you chose. [docs/server.md](docs/server.md) has the whole way: the proxy, the accounts, the people and the copies.

## Copies

```sh
boardlings backup /backup      # copies every space to a new folder there, even with the board open
boardlings restore /backup/boardlings-20270115-031500
```

The copy is checked before the command says that it is done. It has no session, no T3 Code token and no secret. `restore` only works where there is no board yet.

## "Unidentified developer"

The programs are not signed. The commands above normally install without a warning. If you download the file in the browser, macOS or Windows may block it. On macOS, allow it in **System Settings, Privacy & Security**. On Windows, choose **More info**, then **Run anyway**. Do this only if the file came from this page.

Signing costs money: [99 USD a year](https://developer.apple.com/programs/) at Apple. At Microsoft it is [about 10 USD a month](https://azure.microsoft.com/en-us/products/artifact-signing), and individuals can sign up only from some countries.

## Remove

Stop Boardlings first, then choose one:

```sh
boardlings uninstall          # keeps your cards
boardlings uninstall --purge  # deletes your cards too
```

Version 0.1.0 does not know spaces: if you go back to it, its `--purge` leaves the `space-*.db` files in the folder it shows. Delete them yourself.

Both delete the program and the lines the installer added to your shell file. On Windows, `%LOCALAPPDATA%\Boardlings\bin` stays in your PATH: remove it in the environment variables of your account.

## Get help

Start with `boardlings status`, in another terminal. With the board open and T3 Code not connected yet, it starts with:

```text
Board: running at http://127.0.0.1:4747
T3 Code: not connected
```

- **`Board: not running`**: type `boardlings` and leave that terminal open.
- **"T3 Code was not found"**, on the board: open T3 Code on this same computer and choose **Look again**. If it runs somewhere else, paste its address there.
- **T3 Code asks for a code**: create one in T3 Code, under **Settings, Sharing & access**, and type it on the T3 Code page. Boardlings never asks for it.
- **The terminal does not find `boardlings`**: right after installing, open a new terminal. If it still fails, run `~/.local/bin/boardlings`, or `& "$env:LOCALAPPDATA\Boardlings\bin\boardlings.exe"` in PowerShell.

Still stuck? [Open an issue](https://github.com/marcelomar21/boardlings/issues/new/choose) with your system, the version (`boardlings --version`) and what you saw. Hide names, addresses and keys first.

## Contribute

Ideas, bugs and pull requests are welcome: start with [CONTRIBUTING.md](CONTRIBUTING.md). New here? Pick a [good first issue](https://github.com/marcelomar21/boardlings/issues?q=is%3Aissue+is%3Aopen+label%3A%22good+first+issue%22). Found a security problem? See [SECURITY.md](SECURITY.md).

[MIT license](LICENSE).
