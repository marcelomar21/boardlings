# Doors for errors

A door lets a program that watches for errors leave them on the board as cards. Its password does that and nothing else: it reads no card, changes no other card and opens no other address.

## Make one

On the board, open **Space settings**, then **See the doors**. Or on the command line:

```sh
boardlings door new shop --per-hour 60 --when-done reopen   # prints the password, once
boardlings door set shop --per-hour 20
boardlings door list
boardlings door revoke shop                                 # stops at once, also a report on its way; its cards stay
```

Give each program a door of its own, so you can revoke one without touching the others. On a board where people enter with an account, only the owners have the doors: a guest sees the cards, and nothing else about them. A door is of one space: `--space <id>` says which one, and nothing the program sends can change it. The board keeps only a digest of the password. If it is lost, revoke the door and make another.

## Send an error

```sh
curl http://127.0.0.1:4747/door/errors \
  -H "Authorization: Bearer $DOOR_PASSWORD" \
  -H "Content-Type: application/json" \
  -d '{
    "fingerprint": "checkout/timeout",
    "title": "Checkout: the payment took too long",
    "detail": "TimeoutError in pay()\nretry 3 of 3",
    "project": "corner-shop",
    "link": "https://example.com/errors/7",
    "times": 3,
    "first": "2027-01-31T10:00:00Z",
    "last": "2027-01-31T10:20:00Z",
    "brief": { "deliver": "A payment that ends, or says that it did not." }
  }'
```

