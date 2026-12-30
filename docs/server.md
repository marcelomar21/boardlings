# On your own server

How to keep a board on a server of yours, reach it through https, let people enter with their account, and copy it to a safe place. Nothing here is needed on your own computer: there, `boardlings` is enough.

The examples use `board.example.com`, a Linux server with systemd, and nginx as the proxy. Any other proxy that does the same will do.

## 1. A user and a folder for the board

```sh
sudo useradd --system --home-dir /var/lib/boardlings --create-home boardlings
sudo chmod 700 /var/lib/boardlings
```

Put the program in `/usr/local/bin/boardlings`. Every command below has to run as this user and with this folder, or it will look at another board:

```sh
sudo -u boardlings BOARDLINGS_DATA=/var/lib/boardlings boardlings status
```

## 2. The https proxy

The board listens only on `127.0.0.1`, over plain http. The proxy runs on the same server, has the certificate, and is the only thing open to the outside. It has to:

- pass on the `Host` it received, unchanged, and leave `Origin` alone. The board checks both on every request. A 403 `bad_host` or `bad_origin` means that the proxy changed one of them: fix it there, and never write a made-up one;
- read the whole request before it passes it on, and give up on one that takes too long. Then a slow visitor waits there, and not on the board;
- not hold back `/api/live`, a line that stays open and sends a little at a time;
- open a new connection for each request, or close idle ones in less than 5 seconds, as the board does.

```nginx
limit_req_zone $binary_remote_addr zone=entry:1m rate=60r/m;

server {
    listen 443 ssl;
    server_name board.example.com;
    ssl_certificate     /etc/ssl/board/fullchain.pem;
    ssl_certificate_key /etc/ssl/board/privkey.pem;
    # From the first visit on, browsers only come here through https.
    add_header Strict-Transport-Security "max-age=31536000" always;
    # The board takes up to 64 kB.
    client_max_body_size 64k;
    client_body_timeout 10s;
    proxy_request_buffering on;

    location / {
        proxy_pass http://127.0.0.1:4747;
        proxy_set_header Host $http_host;
        proxy_buffering off;
        proxy_read_timeout 1h;
    }
    # Slows down whoever keeps knocking. The board has limits of its own, but only the proxy knows who is asking.
    location ~ ^/(enter|signin|signin/back)$ {
        limit_req zone=entry burst=40 nodelay;
        limit_req_status 429;
        proxy_pass http://127.0.0.1:4747;
        proxy_set_header Host $http_host;
    }
}
```

`Strict-Transport-Security` holds for a year in every browser that came by, so send it once https works. Without it, the first visit typed without `https://` goes in the open. Do not add `includeSubDomains` unless every name under this one has https too.

The board does not read `X-Forwarded-Host` or any header like it. Its address is the one you give with `--public-url`, always.

## 3. Entering with an account

Without this step the board asks for one access key, the same for everybody. With it, each person enters with their own account, and opens only what you chose.

It works with any provider of **OpenID Connect** that has a discovery document and gives a verified email address. Register the board there as a web application, with this address to come back to:

```text
https://board.example.com/signin/back
```

The provider gives you an id and a secret. The secret never goes on the command line, where other users of the server can read it. Put it in a file that only the board can read:

```sh
sudo install -d -m 755 /etc/boardlings
sudo install -m 600 -o boardlings /dev/null /etc/boardlings/client-secret
sudoedit /etc/boardlings/client-secret
```

The board says so when it starts, if other users can read that file. The variable `BOARDLINGS_CLIENT_SECRET` also works. The board keeps the secret in memory only: it is not written in the database, nor shown on the page.

**With Google**, for example: in the Google Cloud console, create an OAuth client of the type *Web application* with that redirect address. The provider is `https://accounts.google.com`.

### The service

```ini
# /etc/systemd/system/boardlings.service
[Unit]
Description=Boardlings
After=network-online.target
Wants=network-online.target

[Service]
User=boardlings
Environment=BOARDLINGS_DATA=/var/lib/boardlings
ExecStart=/usr/local/bin/boardlings --no-open --port 4747 \
  --public-url https://board.example.com \
  --sign-in https://accounts.google.com \
  --client-id the-id-they-gave-you \
  --client-secret-file /etc/boardlings/client-secret
Restart=on-failure
NoNewPrivileges=yes
ProtectSystem=strict
ProtectHome=yes
PrivateTmp=yes
ReadWritePaths=/var/lib/boardlings

[Install]
WantedBy=multi-user.target
```

```sh
sudo systemctl daemon-reload
sudo systemctl enable --now boardlings
```

### The people

Nobody enters until they are on the list, whatever the provider says. The first owner is added on the server:

```sh
sudo -u boardlings BOARDLINGS_DATA=/var/lib/boardlings boardlings people owner ana@example.com
```

After that, an owner changes the list on the board, under **People**, at the bottom of the page. The same can be done on the server, while the board runs:

```sh
boardlings people add bo@example.com --space studio          # a guest, who opens only this space
boardlings people add cy@example.com --space studio,garden --with-t3
boardlings people list
boardlings people remove bo@example.com                      # and closes what they have open
boardlings people release bo@example.com                     # they have a new account with the same address
```

