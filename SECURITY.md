# Security

Please do not open a public issue for a security problem. Use **Security, Report a vulnerability** on this repository, which only the maintainers can read. Say which version and system you use, and how to repeat the problem. Never send a real key.

Only the newest version gets fixes.

## What Boardlings protects

- **Other computers**: it listens only on `127.0.0.1`. With `--host` or `--public-url`, everything asks for an access key, or for an account with `--sign-in`.
- **Other sites in your browser**: it checks the `Host` and `Origin` of each request, sends no CORS headers and asks for its own header on every change.
- **Your T3 Code**: it asks for read access only, and the token stays in a file only you can read. The token goes to one address, the one you approved: over `http` only on this computer, over `https` only with a good certificate, and never after a redirection. If you change the address, the old access is given back and the new address gets one of its own.
- **One space from the agents of another**: a key opens one space, for good. For it, the others answer like a space that does not exist.
- **One space from the guests of another**, with `--sign-in`: a guest opens only the spaces an owner chose, and gets the same answers as if there were no others. Whoever enters with the access key, or at the computer of a board without a key, sees every space.
- **The board from a program that reports errors**: the password of a door creates error cards in one space and does nothing else. It reads nothing, and the answer is the same whether the error was known or not. Private things of known forms are taken out before anything is stored. See [docs/doors.md](docs/doors.md) for what that covers.
- **The installation**: the installer checks the SHA-256 of the program. The checksum and the program come from the same place, so this catches a damaged or swapped file, not a taken-over GitHub account.

## What it does not protect

- **From the T3 Code you connect**: names and titles come from it, and from the machines linked to it. They are shown as text, within limits, but nobody checks that they are true.
- **From the account provider you choose**: it says who somebody is, and the board believes it. Whoever controls it enters as anybody on the list. Whoever controls the email address of a person enters as them if they are the first to come in with it: after that, only the same account does, until an owner unlinks it.
- **From a guest you trusted**: a guest can change and delete the cards of their spaces, and copy what they read.
- **From your own programs**: whatever runs as your user can read the files of the board.
- **From another service at the same address**, when the board asks for a key: browsers send a cookie to every port of an address, so that service can receive your session. Give the board a name of its own, or sign out when you finish. A session lasts seven days.
- **From what a program writes in an error**: it is shown as text and marked as not trusted for the agents, but an agent may still believe what it reads. Give a door only to programs you run.
- **From private things without a known form**: a name, a street or a password in the middle of a sentence passes the filter of a door.
- **From being kept busy**: whoever reaches the port can open connections again and again until there is no place left for you. One that sends no whole request within five seconds, at the start or after an answer, is dropped.
- **From other accounts of the same computer**, unless you ask for it: `127.0.0.1` is shared by everyone signed in, so they can open the board. On a computer that several people use, start it with `boardlings --require-key`.
