# Security

Please do not open a public issue for a security problem. Use **Security, Report a vulnerability** on this repository, which only the maintainers can read. Say which version and system you use, and how to repeat the problem. Never send a real key.

Only the newest version gets fixes.

## What Boardlings protects

- **Other computers**: it listens only on `127.0.0.1`. With `--host` or `--public-url`, everything asks for an access key.
- **Other sites in your browser**: it checks the `Host` and `Origin` of each request, sends no CORS headers and asks for its own header on every change.
- **Your T3 Code**: it asks for read access only, and the token stays in a file only you can read.
- **One space from the agents of another**: a key opens one space, for good. For it, the others answer like a space that does not exist. This is not a wall between people: whoever opens the board sees every space.
- **The board from a program that reports errors**: the password of a door creates error cards in one space and does nothing else. It reads nothing, and the answer is the same whether the error was known or not. Private things of known forms are taken out before anything is stored. See [docs/doors.md](docs/doors.md) for what that covers.
- **The installation**: the installer checks the SHA-256 of the program. The checksum and the program come from the same place, so this catches a damaged or swapped file, not a taken-over GitHub account.

## What it does not protect

- **From your own programs**: whatever runs as your user can read the files of the board.
- **From another service at the same address**, when the board asks for a key: browsers send a cookie to every port of an address, so that service can receive your session. Give the board a name of its own, or sign out when you finish. A session lasts seven days.
- **From what a program writes in an error**: it is shown as text and marked as not trusted for the agents, but an agent may still believe what it reads. Give a door only to programs you run.
- **From private things without a known form**: a name, a street or a password in the middle of a sentence passes the filter of a door.
- **From being kept busy**: whoever reaches the port can open connections again and again until there is no place left for you. One that sends no whole request within five seconds, at the start or after an answer, is dropped.
- **From other accounts of the same computer**, unless you ask for it: `127.0.0.1` is shared by everyone signed in, so they can open the board. On a computer that several people use, start it with `boardlings --require-key`.