| | Owner | Guest |
|---|---|---|
| Cards | Of every space, and all together | Of their spaces: reads, creates, changes, comments, puts away and deletes |
| Cards that only one person settles | Yes | Only when the settings of the space have their name |
| The settings of a space, putting away everything done | Yes | No |
| The other spaces | Yes | Does not know that there are any |
| Cards of T3 Code | Yes | Only when an owner allows it, and only in their spaces |
| T3 Code connection, people, example | Yes | No |

The agent keys are made and ended on the server, so nobody sees them on the page.

A [door for errors](doors.md) is of the owners: only they list, make, change and revoke one, and only they are told what it left out. A guest sees the cards that came through it, with its name. The program needs no account: the password of the door goes on opening `/door/errors`, and nothing else. A door does not end when the owner who made it leaves the list, so revoke those too.

Good to know:

- In the settings of a space, **Your name** can be a guest: write what comes before the `@` of their address, as `Ana Souza` for `ana.souza@example.com`. The whole address works too, but everybody who opens the space reads what is written there. Then that guest settles the cards that wait for this person, and other guests only comment on them. **People** says so next to each guest who has the name of a space: look there when you invite somebody.
- A guest and an agent hear that something happened, and not what: the board numbers every event of a space, also of the cards of T3 Code that they do not see, and the number goes up for everybody. See `seq` in [the API](api.md).
- A session lasts seven days on each device. **Sign out** ends that one, and **Sign out of all devices** ends all of that person.
- Closing an account at the provider does not end a session that is already here. Remove the person from the list too.
- The list knows people by email address, and keeps the first account that comes in with each one. If your provider gives an old address to somebody new, they do not get in. When it is the same person with a new account, unlink the old one: **Unlink account** under **People**, or `boardlings people release`. Each provider has accounts of its own, so after a change of provider the first one to come in counts again.
- Each card says who made it, who changed it, who gave the proof and who put it away, and so do its comments and its history, by the name of their account. The others on the board read that name, and only the owners see the addresses. When the account has no name, or has the address in its place, the others read the first word of the address: `ana` for `ana.souza@example.com`.
- **A name is not a proof.** At most providers people write their own, so a guest can take the name of an owner. The word after the name is from the board: *Owner*, *Guest* or *No longer here*. And when a name could be of somebody else, what comes before the `@` of the address of that person goes after it, in brackets: *Ana Souza (bo.lima) · Guest*. Everybody who reads the card sees that part of the address, and never the rest. A guest whose name is not in the Latin alphabet always has it. When a guest copies the name of another guest, both have it, so the beginning of the address of the one who was copied shows too. That never happens to an owner, unless another owner has the same name. The rules are in [the API](api.md).
- Each person deletes their own comments, and an owner deletes any.
- If the provider stops answering, whoever is inside goes on working. Only new sign-ins wait.
- `--spare-key` keeps the access key as a second door, for the day the provider is the problem. Whoever has the key enters as an owner. Without this option the key opens nothing.
- **Change the key before you keep it as a spare**, if you ever shared it: with `--spare-key`, everybody who knows it is an owner. `--new-access-key`, on the first start with `--spare-key`, makes another and ends the old one. Take the option out of the service after that, or every start makes one more.
- Every start with `--sign-in` ends the sessions opened with the access key, so whoever was in with it has to enter again. The sessions of the accounts stay.
- To go back to one key for everybody, start without `--sign-in`. The list stays, and lets nobody in meanwhile.

## 4. A copy in a safe place

```sh
sudo install -d -m 700 -o boardlings /backup/boardlings
sudo -u boardlings BOARDLINGS_DATA=/var/lib/boardlings boardlings backup /backup/boardlings
```

It makes a new folder there, such as `boardlings-20270115-031500`, with every space, while the board keeps running. Each file is read whole again before the command says that it is done, and the command ends with an error, and leaves nothing behind, if any of them is not good. A board that was never opened has nothing to copy, and the command says so. It never deletes older copies. A name that ends in `.part` was cut short, and is not a copy.

Do not copy the files of the data folder by hand while the board runs: the last changes may be in another file.

In the copy: cards, spaces, people, and the digests of the keys and of the passwords of the doors, so agents and programs go on working after a return. Not in the copy: sessions, the T3 Code token and the client secret. The cards do have what people wrote, so keep the copies as carefully as the board, and on another computer: on the same disk they are lost together.

### The way back

Stop the board and bring the copy to an empty folder. The command refuses to write over a board that is there. If it is cut short, run it again: it starts over by itself, and until then no other command opens a board there.

```sh
sudo systemctl stop boardlings
sudo mv /var/lib/boardlings /var/lib/boardlings.old
sudo install -d -m 700 -o boardlings /var/lib/boardlings
sudo -u boardlings BOARDLINGS_DATA=/var/lib/boardlings boardlings restore /backup/boardlings/boardlings-20270115-031500
sudo systemctl start boardlings
```

Everybody signs in again. The keys and the people are those of the day of the copy: if somebody was removed after that, remove them again **before** you start the board. The cards of T3 Code come back when you connect it again.

Try the way back once, before you need it: with `BOARDLINGS_DATA` set to a new folder, it does not touch the real board.