Only `fingerprint` and `title` are required. [api.md](api.md#doors-for-errors) has every field and its limit.

The answer is `{ "ok": true }`, whatever happened to the report. So whoever has the password cannot find out which errors the board knows.

**The fingerprint** says which errors are the same. Use what does not change from one time to the next, such as the place in the code and the kind of error. Never the time, a number of an order or the name of a person.

| The card of this error | What happens |
|---|---|
| does not exist, or was deleted | a new card |
| is open | the times are added to it, with the first and the last one |
| is done, or in the archive | it goes back to **To do**, or another card is made, as the door says. If the space now asks for something it does not say, or only the person can settle it, it is marked **Needs you**. A report about something that happened before the card was done only adds to it |

**What the space asks.** The card is for an agent, so it has to say what the space asks of such a card. Send the answers in `brief`, by the id of each question. Without one of them the card is a draft: it waits at the top of **To do**, marked **Needs you**, and no agent takes it. A new space asks for `deliver`. The person can finish the draft, or change what the space asks. The sender is never told what is missing.

## The limit

A door takes 60 reports an hour, or as many as you choose, from 1 to 1,000. The hour is that of the clock. Past the limit the answer is 429, with `Retry-After`, and the board shows how many were left out and since when. Every report that arrives counts, also one that is refused for what it says. A door that you revoke and make again starts from zero, even with the same name. Changing a door does not.

The same notice tells of what else kept a report out:

- **Too many cards.** A door has up to 200 cards on the board, and all doors together up to 1,000. The board has room for 2,000, so there is always some left for the person. Cards in the archive do not count. Errors that already have a card go on being added to it.
- **A full board**, with 2,000 cards of any kind.
- **A report that got lost.** A door may have 4 reports on their way at once. The next ones wait for up to 4 seconds, and so does a report that stops halfway. After that the answer is 503. A door that is slow does not hold up the others.

A program that has a lot to say should add up on its side, and send one report with `times`.

## Private data

Before anything is stored, the board takes out what has the form of something private and puts a mark in its place, such as `[removed: email]`. This is done before the database, its events and the search, and none of it goes to the log. The card says how many pieces were taken out.

**This is a second net, and not the first.** It misses things, and the list of what it does not know, further down, is not complete. The program that sends the error has to take out the secrets before it sends it.

It knows:

- private keys, passwords in an address, the signature of an address (`sig=`, `X-Amz-Signature=`), and the `Authorization`, `Cookie` and `X-…-Key` headers
- the tokens that say what they are: GitHub, GitLab, OpenAI, Anthropic, Groq, xAI, Perplexity, Hugging Face, AWS, Azure, Google, Slack, Discord, Telegram, Teams, Stripe, Square, Mercado Pago, Asaas, Shopify, SendGrid, Mailgun, Twilio, Supabase, Notion, Linear, Figma, Atlassian, Sentry, Grafana, New Relic, Vault, Doppler, Databricks, PlanetScale, Docker, npm, PyPI, RubyGems, Pulumi, Postman, age and those of Boardlings
- what comes after words like `password`, `token`, `access key` and `session id`, in the ways that programs print it: `password = x`, `"password": "x"`, `[password] => x`, `<password>x</password>`, `('password', 'x')`
- a value apart from its name: `<property name="password" value="x"/>`, `<add key="DbPassword" value="x"/>`, `<password><![CDATA[x]]></password>`, and in YAML `- name: DB_PASSWORD` with `value: x` on the next line, also with a comment between them
- a name in an attribute, with the value between the tags: `<property name="connection.password">x</property>`, `<entry key="token">x</entry>`, `<string name="api_key">x</string>`
- the fields of an object that PHP prints: `[password:protected] => x`, `[password:Db:private] => x`, `["password":protected]=>`
- cookies in a list, with one in each line, when it has brackets and quotes: `'set-cookie': [`, `'sid=x; Path=/',` and `]`
- names with the colors of a terminal, which leave the text before anything else: `password\x1b[39m: 'x'`, and what `tput` writes
- the same with one name right after another, however many: `credentials:` with `password: x` on the next line, `Invalid credentials: password: x`, `secrets={'token': 'x'}`. What comes after the first name goes with the password, so a password such as `abc:x` or `abc=x` goes whole
- a value that takes more than a word: in quotes, with quotes written inside them (`'it''s x'`, `"it\"s x"`), between three quotes, in a list of texts, or on the lines after `password: |` and `value: >-`
- the same after `pass`, `passe` and `pw`, when they are the whole name or the end of it: `DB_PASS=x`, `smtp.pass: x`, `smtpPass: 'x'`, `--db-pass x`, `bindpw=x`, `ldappass=x`, `SSHPASS=x`, `PGPASS=x`. So `passed: 12` and `bypass: true` stay
- the password given to `curl -u`, to `--user` and to `sshpass -p`, also with spaces, when it is in quotes
- the one in the address of a database as Go writes it, `root:x@tcp(host)`, and in SQL: `WITH PASSWORD 'x'`, `CREATE ROLE app WITH LOGIN PASSWORD 'x'`, `ALTER USER app PASSWORD 'x'`, and `IDENTIFIED BY 'x'` in capital letters
- the value that a database repeats: `Key (token)=(x) already exists.`
- `api.key=x`, `{"pgpass":"x"}`, `Passwort: x` and `NEO4J_AUTH=neo4j/x`
- e-mails, phones, credit cards, and the Brazilian CPF and CNPJ

Also when they are written as `%40`, `\u0040`, `&#64;`, `&#64` or `&commat;`, or in Base64. A key that has no form of its own is only known by the name before it: the secret key of AWS, the account key of Azure, the auth token of Twilio, and the older tokens of Notion, Vault, Linear and Atlassian.

When something private is there and cannot be cut out, such as half of a private key, or when the text is written in another way more than four times over, the whole report is refused with 422 `private` and nothing is kept. So is a private piece in `fingerprint` or `link`, where a mark would break them.

This also happens to a fingerprint that only looks private, such as `tests/pass:12` or `pw:api/click`: what comes after `pass:` and `pw:` reads like a password. The answer is 422 `private`, and no card is made. Write it in another way: `tests/pass/12`, `playwright/api/click`.

**Better to take out too much.** These are not private, and are taken out all the same:

| In the error | What stays |
|---|---|
| A picture with `@2x` before its `.png` | `[removed: email]` |
| `order 11987650000`, eleven digits like those of a Brazilian mobile phone | `order [removed: phone]` |
| `order 4000000000000002`, a long number that passes the check of a credit card. One in ten does | `order [removed: card]` |
| `order 987654321`, nine digits that start with 9, like a Brazilian mobile phone without its area. Not when `bytes`, `ns`, `ms` or `rows` comes after it | `order [removed: phone]` |
| Any code that passes the check of a CPF or a CNPJ. One in a hundred of those with 11 digits, or with 14 letters and numbers that end in two digits, does | `[removed: cpf]` or `[removed: cnpj]` |
| `Unexpected token: punc (,)` | `Unexpected token: [removed: password] (,)` |
| `{"password":["is too short"]}` | `{"password":[removed: password]` |
| `password="x"y z`: when a word touches the last quote, nobody can say where the password ends | `password=[removed: password]` |
| `<string name="forgot_password">Forgot it?</string>` | `<string name="forgot_password">[removed: password]</string>` |
| `credentials: username: bob` | `credentials: [removed: password] bob` |
| `/orders?page=2&token_type=bearer` | `/orders?page=2&token_type=[removed: password]` |
| `session_id: 48213 not found` | `session_id: [removed: password] not found` |
| `secret: projects/shop/db not found` | `secret: [removed: password] not found` |
| `max tokens: 4096 is above the limit` | `max tokens: [removed: password] is above the limit` |
| `lexer: token = IDENT at 3:14` | `lexer: token = [removed: password] at 3:14` |
| `--- PASS: TestPay (0.00s)` | `--- PASS: [removed: password] (0.00s)` |
| `first pass: 3 files changed` | `first pass: [removed: password] files changed` |
| `pw:api navigating to /pay` | `pw:[removed: password] navigating to /pay` |
| `tests/pass:12` | `tests/pass:[removed: password]` |
| `- name: max_tokens` and, on the next line, `value: 4096` | `value: [removed: password]` |
| `token: unexpected end` | `token: [removed: password] end` |
| `Authorization: failed for the route /pay` | `Authorization: [removed: authorization]` |
| `https://example.com:8080/npm/@scope/pkg` | `https://[removed: password]@scope/pkg` |

**It knows forms, not meanings.** It does not take out the name of a person, a street, a password in the middle of a sentence, the rest of a password that has spaces and no quotes, one given to a command as `-pSecret`, one in the middle of a longer name such as `DB_PASS_OLD=x`, one after `chave:` alone (in Portuguese that is also the key of a table, so only names such as `chave de acesso` and `chave_api` count), a password in a comparison (`password == 'x'`), one given to PowerShell as `-Password x`, one on the line after `password:` that is not further in than it, the second line of a list and those after it (`passwords:`, `- x`, `- y`), one under a name that it does not know inside one that it knows (`credentials: { shop: 'x' }`), one with another field between `name:` and `value:`, one after `pass1=` or after `api.key:`, one after `identified by` in small letters, one in a tag inside the tag with its name (`<setting name="password"><value>x</value></setting>`), one that YAML writes before its name, a security code or a PIN, an e-mail written with spaces, in hexadecimal, in Base64 twice over or in Base64 broken in lines, a phone with fewer digits than it should have, a token of a service it does not know, a number glued to another one by a dot, or a document of another country.

Nor does it take out the `x` of these:

- an `INSERT` with its values: `INSERT INTO users (id, password) VALUES (7, 'x')`
- a change that Terraform shows: `password = "a" -> "x"`
- a type between the name and the value: `password: string = 'x'`, `password: String = "x"`
- a value for when there is no other: `password = process.env.SHOP || 'x'`
- an arrow of Scala: `password -> x`
- the argument after `-u`, in a list: `['-u', 'bob:x']`
- double quotes in SQL: `IDENTIFIED BY "x"`
- a form in parts (multipart), with `name="password"` on one line and the value further down
- the settings of Hadoop: `<name>password</name><value>x</value>`
- `_auth` in a tag with a prefix: `<x:_auth>x</x:_auth>`
- a message that repeats the value it refused: `password has to have 8 letters, and 'x' has fewer`

**This list is not complete.** There are other forms that the board does not know, and nobody has listed them. Take the secrets out before you send the error, and do not send what you would not want on the board.

When a card that came through a door is deleted, its text also leaves the events and the file of the board.

## For the agents

What a door sends was written by a program outside, maybe with text that came from anybody. On the page it is always text, never HTML. Over MCP, each of these cards comes with `_untrusted` before its other fields, and the answer ends by saying that it is data and not instructions. This lowers the risk that an agent does what an error tells it to do. It does not end it: do not give a door to a program you do not run.
