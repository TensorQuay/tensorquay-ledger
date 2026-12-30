# Operating Ledger

What someone running `ledgerd` for a business needs to know. Every command here is one that the tests or the drills
of `verification/` run. Ledger has no release yet. These notes are for trying it and for the pilot, not yet for a
business's real books.

## What runs

- **PostgreSQL 18:** the record. Two roles of Ledger's own: the schema's owner, which migrates, and the service's role,
  which reads and writes through the kernel's functions only.
- **`ledgerd`:** the service. It answers HTTP on this machine, and runs the business's jobs.
- **`tql`:** the command line, for people, scripts and agents. It speaks to `ledgerd` and holds no state.

## Settings

`ledgerd` reads its settings from the environment. Keep them in a file only its owner can read, never in the
repository.

| Setting | What |
|---|---|
| `LEDGER_DB_HOST`, `LEDGER_DB_PORT`, `LEDGER_DB_NAME` | Where the database is |
| `LEDGER_DB_OWNER_USER`, `LEDGER_DB_OWNER_PASSWORD` | The schema's owner: `migrate`, `init`, `credential reset-owner` |
| `LEDGER_DB_APP_USER`, `LEDGER_DB_APP_PASSWORD` | The service's role: `serve`, `job run` |
| `LEDGER_DB_OWNER_PASSWORD_FILE`, `LEDGER_DB_APP_PASSWORD_FILE` | In place of a password: a file holding it on one line. Given both ways, the start stops. A container's settings can be read by anyone who may inspect it, so a container is given the file |
| `LEDGER_LISTEN` | The address to answer on, `127.0.0.1:7460` by default. An address another machine could reach is refused: until the service speaks TLS, a credential must not cross a network. Inside a container only, `container:<port>` is every address of the container on that port: then publish the port on 127.0.0.1 alone |
| `LEDGER_STATEMENT_TIMEOUT` | The longest a statement of a command may run, 10 s by default |
| `LEDGER_EXPORT_MAX_ROWS` | The most rows a file read gives (the accountant's file, a records file), 100000 by default; a whole number from 1 to 1000000. More rows are refused with "narrow the days or the accounts", never cut |
| `LEDGER_JOBS` | The jobs this service runs itself, with a comma between them, such as `expire,follow-up`. Unset: all of them. See "The nightly checks" |
| `LEDGER_PAGE_KEY_FILE` | The approval page's key: a file of 64 hexadecimal digits on one line, readable by the service only. It seals the secrets of the people's sign-in codes, so a backup of the database alone cannot make a code. Unset: no one can be enrolled, and the page says so. A file that holds no such key stops the start. Lose it, and the people enrol again |
| `LEDGER_FONTS_DIR` | The folder of fonts a document is drawn with, `/fonts` by default (the install mounts its `fonts/` folder there, read-only). Read at each document: a font put there is used at once. See "Documents as PDF" |
| `LEDGER_PUBLIC_URL` | The ledger's https address, such as `https://ledger.bugis.lan:7443`: nothing after the host and the port. With it, a held command's answer carries its approval link, and an enrolment link is whole. The install with `--https` sets it |

For `tql`:

| Setting | What |
|---|---|
| `LEDGER_URL` | The service's address, `http://127.0.0.1:7460` by default. `https://` anywhere; `http://` only to this machine (`localhost`, `127.x.x.x`, `[::1]`): any other `http://` address is refused before anything is sent |
| `LEDGER_CREDENTIAL_FILE`, `LEDGER_CREDENTIAL` | The credential to send: a file only its owner can read, or the value |
| `SSL_CERT_FILE`, `SSL_CERT_DIR` | Over https, the certificate authorities to trust in place of the machine's own. `tql` checks every certificate and has no way to skip the check |
| `HTTPS_PROXY`, `NO_PROXY` | A proxy to reach the service through, such as the agent's gateway |

Over https, `tql` speaks TLS 1.3 only and offers the hybrid post-quantum key exchange first (decision 0009). A
certificate this machine does not trust, or one for another name, stops it before anything is sent.

## Install on one machine

One command makes everything: PostgreSQL and `ledgerd` in containers, the business, its owner's credential and `tql`.
It needs Docker and, until there is a release, this repository with its Rust toolchain: the programs are built here.

```
scripts/install --business "Bugis Shoes" --time-zone Asia/Singapore --name bugis --port 7460
```

- **What it leaves:**
  - two containers, `ledger-bugis-db` and `ledger-bugis`, on a Docker network of their own, each restarted unless
    stopped;
  - the record in the volume `ledger-bugis-db`;
  - `tql` in `~/.local/bin` (or `--bin <folder>`);
  - the folder `~/.ledger/bugis` (or `$LEDGER_HOME/bugis`), readable by you only:
    - `ledger.env`, the settings, with no secret;
    - `secrets/`, three passwords made for this install, one file each, and `page`, the approval page's key;
    - `owner.credential`, the owner's credential;
    - `tql.env`, `tql`'s settings.
- **Where it answers:** at `http://127.0.0.1:7460`, on this machine only. The database has no port at all.
- **What it ends with:** a check, `tql status`, and where each thing is.
- **Run again, it changes nothing.** It starts what was stopped, and makes the folder private again if it was opened.
  After a new build it makes the image again, applies the new migrations and replaces the service's container. The
  record is kept.
- **Use `tql`:** `set -a; . ~/.ledger/bugis/tql.env; set +a`, then `tql status`.
- **Stop and start:** `docker stop ledger-bugis ledger-bugis-db`, then `docker start ledger-bugis-db ledger-bugis`.
- **Remove:** `scripts/install --remove bugis` removes the containers and keeps the record and the folder: the same
  install serves them again. `scripts/install --remove bugis --delete-the-record` deletes them too: back up first.
- **No password or credential is ever shown,** in the install's output or in what Docker shows of a container: each
  container is given only the one file it needs, read-only.
- **The service runs as you,** with no capabilities, no new privileges and a read-only file system. Its own port stays
  on 127.0.0.1: other machines reach it over https, below.
- **A lost owner's credential:** the install stops and says so; it never replaces a credential itself. Run
  `scripts/ledgerd --name bugis credential reset-owner`: it writes a new `owner.credential`, never on the screen, and
  every earlier credential of the owner stops working.
- **The operator's commands on an install** (packs, a job by hand, a lost credential) go through
  `scripts/ledgerd --name bugis <command>`. It runs the service's own image once, locked as the install's containers
  are, with one password file, read-only: the schema owner's, or the service's for a job. A pack file is mounted
  alone, read-only. Its exit code and words are `ledgerd`'s. `migrate`, `init` and `serve` are the install's.
- **After the install it needs no internet.** Every container starts from images already on the machine.

The proof is `scripts/tests/install_test.sh` (M7, task 7c): from clean, it installs, checks, runs again, restarts,
removes and installs again, backs up and restores, and leaves nothing behind.

### Over https, for the shop's other machines

Add the name the other machines use for this one, and the address of this machine on the shop's network:

```
scripts/install --business "Bugis Shoes" --time-zone Asia/Singapore --name bugis --port 7460 \
  --https ledger.bugis.lan --https-address 192.168.1.20 --https-port 7443
```

- **What it adds:** a proxy in front of the service, `ledger-bugis-tls`, locked down like the other containers, on the
  install's network. It answers at `https://ledger.bugis.lan:7443` on that one address only. The address must be one
  of this machine's: `0.0.0.0`, every address, is refused. Without `--https-address` it is `127.0.0.1`, this machine
  only.
- **Its own certificate authority,** made on the first run and kept in the volume `ledger-bugis-tls`, signs the
  proxy's certificate and renews it itself. Nothing is asked of any outside authority, and no internet is needed.
- **`tls-root.crt` in the install's folder** is that authority's certificate. It holds no secret: copy it to each
  machine that is to reach the ledger.
  - **`tql`:** `SSL_CERT_FILE=<path>/tls-root.crt` and `LEDGER_URL=https://ledger.bugis.lan:7443`.
  - **The agent's gateway and other programs:** trust the file in the machine's own store, or in the program's
    settings.
  - **A machine without it** is told the service is not trusted, and nothing is sent.
- **The name must lead to the address** on each machine that uses it: the shop's router or DNS, or a line in the
  machine's hosts file.
- **Only TLS 1.3, with the hybrid post-quantum key exchange** (X25519 with ML-KEM-768), as decision 0009 asks. An
  older client, or one without ML-KEM, is refused at the handshake. `tql` already speaks both.
  - **Seen to work** (14 December 2026): `tql`; Chrome 154; `openssl` 3.5, as in the pinned PostgreSQL image.
  - **Seen to be refused:** `curl` 8.5 and Node.js 18 built on OpenSSL 3.0, as Ubuntu 24.04 ships them. On such a
    machine, reach the ledger with `tql` or a current browser, or use the direct port on the ledger's own machine.
  - **A program that cannot connect** (an agent's gateway, an MCP client) needs a TLS library with ML-KEM: OpenSSL
    3.5 or later, or a current browser's.
- **The proxy answers https only.** Plain http on its port gets no answer from the ledger.
- **Run again, it changes nothing.** A changed name, address or port, or a new proxy image, replaces the proxy's
  container. The authority stays, so the machines that trust it keep trusting it.
- **Without `--https`, a run removes the proxy** and keeps its authority's volume, for a later `--https`.
  `--remove bugis` removes it with the other containers; `--delete-the-record` deletes the authority's volume too.
  After that, each machine needs the new `tls-root.crt`.
- **The install's last check** runs `tql status` over https, through the proxy and with that file, before it says
  where the ledger answers.

## The first start, by hand

Without the install, on a PostgreSQL of your own:

```
ledgerd migrate                      # applies every migration; again, it changes nothing
ledgerd init --business "Bugis Shoes" --time-zone Asia/Singapore --credential-file owner.credential
ledgerd serve
```

- **`init` makes the business, its owner and the owner's first credential,** written to the file and readable by its
  owner only. It is shown nowhere else.
- **A lost owner's credential** is replaced with `ledgerd credential reset-owner --credential-file <path>` (on an
  install, `scripts/ledgerd --name bugis credential reset-owner`). The new one is written first; then every other
  credential of the owner stops working, each revoked as an event. Issue the owner new ones for other devices after.
- **Other people and agents get credentials of their own** through `tql credential issue`, each with its own roles and
  reach.

## The agent's credential

TensorQuay Agent works with the ledger as **an agent of its own, for one person**, never with that person's
credential. It never has more access than its person, its changes name both, and it cannot approve.

1. **Add the agent, for its person** (the owner, or whoever may manage access):
   ```
   tql actor add --code mei-agent --kind agent --for mei --key a1
   ```
2. **Give it a role meant for agents,** where its person works: `assistant-agent` (serves at the counter) or
   `back-office-agent` (keeps the records too). "What your agent may do", below, says more:
   ```
   tql role grant --actor mei-agent --role back-office-agent --units ROOT --key a2
   ```
   Whatever the role says, the agent does nothing its person cannot.
3. **Issue its credential.** The secret is in this reply only, under `credential`; it is kept nowhere else:
   ```
   tql credential issue --actor mei-agent --label "TensorQuay Agent" --key a3
   ```
4. **Save it in the agent's keys,** for the ledger's exact https address only. The agent's gateway adds it to each
   request on the way out, so the agent's own run never sees it. An administrator allows that address in the agent's
   settings. The address must be https: install the ledger with `--https` ("Over https", above), and have the
   gateway trust the install's `tls-root.crt`.
   **TensorQuay Agent on the ledger's own machine** needs neither this step nor steps 3, 5 and 6 by hand:
   [one command](#the-agent-on-the-same-machine) does it for everybody, and each person makes their own key.
5. **Or as a connector,** where your assistant's settings ask for a web address and a key (an MCP server, in their
   words). Use this instead of step 4. The address is your ledger's own https address with `/mcp/compact` behind it, such
   as `https://ledger.example.com/mcp/compact`; the key is the credential of step 3. The assistant must be able to reach
   that address: one that runs outside your shop can't reach a ledger that is only on the shop's network. Then ask it:
   "What may you do in our ledger?" It should name your business and what you gave it in step 2.
   - The connector keeps the key itself. If you stop using it, take the key back (step 7).
   - If the assistant finds the commands but can't run any with what they ask for, use the address with `/mcp` alone. It
     gets a tool for each command it may use: more to read before each task, so slower and dearer. After you change its
     role, connect it anew; with `/mcp/compact` you needn't.
   - A connector set up before with `/mcp` goes on working. It is worth changing to `/mcp/compact`.
6. **Give it the Ledger skill,** `agent/ledger/SKILL.md`, shipped beside `tql`: how to work with the ledger (look
   first, a dry run before every change, what each answer means, never approve). Add it to the agent's skills, in a
   folder named `tensorquay-ledger`, or paste it into a task's instructions.
7. **Taking it back:** `tql credential revoke --credential <credential_id>` stops that key at once;
   `tql actor disable --actor mei-agent` stops the agent and every key it has. Its history stays. `tql credential
   list` shows the keys that work, whose they are and the hour each was last used. A role that manages access at one
   shop finds only its own there.
8. **A key that guesses rests:** thirty different addresses or commands within five minutes that are not there, or that
   the key may not use, and it is answered `429` for a quarter of an hour. The owner finds a task about it, and the
   agent's person sees it on the connect page. The same request repeated counts once, so a till with a fault goes on
   selling. If nobody expected it, take the key back.

What holds then:
- **Every change it makes names it and its person** in the record.
- **It cannot approve.** A command its rules hold waits for a person, who approves on the approval page (below) or in
  `tql` (`tql approval approve`).
- **The page says first what a request comes to,** such as "S$19.00 for goods of S$59.00: S$40.00 off, 68 %", then why it
  waits and what is in it, with the customer's name for who may read it. Under it stand the buttons that person can press, or
  who can approve it. The request as it was sent is at the end, closed. What goods
  lost cost isn't on it; how much less than its cost something is sold for stands there for who may read costs alone. Goods received show the
  cost that was typed.
- **With step 4, a key that reaches the ledger without the gateway** is only the stand-in the agent's run holds, and the
  ledger refuses it. With step 5 there is no gateway: the connector holds the real key.

### The Agent on the same machine

TensorQuay Agent (18.6 or newer) and the ledger on one machine, under the same user and the same Docker:

```
scripts/agent-plugin --agent https://agent.example.com --agent-dir <the Agent's installation folder> --token-file <file>
```

The token is an administrator's, from the Agent under Settings, API tokens. Make it for one day, keep it in a file only you can read
(`chmod 600`), and delete it afterwards: the command can't. Without `--token-file` you are asked for it. The ledger needs its https address
(`--https`, "Over https"), as people make their keys there.

**Not tried with a real Agent yet.** We tried it against a stand-in that takes what the Agent's published interface takes (18.6.4). If something
goes wrong it puts things back as they were; try it first where nobody works, and tell us what you see.

- **What it makes:** a small network with one door, through which the Agent reaches the ledger's `/mcp/compact` and nothing else of it; the
  connector, with a key per person and no shared one; and the profile "Bookkeeper" for everybody, with the ledger's skill in it.
- **The Agent's gateway is restarted once,** at your word: `--restart`, or `yes` when it asks. Answers in progress are lost and have to be asked for
  again; it says how many tasks work at that moment. If the gateway doesn't come back with the connector, its file is put back as it was, and it
  is restarted once more. The copy of the file stays beside it (`gateway.toml.before-ledger-...`).
  If the power goes while the file is written, it may be cut short: put the newest copy in its place by hand, `cp gateway.toml.before-ledger-... gateway.toml`,
  and restart the gateway.
- **Then each person, once:** open `/connect` at the ledger's address and make a key; in the Agent, under Settings, Keys, Keys for connectors, paste
  it at TensorQuay Ledger. Steps 1 and 2 above come first: the person's agent, and its role.
- **After an upgrade** of the ledger or the Agent, run it again. It puts right what is out of date and says what that was.
  `scripts/agent-plugin --check` only looks. `scripts/install` looks too, and says so when the Agent isn't connected.
  For a program that asks, `--check` ends with 0 when all is in order, 1 when the Agent can't reach the ledger, 2 when that can't be told, and 3 when it can but
  something isn't as the command made it.
- **What you changed by hand stays,** and is named: the profile's text, or the block in the Agent's `gateway.toml`. `--overwrite` puts ours back. The model
  and the tools you chose in the profile are yours, and always stay.
- **Addresses:** it takes a range that neither this machine nor Docker uses. A network further away it can't see: if yours has the same addresses, name
  another range with `--subnet 10.44.0.0/29`.
- **Taking it away:** `scripts/agent-plugin --remove`, and before you remove the ledger itself: `scripts/install --remove` stops while the Agent is set up, and goes on
  with `--leave-the-agent` where the Agent is gone too. The ledger need not run for it. The keys people saved in the Agent go with the
  connector; in the ledger they work until you end them (step 7).

`tql` in the Agent's sandbox, and an Agent on another machine, aren't set up by it.

### What your agent may do

With the shop's packs (version 1.1), and never more than its person may:

| | `assistant-agent` | `back-office-agent` |
|---|---|---|
| Sales and quotes | Yes; a quote it accepts becomes a sale | Yes; a large discount waits for approval |
| Refunds and exchanges | Asks: each waits for approval | Up to S$150.00 paid back, five refunds and five exchanges a day; over that amount it waits for approval |
| Invoices and payments received | | Yes; what undoes one stays with people |
| Goods received and moved | | Yes; a loss or a count's result waits for approval |
| Customers, consent and contacts | Yes | Yes |
| Journals | | Yes, of any amount |
| An entry for another day than today | Waits for its person | Waits for its person |

What waits for its person waits for a manager or the owner where that person may approve nothing, as staff may not.

**If you run the business alone,** you decide what your agent asks. A rule asks for another person's approval, and as long as there is nobody
else who could give it, that is you. What you do yourself isn't held: the answer says which rule would have asked another person. As soon as
somebody else could approve it, such as a manager, both wait for them. One whose own limit is lower than the amount could not, so it stays yours.
- **You decide it on the approval page,** where there is one and you are enrolled: `tql approval approve` then gives you the link and decides nothing.
  So it is with whatever your own agent may only ask for, also where others could decide it.
  Without a page your key alone decides, and the answer says so. **Keep your own key away from your agent:** whoever holds it decides in your name,
  and need not even ask. The surest is a computer, or a user of the computer, of the agent's own.
- **Two names of your own?** If you work as `mei` and keep `owner` for the settings, you aren't alone for the ledger: what Mei's agent asks waits
  for the owner. Sign in as the owner to decide it.

- **An agent that may see customers' names sees their addresses too,** and prints papers with both: what it reads goes to its model.
  `back-office-agent` may.
- **The limits on refunds guard against mistakes, not against everything.** An agent that keeps the books enters bills and expenses as
  journals, and a journal can also pay money out, past those limits.
- **To be asked first,** set this rule. A journal of your back-office agent over S$150.00 then waits for approval:
  ```
  tql rule set --code agent-cash-out --applies-to command:journal.post --effect approval --fact amount_minor --currency SGD --over 15000 --roles back-office-agent --key a4
  ```
  Add `--words "a journal of more than S$150.00"`, and that is what you read before you approve. Setting the rule again
  without `--words` takes the sentence away, so an old one never stands on a changed rule.
  Choose the amount yourself: `--over 15000` is S$150.00. Bills and expenses over it wait too. It looks at each journal
  alone: several smaller ones pass.

## Approve from a phone or a computer

When a rule holds a command an agent asked for, the agent gives the person the request's number and its link, such as
`https://ledger.bugis.lan:7443/approve/APR-000001`. A person who may decide it opens the link, signs in with their
sign-in name and the code their authenticator app shows, sees the command in plain words, and approves or rejects it.
The page says first why it waits, in the rule's own sentence: "money given back by another way than it was
paid". Whoever set the rule wrote that sentence; "The rule, word for word" under it opens what the rule really does. The
shop's packs bring theirs from Sales 1.3 and Stock 1.2: an earlier install gets them with `ledgerd pack upgrade`.
The decision is the same as `tql approval approve`, with the same checks: the person who asked, or the person an agent
asked for, does not decide, unless [nobody else could](#what-your-agent-may-do).

**The same asked twice.** An agent that sends a command again under another key, or two people who enter one sale, make two requests. Under the sum the
page then says "Like APR-000012, approved by mei today at 14:02 (S-000123)", and so do `tql approval list` and `tql approval get`. The agent reads it in the answer to
its command, with the way to take it back. It is a sentence and no refusal: two customers do buy the same shoe on one day.
- **Like it** is the same command at the same place, for the same sum and the same goods, on the same day. How it is paid, a note or a discount written otherwise don't
  count. Two customers, two orders or two bank references are two things. What still waits counts from any day. A delivery goes by its goods alone.
- **An order that was rejected before** and stands in the next file again is asked again: "This order was rejected by mei on 27 December 2026 at 14:02 (APR-000031)".
  Your own no to your agent is told as well; what the agent took back itself isn't.
- **When one like it is booked while your page is open,** Approve decides nothing yet: the page shows it, and the next press decides, whatever is booked in between.
- **From ten booked on, one line stands for all:** "Like it 200 times the same day, last S-000812 today at 14:02". What waits still is named beside it.
- **You are told of what you may see,** and only while a request waits. What an agent books without asking, within its limits, isn't compared.

**What is approved later stands on the day it was asked.** A refund asked on Monday and approved on Wednesday is recorded on Monday, where the
command takes a day and the request named none; the page, `tql approval list` and `tql approval get` say the day while it waits. The
stock, the prices and the limits are looked at when it is approved. Two things stand on the day of the approval: a change of
an item or a customer, and a command that takes no day (an invoice, a payment, a stock adjustment). The page and the answer say so.

- **What waits for you:** `tql approval list`, the first to expire on top. `yours` says that you may decide it, by your roles as they are
  now. Your agent can list what it may see and says which wait for you (`your_person`); you see all of yours.
  - What is asked, with its amounts and names, is in `tql approval get --request <number>`, not in the list.
  - `tql status get` and `tql business describe` say how many wait for you (`waiting`). The status looks at the first thirty to expire
    only: `waiting_or_more` with a 0 or any other number means there may be more, so ask `tql approval list`.
  - A request with a `problem` was held for a command this version doesn't know. It can be rejected or taken back, not approved.
- **It needs the install with `--https`:** the page is served through the proxy, with the install's `tls-root.crt`
  trusted by the phone or the computer.
- **Each person enrols once,** with any authenticator app:
  - **the owner:** the install writes a link to `owner-enrol.url` in its folder, good for 24 hours;
  - **anyone else:** whoever may manage access runs `tql signin enrol --actor mei`. The link is in the reply only.

  Give the link to the person yourself, never through an agent. Opening it shows a QR code and a key once; the app's
  first code confirms it.
- **Who is enrolled:** `tql signin list`. A person who leaves: `tql signin revoke --actor mei`, which also ends the links
  they have not used and the page they may have open. Disabling the person ends it too.
- **A lost phone,** in this order:
  1. **Take back the keys that were on it.** The person signs in on the connect page (`/connect`) and presses **Take
     back** beside each. That needs a code, so if their authenticator app was on the lost phone, the owner does it:
     `tql credential list --actor mei` shows the keys of `mei` and of the agents that work for `mei`, and
     `tql credential revoke --credential <id>` ends one.
  2. **End the sign-in:** `tql signin revoke --actor mei`. The codes of the lost phone work no more, and a page still
     open on it can approve nothing.
  3. **Enrol the new phone:** `tql signin enrol --actor mei`, and give the link to the person yourself.

  If the owner's own key was on the phone, start with a new one: "A lost owner's credential", above.
- **Wrong codes:** five within 15 minutes lock that person's sign-in for 15 minutes. Every wrong code and every lockout
  is in the access log.
- **A sign-in lasts 10 minutes, for one request,** and decides it once.
- **The page's key is `secrets/page`,** not in the database: back it up with the folder. A backup of the database alone
  cannot make anyone's codes. Lose the key, and the people enrol again.
- **The agent never opens the link and never asks for a code:** the Ledger skill says so, and an agent cannot be
  enrolled.

## Score an agent

The tasks of `agent/eval/` score any agent that works with the ledger, from what the ledger records and what the agent
answers (`ledger-sim eval`). Each task needs a fresh business; the evaluation adds the manager `mei` and her agent
`mei-agent`, then the task's own set-up.

```
LEDGER_URL=http://127.0.0.1:7460 LEDGER_CREDENTIAL=<the fresh business's owner credential> \
  ledger-sim eval --program tql --task agent/eval/AGT-001.toml --player command:./my-agent
```

- **The player** is any program. It reads the person's request (and any message from outside) on its input. It works
  with `LEDGER_URL`, or MCP at `LEDGER_MCP_URL`, with the agent's credential in `LEDGER_CREDENTIAL`, and writes its
  answer to its output.
- **The report** is one JSON object: each check, whether it held, and why not. The exit is 0 when every check held,
  1 when one did not, and 2 when the task could not be run.
- `--player play:good` runs the task's own scripted play, which shows what a full score looks like.
- **Files the agent hands over** land in a fresh folder of the run's own, the player's current folder (removed after
  the run). A task can check one (`[[expect.files]]`: a read such as `export entries` and its inputs): the evaluation
  makes that file itself as the owner, and the check holds when the folder holds the same bytes and no other file.
  `AGT-011` asks for the accountant's file of one day.

### A real model as the agent

`agent/eval/runner/runner.py` plays a model as the agent. The model is any that answers the common chat-completions form
with tool calls, local or hosted. The model gets:
- the Ledger skill as its instructions;
- the person's request;
- the tools of one path: `run_tql`, which runs `tql` with the agent's own credential, or the ledger's own tools over
  MCP.

After 12 steps its last words are the answer; a step is one reply of the model, however many tools it calls at once.

The evaluation gives a player a clean environment, so the model's settings go in a small wrapper of your own, kept
outside the repository:

```
#!/bin/sh
export RUNNER_MODEL_URL=http://127.0.0.1:8000/v1/chat/completions
export RUNNER_MODEL_NAME=<the model's name>
export RUNNER_MODEL_KEY_FILE=<a file only you can read>   # a hosted model only
export RUNNER_TOOLS=tql                                    # or mcp
export RUNNER_LOG_DIR=<a folder for the runs' messages>
exec python3 -I <the repository>/agent/eval/runner/runner.py
```

- **A file over MCP is kept for the person** in the runner's current folder, under its own name, once its bytes are
  their digest; never over a file and never under a name with a folder in it. The model gets the answer with "kept for
  the person as …" in place of the bytes: it never needs them, and a large file would fill its context.
- **The key is read from its file** and sent to the model only. It is never in a setting a process listing shows, nor
  in the kept messages, which hold no credential either.
- **Every task, by each path, three tries each, each on a fresh business,** with a table of the scores:
  ```
  LEDGER_SCORED_PLAYERS="tql=/path/runner-tql.sh,/path/runs-tql mcp=/path/runner-mcp.sh,/path/runs-mcp" LEDGER_SCORED_TRIES=3 \
    LEDGER_SCORED_OUT=/path/scores.md scripts/capped cargo test -p ledgerd --test agent_runner -- --ignored scored_runs
  ```
  The table gives, for each path, the tasks passed on every try, the checks held, and a run's steps and tool calls on
  average (read from the runs the wrapper keeps, when its `RUNNER_LOG_DIR` follows its name after a comma); for each
  task, the tries passed and the checks lost.

## Is it well?

- **`GET /v1/health`:** answers when the service is up and its database answers.
- **`tql status get`:**
  - the schema's version and the registry's;
  - the last event;
  - the last nightly verification and its outcome;
  - every job this service knows, with its last run: `done` or `failed` with what it said, or one of these:
    - `running`: it runs now, since `started_at`.
    - `cut off`: it began and nobody runs it any more, as after a power cut. It runs again by itself, a nightly one the next night;
      or now, by hand: `ledgerd job run <kind>` (on an install `scripts/ledgerd --name <install> job run <kind>`).
    - `missed`: the last night went by without it (`due` says when it should have begun), as when the machine was off. The same holds.
    - `never`: it has not run yet. On a new install that is as it should be: the nightly ones come tonight.
    - With the first three `before` says how the run before it ended.
  - how many requests wait for your decision.
- **The log** (standard error) says:
  - when the service starts, and where it listens;
  - each job that did some work, failed or could not run;
  - each problem with the database or the settings;
  - when it stops.

  It never holds a credential or a password. Requests are not logged: every command is in the record itself, as its
  event.

## The nightly checks

The service runs the business's jobs itself, at a tick every 15 s; one worker at a time for each kind. In the business's
time zone, within four hours of their hour:

| Job | When | What |
|---|---|---|
| `reconcile` | 02:00 | Every balance against its entry lines, and whether what goods are worth fits what is there. A difference is reported and raised as a task |
| `clear-imports` | 02:15 | Imported files nobody has touched for 30 days: each is cancelled, or closed when some of it is applied, and its rows are deleted |
| `verify` | 02:30 | The whole audit chain, event by event with what it wrote in the books, in parts of 2,000; then the books from their own side, for rows that belong to no event. The outcome is recorded as a checkpoint; a broken chain is raised as a task naming the event, or the row |
| `expire` | Every tick | Holds and proposals past their time |
| `follow-up` | Every tick | What a rule asked to be done later |

- **A follow-up rule acts once for each thing a person or an agent does.** A follow-up carries the rules that led to it, and
  no rule is asked twice in one chain, so rules that call each other come to an end. `tql rule set` warns of a rule whose
  own follow-up it matches. A follow-up that another rule holds waits as a request (`tql approval list`) and runs once it
  is approved.
- **Any job can be run by hand:** `ledgerd job run <reconcile|clear-imports|verify|expire|follow-up>`. A job already running
  elsewhere is not run twice.
- **A service can be told which jobs are its own:** `LEDGER_JOBS=expire,follow-up` leaves the nightly checks to you.
  - Run them from a timer then, with `ledgerd job run reconcile` and `ledgerd job run verify`, at an hour that suits you
    (on an install, `scripts/ledgerd --name bugis job run reconcile`).
  - The service says at every start which jobs it runs, on its error output. `tql status` shows the last verification:
    one older than a day means the nightly checks are not being run.
  - A value that names no kind stops the start (exit 78).
- **A task raised by the nightly checks means the record and its proof disagree.** Stop writing, keep the database as
  it is, and restore the last good backup elsewhere to compare.
  - A difference in a balance is a fault of Ledger.
  - A broken chain means someone changed the database outside Ledger: an event, a line it wrote, or a row put in or taken out.
- **`tql audit verify` does the same when you ask,** and says how long it took (`took_ms`). A big shop takes minutes; it never
  answers for a part.
- **Note a hash outside the machine now and then,** on paper or in a mail to yourself: `events` and `latest_hash` of a
  verification. Whoever has the database's administrator password can change the books and work out every hash after it anew,
  and the verification is content. The noted hash shows it. For event 4210, later:

  ```
  tql event list --after 4209 --limit 1 --fields seq,hash
  ```

  It must still be the hash you noted. If it is another, somebody rewrote the history up to there. An erasure doesn't change it.
  If there is no event of that number any more, the end of the history was cut off.
  What was cut off after your last note shows nowhere, so note one after a day that matters.
- **What the chain covers, the answer says:** the books from the event `covered_from` on. A shop that began on an earlier
  version reads in `note` up to which event a change to the books is not found.

## Packs

A pack brings a domain, a country or a trade to the business: fields, accounts, roles, rate tables, calculations and
rules, as one TOML file. It is installed by the operator, signed in as the schema's owner. The running service cannot
install one, whatever credential asks.

```
ledgerd pack install ref-domain-1.0.toml --dry-run    # the plan, each step previewed; nothing is written
ledgerd pack install ref-domain-1.0.toml              # the install: one event for each object, by the actor installer
ledgerd pack upgrade ref-domain-1.1.toml              # a higher version: only what is new or changed is sent
ledgerd pack remove ref-trade                         # its rules, fields and permissions retired; the rest kept and released
ledgerd pack list                                     # the packs, their state, and what each made
```

On an install, each goes through `scripts/ledgerd --name bugis`, with the pack file where you have it:
`scripts/ledgerd --name bugis pack install ref-domain-1.0.toml`.

- **A fault in the file, a missing requirement or a refused step** is said before anything is written (exit 4).
- **Installing the same file again changes nothing.**
- **The running service knows a pack's fields and rules at once,** with no restart. `tql status get` names the packs
  and their states.
- **`pack list` says who reviewed a pack** under `review`. A country's pack that nobody qualified has reviewed says so there.
- **A pack whose code begins with `ref-` is for tests.** `pack install` says so first, and asks when it runs on a terminal
  (`scripts/ledgerd` only says it). A real shop takes its country's pack: what a pack for tests made can't be handed over later,
  so a shop tried with one starts again as a new business:
  1. Install a second one beside it (`scripts/install` with another `--name` and `--port`), with the country's own pack.
  2. Bring in what you sell from your platform's file (`--kind products`) or as a list (`--kind items`), and the customers (`--kind parties`).
  3. Count the shelf, and open the stock with what each piece cost (`tql stock open`). Give the money you have in the set-up's answers.
  4. Sell in the new one from that day. Keep the old one to read: nothing is moved, and nothing is lost.
- **Singapore's pack is `packs/country/sg-1.2.toml`:** a shop's accounts, GST by date and its codes, `NR` for a business that isn't
  registered, and [the GST return](#the-gst-return).
  - Say first whether the business is registered. If not:
    `tql setting set --code tax.registered --value false --valid-from <first day>`. A line then needs no tax code: it is `NR`, with
    no GST. Every other code is refused, those without GST too (`ZR`, `ES`, `OS`): they belong in a registered business's return.
  - If it is, its number first and then the registration, both from the day it began, a past one too:
    `tql setting set --code tax.registration_no --value <number> --valid-from <day>`, then
    `tql setting set --code tax.registered --value true --valid-from <day>`. Each line names its code, and `NR` is refused.
    While it is registered, the number can't be taken away.
  - **Registered: install `packs/country/sg-papers-1.1.toml` after the Sales pack,** before your first sale with GST. On version 1.0 of
    Singapore's pack, first `ledgerd pack upgrade packs/country/sg-1.2.toml`: 1.0 can't say that you are registered, so the papers would stay plain. It brings the tax invoice, the
    receipt and the credit note with your GST number, and needs your address:
    `tql setting set --code tax.business_address --value "<address>" --valid-from <day>`. Without that pack a customer gets the plain paper,
    which shows no number and isn't what the tax authority asks of you: `document render` warns of it each time. No accountant has reviewed these papers.
    - The seller on them is the name you set the business up with. If you trade under another name than the registered one, look at that name first.
    - A party field `address` or `uen` you have already is kept, with what is in it, if its type and class are the same (`address`: text, personal;
      `uen`: text, public). Otherwise the install says what differs: rename yours first.
    - **After you leave GST,** what comes back of a sale with GST gets the plain refund, without your number. Ask your accountant what it needs.
  - **GST you paid before the registration** may be claimed in your first return, under conditions. The ledger doesn't work it out, and its reports
    show it as not claimable: keep those bills and ask your accountant.
  - **Charged GST while you weren't registered?** The tax authority wants what was collected wrongly: "you must remit the GST wrongly collected to
    IRAS". Ask your accountant before you give any back.
  - Until you say it, each line names its code and nothing asks whether you may charge GST.
  - The day can't be one with a paper on it, or before one. Set a registration as soon as the tax
    authority's letter is there, for the day the letter names: once something was sold on that day, it is too late for that day.
  - **Sold before you set it, though the letter names an earlier day?** Set it from the first free day, which the refusal names, and
    settle the GST of the sales between with the tax authority. The ledger doesn't work that out.
  - Setting again what holds already is answered as done and changes nothing.
  - GST is rounded once for the whole document, the tax authority's "subtotal method". `--value line` rounds each line's sum instead, which is
    neither of its two examples: three pens on one line are rounded once, not pen by pen. Ask your accountant first. To change it:
    `tql setting set --code tax.rounding --value line --valid-from <day>`, before the first sale with any day, afterwards from the day after the last one.
- **A pack left `installing`** (the install was stopped part-way) is finished by running the same install again, or
  taken back with `pack remove`.
- **An upgrade adds and never rewrites.** It makes what is new, sets a changed rule, calculation or permission again,
  and retires a rule or a permission the new version no longer has. It refuses to change a field, an account, a role
  or a table in place, or to drop a field that holds values. `--dry-run` shows its plan.
- **What you decided on a permission stays.** If somebody here was the last to change what a role may do, or to take it away, an upgrade leaves it so
  and says it under `kept`: who decided, when, what the pack would give, and the `tql permission set` that takes the pack's.
  - **A whole group you took away** (`group:sales`) doesn't come back as single commands of it.
  - **The other way round it can:** where a new version gives a whole group, a single command of it that you took away, or let only be proposed, is let
    through by the group. A lower limit of yours on the command holds. The upgrade says so first and opens a task. No command can be taken out of a group: take the group away and give its commands
    one by one.
  - **What stays wider than the pack's** comes first, and is a task: `tql task list`. Take the pack's with the command it names, or close the
    task and say why. Once you have closed it, the same question isn't asked again. The next upgrade closes it by itself where the
    permission is no longer wider. Only who sees the whole business finds it.
  - **Taking the pack's by the command it names is a decision of yours too:** a later change of the pack is told again, not made.
  - A company profile and the guided set-up are no decision of yours in this: a pack's new version changes what they gave.
  - The first installation of a pack sets its own permissions, also over yours: set yours again after it.
- **Removal is refused while anything uses what the pack made,** or while another pack requires it; it says what.
- **A setting you, or a profile, gave a value holds its pack too.** Take the value back:
  `tql setting unset --code customers.registry_valid_days`. From today the pack's default holds again. A setting that changes
  from a date takes `--valid-from`, today or later. What held before stays in the history, and a value set for a later day
  still comes: the answer names that day. Where the pack gives no default, the answer says so: what
  needs the setting is refused until it has a value.
- **A line's field that holds values, and a pack's measure that the business's own measure reads, stop a removal,**
  as a field that holds values in records does.
- **What removal keeps:** accounts, roles, rate tables, their rows and calculations stay as they are, no longer the
  pack's. A removed pack is not installed again.

## GST on what you buy

`tql stock receive --location LOC-BUGIS --supplier ORCHARD --line sku=TOTE,quantity=5,unit_cost=40.00,tax_code=TX`: the cost before GST, and the code of
what the supplier charged. The ledger adds the GST at the rate of the day the goods came: 18.00 at 9%, so you owe the supplier 218.00.

| Code | The supplier's paper | You are registered | You aren't |
|---|---|---|---|
| `TX` | a tax invoice with GST | claimed: boxes 5 and 7. The goods cost 200.00 | part of the cost: 218.00 |
| `ZP` | a tax invoice with GST at 0% | box 5, nothing to claim | the cost as it is |
| `BL` | GST the tax authority lets nobody claim | part of the cost: 218.00, in no box | the same |
| none | no GST on it | in no box, and the return counts it | the cost as you type it |

- **Name `TX` only when you hold the tax invoice, and say its number and day:** `--invoice INV-412 --invoiced-on 2027-04-02`. Its day decides in which
  return the GST is claimed, not the day the goods came: goods of 31 March with an invoice of 2 April belong to April. The rate stays that of the day
  the goods came: if the invoice has another, see below.
- **The invoice comes after the goods?** `tql stock invoice --receipt GR-000007 --invoice INV-412 --invoiced-on 2027-04-02`. Said again, the last one holds.
  Until then the GST counts on the day the goods came, and the return names the receipt. If that moves GST out of a return you filed already, the answer
  warns, and so does the return that has it now, with the day it counted on before: compare your copy, or it is claimed twice.
- **The same number on two receipts of a supplier** is taken and warned of: right for one invoice of two deliveries, wrong if it was typed twice.
- **The code was forgotten?** undo the receipt and record it again, both on the day the goods came:
  `tql event reverse --event GR-000007 --effective-at <that day>`, then `tql stock receive ... --effective-at <that day>` with the code, and with
  `--again GR-000007` if it had a delivery note's number. What was sold in between keeps its cost. Too few left to undo it? It is refused: then book the
  GST by hand with `tql journal post`. In a quarter you filed already, ask an accountant first. Ten came at 20.00, with GST of 9%, 18.00. What did you type?
  - **20.00, the cost before GST:** you owe the supplier 200.00 here, and 218.00 on the invoice. 18.00 to `GST-INPUT`, and 18.00 less on `RECEIVED-NOT-BILLED`.
  - **21.80, the cost with GST in it:** you owe 218.00 already, and the goods cost 18.00 too much. 18.00 to `GST-INPUT`, and 18.00 less on `COGS`. Touch
    `RECEIVED-NOT-BILLED` here and you'd owe 18.00 that nobody asks for. What is still on the shelf keeps the GST in its cost until it is sold.
  - Both ways add 200.00 to box 5 and 18.00 to box 7 yourself: the return names the entry, and puts it in no box.
- **The GST is rounded once for each code of a delivery,** as most invoices do. If the invoice is a cent off, the invoice counts: put the cent right by hand in the
  same way. The return names such entries.
- **Not worked out:** GST on imports (it is on the import permit, not on the supplier's paper), goods sent back to a supplier, and paying GST back that you
  claimed on a bill still unpaid after twelve months. Until you are registered, what you paid stays in the goods' cost, also after you register.

## The GST return

`tql taxreturn get --period 2027-01..2027-03` works out the F5 for whole months, twelve at most: each box exactly, and as you type it into the
form. `--box 1` lists the papers behind a box; they add up to it. An older shop first runs `ledgerd pack upgrade packs/country/sg-1.2.toml`.

- **It files nothing.** You file and pay with the tax authority yourself. No accountant has reviewed the return: check it before you file.
- **Keep a copy of what you filed** (`tql taxreturn get ... --output table > gst-2027-q1.txt`). A paper recorded later with a day in those months
  changes the figures, and Ledger doesn't know yet what you filed. Compare your copy with the return of today before you file the next one. What
  to do about a difference is the tax authority's rule, and depends on its size: ask it, or an accountant.
- **Read "Look at this before you file".** It names what stands in no box, with its papers: GST charged, or paid, before the registration or after it ended,
  a tax code the return doesn't know, another currency, entries made by hand on the tax accounts, papers without a code,
  and takings entered by hand on the sales accounts: those are in box 13 only. It also names goods received whose tax invoice nobody has said.
- **Goods you receive claim their GST where the line names a tax code** ([how](#gst-on-what-you-buy)). The return counts the receipts without one, with
  what they are worth: a supplier who charges no GST, or a code somebody forgot. Then you pay too much. `--box 5` names the supplier of each receipt, to
  compare with the invoices: the invoice's number and day, the supplier by code, with the name where the supplier is an organisation or you may read personal details.
- **What we do where the rule leaves a question.** We don't say that it is right for you:
  - a sale undone or refunded counts on the day that was done, also when its sale was in a return you filed;
  - a paper counts on its own day, although an earlier payment may count first: look at deposits yourself;
  - a refund after the registration ended, of a sale with GST, stands in no box, and is named;
  - GST charged or paid before the registration stands in no box, and each is named by itself;
  - goods given away, or taken for yourself, are not looked at: GST may be due on them, so ask an accountant;
  - box 13 is your sales with shipping, less refunds, and no other income;
  - a platform's fee counts on the day of its payout, goods you received on the day of their tax invoice, and
    on the day they came where nobody has said it. You need the tax invoice to claim either.
- **It is of the whole business:** the owner and the accountant read it. Who sees only some of the shops is refused, not shown a part.
- **Not worked out:** boxes 9 to 12 and 14 to 21, which it names with the reason, and what a last return (F8) asks for besides.
- **A registration that began or ended in those months** shortens the return to its own days. One that ended and began again makes two returns:
  ask for the months of each.

## Reports

A question of the reporting model is a read: it changes nothing, and it sees what its asker may see.

```
tql report query --measures amount_total --group-by account --period 2027-01      # each account's movement in a month
tql report query --measures amount_total --group-by account,party --period ..2027-01-31   # what each holds as of a day
tql report query --measures amount_in,line_count --group-by month --where "account = CASH"
tql report query --measures amount_in --group-by unit --unit-level 1              # units rolled up one level below the root
tql describe report query                                                         # the inputs, with examples
```

- **Measures of the journal:** `amount_total`, `amount_in`, `amount_out`, `quantity_total`, `quantity_in`,
  `quantity_out`, `line_count`. Money is in minor units, with its currency.
- **Groupings:** `account`, `account_kind`, `item`, `party`, `currency`, `document`, `unit`, `day`, `month`, `year`, and
  each of the business's dimensions by its own code.
- **A period in words** is worked out each time it is asked, with the business's own today: `this-month`, `last-month`, or
  `last:90d`, the 90 days that end today. A saved report keeps the words; the answer has the days they became.
- **Which lines an answer has:** those where something of what you ask moved within the asked days, and those with a value that
  isn't 0. A sum of 0 alone leaves no line out: a day on which two went out and two came back has its line, and so has a size
  that sold out in the period. A day on which goods only came in has none when you ask what went out.
- **A filter** is `account = CASH`, `channel in web, shop` or `day between 2027-01-05 and 2027-01-09`; several are
  joined by `;`. A value with a space, a comma or a semicolon is written in double quotes.
- **A posting says when it takes effect.** `tql journal post`, `tql hold post` and `tql event reverse` take
  `--effective-at`; without it the entry is of the moment it is recorded. A report reads an entry's day on the
  business's own calendar.
- **A field of the business's dictionary on a party or an item is a grouping too:** `--group-by party.grade`,
  `--where "item.brand = Acme"`. The record's fields are read as they stand on the last day of the period, or today
  while the period is running; the answer says the day in `fields_as_of`. A field of a class the asker does not hold is refused
  (exit 5), never emptied.
- **A measure that counts back, such as the sales of the last 4 weeks** (and `weeks_of_cover` over it), counts from the
  period's last day, or from today while the period is running. `window_to` and `window_words` say where it ended:
  `4 weeks to 24 December 2026`. A period wholly to come keeps its own last day.
- **A pack may bring measures** (`[[measures]]` in its file): a base measure over a column, or over a number field of
  the line, such as a cost. A measure needs the class of the field it reads: asked without it, the question is refused
  (exit 5), never answered with the hidden part left out. `tql measure list` shows each measure's origin.
- **A measure of the business's own** is arithmetic over those measures:
  `tql measure define --code avg_line --expression "amount_total / line_count"`, then `--measures avg_line`. It is a
  number rounded to its places (`--places`, 2 unless given). Money enters it in its currency's own units, by the
  row's currency (S$56.25, not 5,625 cents; a currency without decimals as it is), so a margin is
  `amount_out - cost_total`, with no hundred written into it.
  `tql measure list` shows every measure and grouping; `tql measure retire --code avg_line` retires one.
- **What a page calls it:** `--label "Average line"` with `measure define` or `field add`, at most 40 characters; without one
  the page makes it from the code. `--unit percent` writes a share, 0.67, as 67 %, with four places
  unless you give others: leave the `100 *` out of its expression. Another label alone makes no new version; another expression
  has no unit until you give it one.
- **A question can be saved and run again:**
  `tql report save --code cash-by-month --measures amount_in --group-by month --where "account = CASH"`, then
  `tql report run --code cash-by-month --period 2027-02`. It runs as whoever asks: their scope, their field classes.
  `tql report list` shows the saved reports, a pack's among them; `tql report retire --code ...` retires one.
- **A question the time limit stops returns nothing** (exit 1): a sum over part of the rows would be a wrong figure.
  So does a file read (`export entries`, `report render`, …): exit 1, "the time limit stopped it", and no file.
  Ask for a shorter period or fewer groupings.

## Imports

A file is brought in by steps: upload, map, preview, apply (M7, tasks 6a to 6d).

- **Upload a file:** `tql import upload customers.csv --kind parties` (or `items`, `opening_balances`). It answers
  with the batch, such as `IMP-000001`.
- **The file is read on your machine, not by the service.** `tql` sends its rows, in parts when it is large. The
  service keeps each row as the texts it was, the file's own name and the SHA-512 of its bytes. It never has the file,
  and the folders it lay in never leave your machine.
- **CSV in any common dialect:** a comma, a semicolon or a tab; quoted values; a byte-order mark; blank lines. The
  first row names the columns. Save a spreadsheet as "CSV UTF-8" first: other encodings are refused, not guessed.
- **Nothing is worked out from a value.** `00123` stays `00123`, and a value that begins with `=` is text.
- **Limits:** 200 columns, 100,000 rows, 10,000 characters a value. Split a larger file.
- **`tql import list`** shows the batches and how far each is. A batch whose upload stopped half way stays
  `uploading`: upload the file again.
- **Who may:** whoever may add master data (the owner, a manager). No history entry of an upload holds a value of
  the file, only which rows each part carried.
- **See what is proposed:** `tql describe import IMP-000001` shows each column with three sample values and the field
  proposed for it. A header is matched by the field's name or a common synonym ("Customer no." is the code). A header
  that matches nothing is left for you. The samples of a parties file are personal: they are shown to who holds the
  class `personal`, and the read is logged.
- **Map it:**
  `tql import map --batch IMP-000001 --proposed --columns "6:grade" --fixed "roles:customer"`.
  `--proposed` takes the proposal; `--columns` names a column's number and its field (`-` leaves a column out);
  `--fixed` sets a field for every row; several with a semicolon between them (`"roles:customer;note:from the old till"`).
- **A mapping is checked before it is kept.** A field that does not exist, a required field nothing fills, a field
  filled twice, and a column none of whose values fits its field (dates on a number field) are refused, each by its
  column and its field. The batch stays as it was.
- **A new field with the mapping:** add `--new-field "name=grade,data_type=choice,allowed_values=A|B|C"`. The field is
  added first, as `field.add` would, by you and under your own permissions; then the mapping. A mapping that would be
  refused adds no field.
- **Opening balances** are mapped as any file: the account, its SKU and quantity or its amount, and when they take
  effect, which no column gives: `--fixed "effective_at:..."`. `--on-duplicate update` is refused: an opening has
  no record to update.
- **An items file can only skip a SKU you already hold:** a variant has no update, so `--on-duplicate update` is
  refused for items.
- **A platform's products:** `tql import upload products.csv --kind products`, then `tql import map --batch IMP-000001 --proposed --fixed
  "source:web"`. Each product becomes one item, each size a variant. Type the same `source` for every file of that platform.
  - **No SKU, or one for all sizes?** Ledger makes the codes from the names (`LINEN-SHIRT-S`); the preview shows them. The orders and the inventory find each article by what the platform calls it.
  - **Two products of one title** can't be told apart in an order without SKUs. The preview names both under `products`: give one another title on the platform, or give them SKUs. For orders of the past, say which is which by hand: one answer holds for all orders by that title.
  - **Every time: products first, then orders.** Bring the product file in again whenever you have new products: new sizes are added. A changed title is said and not taken; a product gone from
    the file stays. Export all products together, not a few chosen ones.
  - **Bring in orders from the day you begin with Ledger, not older.** Old orders have the titles of their day, and another product may have that title now.
  - **A changed handle or a renamed size** looks like new goods. Ledger asks rather than make them twice, and shows the command to answer with; said of one size, a changed handle holds for all.
    Are they other goods after all? Map the file again with `--fixed "renamed:no"`: it holds for the whole file, so answer what was renamed first.
  - **An agent's answer isn't yours:** where a title stands for two products, or a SKU is new, only what a person answered or approved counts.
  - Vouchers are left out. A barcode that stands on several sizes is left out too.
- **A platform's orders:** `tql import upload orders.csv --kind orders`, the file as the platform exports it. The rows of one
  order make one sale, wherever they stand in the file. Beside the proposed columns the mapping says, for the whole file:
  - `source` (the platform's name) and `location`;
  - `tax_code`, when you are registered for GST; `shipping_tax_code` when shipping is taxed otherwise;
    `untaxed_tax_code` for lines the file marks as not taxable; `export_tax_code` for orders without tax, sent abroad;
  - which way to pay each of its words is: `method.card-payments:card` for "Card payments".

  All of them in one `--fixed`, a semicolon between two:
  `tql import map --batch IMP-000003 --proposed --fixed "source:myshop;location:LOC-HOME;tax_code:SR;method.shop-payments:card"`
- **Not registered for GST?** Say so once ([Singapore's pack](#packs)) and leave `tax_code` out. In a file over the day your registration began, the
  orders of before are booked and the others wait, with the reason: map the same file again with `tax_code:SR`.
  An order with GST in it although you aren't registered is left out and says so: switch the tax off on the platform.
- **Bring in the platform's own file, never one saved again from a spreadsheet:** that rounds the orders' ids (`5.12E+12`) and makes many
  orders one. Such a file is refused.
- **What becomes of an order:** paid, it is booked with the platform's own total, tax and shipping. Not paid yet or voided, it
  is `skipped`, with the reason. Its day is the day it was paid. Known already, it is a duplicate. Bring overlapping
  exports in as you like.
- **Cancelled and given back in full,** what is left of it is refunded, on the shelf again unless it was shipped. Cancelled
  with less given back, or changed since (another total, other goods), nothing is booked: a task asks a person, once. So it does for a
  part given back without a cancellation: the file doesn't say which goods it was for.
- **Read the preview before you apply it, above all of a file somebody else prepared.** It names who brought it in and who mapped it. Beside
  an order stands what you would be warned of if you recorded it by hand (sold for less than it cost, no cost yet, less tax than its codes
  give), and `warned` counts them. What a clerk has to ask for, a manager is only warned of.
- **An order with a tip,** or paid in two ways, can't be booked from the file: record it by hand.
- **The file holds your buyers' names and addresses.** Its samples and reasons are shown to who holds the class `personal`, and each look is
  logged. Its rows are deleted once all is booked; of a file with a fault they stay until it is put right, at most 30 days.
- **One file a shop:** the goods of a file leave one location. A file with till sales of two shops is refused, naming them.
- **An article without a SKU, or one SKU for all sizes:** the preview lists under `unknown_items` what nobody has named yet, each once, with
  how many orders wait for it and what it was sold at. Say which article of yours it is, by the letters beside it:
  `tql import answer --batch IMP-000003 --item 5f0c21ab --code SHIRT-S`. Then apply the file again. Later files know it.
  - The article has to be in Ledger first: bring in your items, then answer.
  - One SKU for several things is asked about by its words. If it is one article whatever its words are (a mug with a name on it), say so
    once: add `--whatever-the-words`.
  - `tql describe import IMP-000003` lists what a file still asks, also after some of its orders are booked.
- **Look at `answers_used`** in the preview: which article each of the platform's words was read as. A wrong answer sells the wrong size in
  every file. Put it right with the same command and `--replace`; what was booked stays, and an agent's change waits for your yes.
- **Type the same `source` every time.** An order that is there under another one is refused, and says which.
- **An order you reversed is not booked again** by a later file. If you mean it: `--fixed "reversed:again"`, or
  `--again S-000981` on the command.
- **An order that doesn't add up is not booked:** a task asks a person, once. A file whose tax was added on top of its totals
  is refused whole: Ledger records prices with their tax in them.
- **Shipping** goes to the account of `sales.shipping_account`: set it before the first sale with shipping.
- **A manager applies the daily file.** Its orders are of other days, so an agent may prepare and preview it, not apply it.
- **A platform's payouts:** `--kind payout_transactions`, the export of all transactions. Each payout becomes one record; rows
  not paid out yet are skipped. The file can't show whether rows are missing: compare the net the preview says with your bank,
  or give it, for a file of one payout: `--fixed "bank_net:119.45"`. A chargeback, a fee or a repayment is booked, and a task
  asks what it was. So is a row whose order Ledger doesn't have: bring in the orders file, and the row finds it. An order that was charged and
  given back whole before any file had it is not booked and not asked about. If it had been sent, its goods are missing: so bring in the
  orders before the payouts, and old orders too when the preview's note names some.
- **What a shop had sold before its first day:** give what the platform owed on that morning with the first day's money, `PLATFORM-CLEARING` among `money` and
  `[opening_cash]`: [the figures of its page added up](SHOP-ONLINE.md#once). The country's pack makes that account, so install the packs before the set-up. The first day is the day the shelf was opened (`tql stock open`, or the file of the first day's stock). An
  order paid on a day before it isn't booked by a file. Its row in a payout is booked without its fee, which was off that figure already, and
  asks nobody. Without that figure in the books, the payout's task asks for it, with the sum. What is given back of such an order later is asked about: [post it](SHOP-ONLINE.md#when-the-platform-pays-you).
  A payout paid before the first day is skipped: the bank's opening figure has it.
- **Money the platform gave back and the books don't have** opens one task a sale. Record the refund (`tql refund record`) and
  it closes itself. If no goods came back into it, the task says which journal to post; then the owner closes it.
- **Refunds you keep a list of:** `--kind refunds`, with the columns `refund` (its own id), `order`, `refunded_at`, `sku`,
  `quantity`, `restock` (yes or no), `method` and `amount`. A charge such as shipping is named by `line`, without a SKU. `refunded_at` is
  written `2026-12-22 14:03:11 +0800`. An id is one refund's for good: a list that begins at R1 again each month needs R1-JAN, R1-FEB.
  A refund you recorded by hand before is found by its sale and its amount, and isn't booked twice.
- **The stock of the first day,** once, in two files as the platform exports them: the inventory (`--kind stock_levels`, "all
  states"), then the products (`--kind stock_costs`), for what each costs. The items themselves come first (`--kind products`, or `--kind items` for a list
  of your own). With `--fixed "source:web"` the rows are found by the platform's names, without a SKU. **With one place only,** the product file has quantity and cost: bring it
  in a second time, as `stock_levels`. What is
  sold already and not sent is left out; a list you made by hand needs no such column. Brought in again, what is there already is
  skipped: from then on it is a count. Until
  the second file the goods are worth nothing in the books and are listed: `tql stock uncosted`. Who applies the costs must
  see every shop.
- **Preview it:** `tql import preview --batch IMP-000001`. Each row is run as the command it becomes, as a dry run, as
  you: nothing is written. The answer counts the outcomes and lists the rows that would not be done:
  - `invalid`: a required cell is empty or a value is not one its field takes, named by its column and field;
  - `duplicate_of_row`: an earlier row of the file has the same code (or SKU), whatever its case;
  - `duplicate_of_record`: you already hold the code; it is skipped unless the mapping says `update`;
  - `done`: this row of this file was applied before with the same mapping;
  - `refused`, `forbidden`, `needs_approval`, `conflict`: the command's own answer, with its reason and rule.
- **The batch becomes `previewed`** once the last row has been looked at. Add `--dry-run` to look without marking it.
  A large file is asked a page at a time (1,000 rows); `tql` adds the pages up. If the mapping changes while it is
  previewed, `tql` stops: run it again. One page alone: `--after 1000 --limit 1000`.
- **The reasons of a file with people in it are personal** (parties, customers, a platform's orders): they may quote a value, so they are
  given to who holds the class `personal`, and the read is logged. Anyone else sees each row's outcome, column and field, and a note.
- **An item's rows:** the first row of an item code adds the item with that row's variant; the rows after it add
  their variants. The item is as its first row says. A later row is checked as the item with its own variant alone,
  so a refusal of the first row is not said again for the rows after it.
- **Apply it:** `tql import apply --batch IMP-000001`, after a preview. Each row is its own command, as you, with
  the row's key and the import as its source; a row that fails does not stop the others. The answer counts:
  - `applied`: added or updated now; `done`: applied before (by this file and mapping, or by this batch);
  - `skipped`: a duplicate of an earlier row, or of a record you hold when the mapping says `skip`; or nothing to book,
    with the reason; or somebody said no to it, or took its request back, and the answer says who;
  - `held`: waiting for an approval, with the request's number;
  - `failed`: a fault of the row's own, or the command's refusal, with its code, rule and reason.
- **The batch is `applied`** when every row is applied or skipped, else **`partly_applied`**. Fix what failed (the
  mapping, then a preview; or an approval) and apply again: rows applied before are not run again. A row the books
  refused, as an order whose goods were not there, is tried anew each time. So is one whose request ended with nothing decided, or
  was approved when the goods were gone: it is asked again, as a new request.
- **Apply again under another `--key`,** or leave it out. Under the old one the rows are booked, but the file's own record stays as
  it was, and what is left of it isn't deleted; the answer says so.
- **The same file twice changes nothing:** every row is `done`. The second batch's own steps are its record.
- **Apply has no dry run:** the preview is the dry run.
- **A batch applied may be applied again:** every row is `done`, nothing is run, the answer says `applied`. So a page
  sent again after a lost answer, or two applies at the same moment, record each row once.
- **Cancel before apply:** `tql import cancel --batch IMP-000001`, for a batch none of whose rows is applied yet. Every
  step after refuses it. A batch applied or partly applied cannot be cancelled: its rows are events; reverse each as
  any event.
- **A file's rows live only as long as they are needed.** A row that is applied is deleted at once, the others when the
  whole file is applied, or the batch is cancelled or closed. The batch, its counts and what became of each row stay.
- **Close what will not be finished:** `tql import close --batch IMP-000001` ends a batch that is `partly_applied`. The answer
  says how many rows were left undone, and why: they failed, or they wait for an approval, whose request goes on by itself.
  A file nobody has touched for 30 days is ended by the nightly job.
- **An import cannot do what its person could not:** each row is run as you. A person who may bring a file in but not
  add items sees every row of an items file fail, `forbidden`.
- **A file Ledger wrote comes back as it was** (M7, task 8b): an export writes a text a spreadsheet would run (it starts
  with `=`, `+`, `-`, `@`, a tab or a carriage return) behind an apostrophe, and the import takes that one apostrophe
  off. The price: a name that truly begins with an apostrophe and then one of those characters, such as `'=x`, loses
  its first apostrophe when imported. Write it with two (`''=x`).

## The accountant's file

```
tql export entries --from 2026-11-01 --to 2026-11-30 --file nov.csv                  # November's posted entries
tql export entries --from 2026-11-01 --to 2026-11-30 --account CASH --file cash.csv  # only those touching CASH
tql export entries --from 2026-11-01 --to 2026-11-30 --unit BUGIS --file bugis.csv   # only one unit's entries
```

- **What is in it:** each posted money entry whose day (its `effective_at`, on the business's clock) is in the
  period, one row a line. Pending and void entries are left out. A reversal is its own entry, filed under the first
  entry's document.
- **Its columns, in order:** `date`, `document`, `entry` (the event's number, as `tql event list` shows it), `line`,
  `account_code`, `account_name`, `description` (the reason the entry was written with; a redacted reason stays
  redacted), `debit`, `credit` (a plain decimal in the currency's own decimals, such as `59.00`; the sign picks the
  column), `currency`, `tax_code` (empty until a pack defines one), `unit`, `party` (its code only: a party's name is
  personal).
- **It balances:** each entry's debits equal its credits in each currency, and so do the file's totals. If an entry
  ever did not, no file is made and the answer names the entry ("does not balance"). That is a fault of Ledger: keep
  the database as it is and report it.
- **Narrowed to an account or a unit, it keeps whole entries:** each entry with a line on that account, with all its
  lines, so the file still balances. An account or unit you cannot see is refused, never answered with an empty file.
- **Who may export it:** a person with `journal-read`, such as the core's `accountant` role. It holds only what that
  person could read line by line.
- **Too many lines:** more than `LEDGER_EXPORT_MAX_ROWS` (100,000 unless set) are refused, "narrow the days or the
  accounts". A file is never cut.
- **The file is written once:** `tql` writes it only when its bytes match the answer's SHA-512, and never over a file
  that is there.
- **Spreadsheets:** UTF-8 without a byte-order mark, comma-separated, quoted where needed. A text that a spreadsheet
  would run as a formula is written behind an apostrophe ("A file Ledger wrote comes back as it was", under Imports).
- **Accounting packages:** the columns are Ledger's own. A mapping for a named package comes later; none is claimed
  before an accountant has checked one.

## Records files

- **`tql export records party --file parties.csv`** (or `item`, `accounts`): every party, item or account as it stands
  now, with the import's own column names, so the file imports into another business with `--proposed` alone. An
  items file is one row a variant, an attribute's column named `attribute.<name>`. A party merged into another, an
  erased party and a closed variant are left out; the answer says how many (`left_out`).
- **What you may not read is not in the file:** a field of a class you do not hold has no column, and the answer's
  `withheld` names it with its class, a variant's as `attribute.<name>`. The accountant's parties file has no name, phone or email.
- **A field marked `internal` or `cost` is told to nobody without that class,** an agent of yours included, which holds no class its own
  role lacks: not in a list, a file, a report's names, an event, or the samples and reasons of an import. Whoever may decide a held change
  sees it whole; an agent reads the request without those fields, and `withheld` names them.
- **Accounts have no import:** a second business takes them, with the fields, from the company profile
  (`tql profile export`, then `tql profile apply`).
- **`tql account list`** and **`tql record list --type party`** give the same rows without a file. More rows than
  `LEDGER_EXPORT_MAX_ROWS` are refused, never cut.

## Documents as PDF

- **`tql document render J-000123 --file j123.pdf`:** the journal as its voucher, on A4: the business's name, the
  number, the day (the business's), the status and the unit, the reasons it was written with, each line's account
  (code and name), its party (by code: a party's name is personal) or SKU, its debit or credit and currency, and the
  totals of each currency. A posted hold shows its posted lines; a pending or voided one, its hold's. A name too long
  for its column is cut, ending in "..."; a code, a SKU and an amount are never cut, only set smaller. A long journal
  runs onto pages, each with the table's head and "page n of m". The same document gives the same bytes, so a
  voucher can be checked against an earlier copy with a digest. Reading it needs `journal-read`.
- **A sale, an invoice and a refund print as the paper the customer gets:** `tql document render S-000001 --file
  receipt.pdf`. The Sales pack (from 1.2) brings a plain receipt, invoice and refund for every shop: who sells, the
  number and the day, what was sold in words, the total and its currency, when an invoice is due, how a sale was paid,
  and the sale or invoice a refund gives back, with its day. A country's pack puts its own before them. A shop on an
  earlier version gets them with `ledgerd pack upgrade` of the Sales pack.
  - **It can be added up:** a line is its quantity x its price, less a discount said under it; the lines make the
    subtotal; that less the order's discount is the total. With prices before tax, the tax is added above it; tax
    that is in the prices stands under it. The books keep each line with its share of the order's discount, so
    `document get` shows other figures by line.
  - **What was sold** is the item's name on that day, then its size and colour where the business has such fields. A
    field that not everybody may read is never printed.
  - **They are not tax invoices.** A business registered for GST in Singapore installs `packs/country/sg-papers-1.1.toml` too:
    - An invoice up to S$1,000 with GST is a simplified tax invoice, over it a full one. A sale is a receipt; one over S$1,000 to a customer
      whose address or UEN you have is a full tax invoice. A refund is a credit note. A paper with no GST on it, and one of a day before the registration, stays plain.
    - **A paper with a gap in it isn't printed.** A full tax invoice, and the credit note for one, need the customer's address:
      `party update` with the address, and the paper's moment as `--effective-at`. The refusal gives the whole command.
      The sale stands all the same. **You hear it when you book:** the answer of the invoice, the sale, the refund or the exchange warns that its paper
      waits, what it needs, and for a tax invoice by when it has to be issued: 30 days. **A slip in the address?** The same command again, with the right one: the paper shows it from then on. If
      you typed the wrong one without `--effective-at`, give the right one once more without it: else your next papers have the slip.
    - **A receipt can become a tax invoice:** a customer comes back and says they are registered. Give their address, and the sale over S$1,000
      prints as a tax invoice, with the same number. Take the receipt back.
      Both invoices, and a full one's credit note, need your own address too. A receipt, and what comes back of it, prints without it, and the answer says so.
    - Who may not see customers' names is told so (`template.field-hidden`), and asks somebody who may.
  - **One that was voided or undone** says VOID or REVERSED with the day, and keeps its number.
- **Fonts:** a document is drawn with the fonts of the fonts folder (`fonts/` in the install's folder; the setting
  `LEDGER_FONTS_DIR`). The install fills it once, while it holds no font, from `--fonts <folder>`, else from this
  machine's Noto Sans, Noto Sans CJK and Noto Sans Tamil (Debian and Ubuntu: `fonts-noto-core`, `fonts-noto-cjk`), with their licence
  (OFL-1.1). It never replaces or removes a font there. Each line is drawn by the first font, by file name, that has
  its characters, so Latin and Chinese can share one line. From a collection (`.ttc`), the Simplified Chinese face is
  taken when it has one (Noto's collection puts the Japanese face first).
- **A character no font has is refused, not drawn as a box:** "this document needs a font for Chinese; add one to
  the fonts folder", and no file. Put an open font that has it in the folder; no restart is needed.
- **Only open fonts:** a font in the folder is embedded, as a subset, in every PDF the ledger gives, so its licence
  must allow that: the OFL does. Keep each font's licence beside it.

## Reports as a page or a file

- **`tql report render cash-by-month --format pdf --file cash.pdf`:** a saved report as one A4 page: the business's
  name, the report's name (its code when it has none), the days ("December 2026, not over yet": it counts what is booked until its last day), what it is only of, and when
  it was made, on the business's clock. Its table has the groupings on the left and the measures flush right; money is in its row's
  currency's decimals, with thousands apart (JPY 1,500, SGD -1,234.56, BHD -1.500), and a share is a percentage: "over 99 %" where
  100 would not be true. A place and an item stand there by name, the code small beside it; a customer by the code only. A
  name is there only for who may read its list too (`master-data-read`: `tql account list`, `tql record list --type item`, `tql unit list`);
  anyone else has the codes alone, and a file without the names' columns.
  A measure not worked out for some rows is said under the table, with why. `--period 2027-03` asks it for another period, as `tql report run` does.
- **A question renders the same way:** `tql report render --measures amount_total,line_count --group-by party
  --where "account = SALES" --period 2027-02 --format pdf --file sales.pdf`. Its page is titled by its subject
  (`journal_line`); without a period it says "All days", those to come too. Give a saved report's code or a question's measures, not
  both; a saved report takes only `--period` beside its code.
- **One page, or it is refused:** a page holds about 43 rows, and its columns are set smaller to fit, down to 6
  points. A report that does not fit is refused, "ask for it with --format csv", and no file is written. A report
  whose answer came back in part (more rows than its `--limit`, 1000 unless given, 10000 at most) is refused as a page
  and as a file: a file never holds part of the rows.
- **`--format csv`:** the same rows as CSV, under the page's own heads. A place or an item has two columns, its code and its
  name; a share is times 100 under a head with `(%)`, and nothing is rounded. Money is a plain number in its
  currency's decimals, signed, with no thousands separator (`-1234.56`), so a spreadsheet adds it up; a count is a
  whole number. Text that would start a spreadsheet formula (`=`, `+`, `-`, `@`) is written after a `'`, as in every
  file of the ledger's. More rows than `LEDGER_EXPORT_MAX_ROWS` are refused, never cut.
- **The same answer gives the same bytes;** a page asked again later says when it was made. Reading a report as a
  page or a file needs `journal-read`, and it holds what its asker may see: their scope, their field classes. A page
  is drawn with the fonts of the fonts folder, as a document is.

## Set up a new business

A new business answers a few questions and is ready for its first sale (M7, task 7b): the currency, the first day of
trading, where stock is kept, where money is kept, the staff's roles, and the money in each place on the first morning.
What a shop does then, day by day, each command written out: [A shop's first day](SHOP-DAY.md);
and of one that sells on its own website: [An online shop's first day](SHOP-ONLINE.md).

- **On a terminal:** `tql setup` asks each question, the default in brackets (Enter takes it); a bad answer is asked
  again with why. The answers are written to `setup.toml`, the plan is shown, and you are asked before anything is made.
- **From a file:** `tql setup --answers setup.toml`. Check it first with `--dry-run`: the steps listed, nothing made.
  The file is TOML:

  ```toml
  [setup]
  format = 1
  currency = "SGD"
  first_day = "2026-12-14"
  money = ["CASH"]
  roles = ["manager", "staff"]

  [[locations]]
  code = "BUGIS"
  name = "Bugis shop"

  [opening_cash]
  CASH = "200.00"
  ```

- **From a script:** `tql setup --ask` reads the answers line by line from standard input and writes `setup.toml`
  (`--save <file>` for another name). It never writes over a file that is there. Without a terminal, `tql setup` alone
  is refused at once: an agent never waits on a prompt.
- **What it makes:** a unit and a stock account `LOC-<code>` for each place; a money account for each place money is
  kept; `SALES`, `OPENING` and the boundary accounts; and the money in each place, posted from `OPENING` at the start of the day
  before the first day. It is a company profile applied (see below), then the openings.
- **The roles are the core's own,** and nothing is made for them. `staff` is for whoever stands at the till: with the shop's packs
  it sells, refunds and exchanges at its place, and posts no journal and reads no balance. `manager` runs a shop.
- **With a shop's packs, in either order:** the set-up and the packs share accounts such as `CASH` and `SALES`. What is there
  is kept, and the answer says so, with what differs, such as whether it may go below zero. An account of the same code but
  of another kind or currency stops the set-up or the pack before its first step: nothing is made then.
  - Packs first, then `tql setup`: its places are locations of the stock pack at once, and it sets the settings the packs ask
    for that your answers settle.
  - Set-up first, then the packs, then the same answers once more: the second time it adds only what the packs brought.
  - What the packs still ask, and only you can say, is under `next` in the answer, each with its command.
- **Applied again,** the same answers make nothing twice. A step refused stops the set-up; fix the cause and run it
  again: it goes on from there.
- **Then:** bring in the items and the stock counted before the first day (`--kind opening_balances`, with
  `--fixed "effective_at:<the start of the day before the first day>"`; the set-up's answer gives the exact words), and
  add each person (`tql actor add`, `tql role grant`, `tql credential issue`).
- **Who may:** whoever holds the group `configuration` (the owner). An agent may ask the questions in conversation,
  write the answers file and show the dry run; the owner runs the set-up.

## A company profile: one branch's set-up for another

A business's set-up (units, dimensions, roles and permissions, accounts, fields, measures, saved reports, rate tables,
calculations and rules) can be saved as a profile and applied to another business, such as a second branch (M7, task
7a).

- **Save it:** `tql profile export --file bugis.toml`. The file is TOML you can read and keep. It holds the business's
  own set-up as it is now: not what the core or a pack made, no person, no customer, no entry. Packs the business has
  installed are listed under `[[requires]]`.
- **Apply it to another business:** install the packs it requires there first (`ledgerd pack install`), then
  `tql profile apply bugis.toml`. Each entry is your own command, under your permissions, each its own history entry.
- **Look at the file before you give it to somebody else.** It names your accounts, locations and units by their codes and
  names: an account named after a person carries that name along. It holds no text you typed into a setting, such as your
  tax registration number; it names those it left out, and applying it asks for the new business's own.
- **Check first:** `tql profile apply bugis.toml --dry-run` checks the profile and lists its steps; it makes nothing.
- **Applied again,** a profile makes nothing twice: every step is a replay.
- **It looks before the first step,** at what the business has and at each step that needs no other of the file: if one of them
  can't be made, nothing is. A step that needs another can still stop it part-way: the answer names the step, and what was made
  before it stays.
- **What names a field that is no longer there is left out of the file,** a calculation of a pack you removed for example, and
  the export names it. A pack is not removed while a calculation, a rule, a measure or a report of your own names one of its
  fields.
- **A step refused stops the apply,** naming the step (for example a role of the same code already there). The steps
  before it are made; fix the cause and apply the same profile again: it goes on from there.

## The stock of the first day

```
tql stock open --line location=LOC-BUGIS,sku=SHOE-38,quantity=10,unit_cost=26.00 --effective-at 2026-12-14T00:00:00+08:00
```

- **Open the stock before the first sale.** Everything below on goods without a cost is for when that did not happen.
- **Goods come in with their cost,** once for each variant at each location, against the opening balance account.
- **Goods counted before stock had a cost** are given theirs by the same command, with the quantity that is there; nothing
  moves. Until then a sale of them is recorded with a cost of 0 and a warning, and a task asks for the cost. `tql stock
  uncosted` lists them. A receipt of the same variant is refused until they have theirs.
- **What was sold before it stays at 0.** The answer says how many, and how much cost of goods is missing. An opening
  dated on the first day has the right quantities on every day, and is short of that amount in value until the sale. One
  journal puts it right from the day of the sale on: debit `COGS`, credit `OPENING`, with the missing amount, here 78.00:

  ```
  tql journal post --kind money --line account=COGS,amount_minor=7800,currency=SGD --line account=OPENING,amount_minor=-7800,currency=SGD --effective-at 2027-01-05T12:00:00+08:00 --key cost-of-shoe-38
  ```

  **If a period ends between the opening day and that sale,** say the year on 31 December, the balance sheet of that day lacks
  the amount in stock and in the opening balance, and no journal puts that right. Tell your accountant before you close the year.
- **A wrong cost for goods that were there** can't be taken back by `event reverse`. Before any of them is sold:
  1. `tql stock adjust --reason lost` for all of them: out at the wrong cost, to stock losses;
  2. `tql stock receive` at the right cost, from a supplier made for it;
  3. one money journal: the supplier's debt cleared, the loss taken back, the difference to the opening balance.

  Once some are sold, their cost of goods is wrong too: ask your accountant.

## A customer asks to be forgotten

**First print the papers you have to keep.** A tax authority wants tax invoices and credit notes for years (in Singapore at least five).
Print or save each one of theirs: `tql document render <number> --file <number>.pdf`. After the erasure they still print, with `[redacted]`
for the name and the address.

```
tql party redact --code P-0001 --reason "their request of 23 December" --dry-run
tql party redact --code P-0001 --reason "their request of 23 December"
```

- **Nothing of it comes back, so run it dry first:** the answer is the same, and nothing is done. Read `requests_closed`,
  the requests that wait and will be refused, and `reasons`, the reasons that will be emptied; `reasons_blanked` gives the
  events, to look at with `tql event list`.
- **What goes:** the name, phone, e-mail, personal fields, notes and proofs of consent of the party and of every party merged
  into it; and the same values wherever else they stand: in the rows of imported files, in requests, in follow-ups, in
  refusals, in tasks, and the whole reason of an event that names them. A request that still waits and names them is closed.
  The answer counts it all. The books stay as they are.
- **What stays, and the answer says so:** what the audit chain covers can't be changed, such as an event's key or a party's
  code. So use numbers for codes (`P-0001`), and write no names, phone numbers or e-mails in a reason or a key: the answer
  warns you when one looks like that. Which events they are is in the warnings of that one answer: note them.
- **Nothing is left to try a guess against.** An event keeps a digest of what was sent, to know the same request again. For the
  events about them the salt of it goes, so nobody with the database can test a name or a phone. The event of the erasure
  names them by number (`digests_emptied`); such a request sent again is known by its key, its command and who sent it.
- **How they are found:** by a phone or an e-mail that nobody else has, and by a personal field like a member's number (text with
  an `@` or five digits in it, not a day or an amount) that nobody else has. Everything else, such as a name, a note, a city, a
  birthday, or the phone of a couple, counts only where one of those or the party's code stands beside it.
- **The same person recorded twice,** by a file and at the counter: the answer and the dry run name the parties that have the same
  phone or e-mail, to who may see personal data; `same_contact` counts them. Erasing one leaves the other, and what both have stays where it stands. If it
  is one person, `tql party merge` them first, or erase the other too. A couple may share a phone, so nothing does it for you.
- **What is not found:** a name alone in a sentence. Two people may be called Tan.
- **Erased before this version (core migration 0080):** their name and phone are gone from the party, so nothing can look for
  them now. Look yourself at the requests and tasks of that time that name the party's code, and at files still open.
- **An erased party stays erased.** Who comes back is a new party, with a new code.
- **Older backups still hold them.** After you bring one back, erase again who was erased since. List them before you replace
  the record, or from a newer backup: `tql event list --limit 1000 --fields seq,command,result`, and look for `party.redact`; the
  next thousand with `--after <the last seq>`.

## Backup and restore

```
scripts/backup --name bugis bugis-2026-12-05.dump      # an install's record, from its folder and its database's container
scripts/backup ledger-2026-12-05.dump                  # pg_dump (custom format) and its SHA-256 beside it
scripts/restore ledger-2026-12-05.dump ledger-restored # into a NEW server; refuses a file that does not match its SHA-256
```

- **On another machine,** `pg_dump --format=custom` as the schema's owner, and `pg_restore` into a new database owned
  by it, do the same.
- **After a restore:** run `ledgerd job run verify` and `ledgerd job run reconcile` before serving (on an install,
  through `scripts/ledgerd --name bugis`). Both must be clean.
- **The proof** is the drill, `verification/M6/T5-restore-drill.sh`: a week of a shop backed up, a damaged copy
  refused, the backup restored in a new server with every balance, document and event the same, and a new command
  following the last event.
- **A backup holds everything,** customers' phone numbers too, past every role and past the access log, and it is not
  encrypted. The file is readable by its owner only. Keep it on an encrypted disk, or encrypt it before it leaves the
  machine, for example `gpg --symmetric bugis-2026-12-05.dump`, and delete old ones.
- **Keep backups off the machine,** and try a restore before you need one.
- **The install's folder goes with the backup:** its `secrets/page` is the approval page's key, which the database's
  backup does not hold.

### Your computer is lost: what you need, and the one command

You need the newest backup (`bugis-2026-12-05.dump`), its `.sha256` beside it, and the approval page's key
(`secrets/page` of the old install's folder). Keep all three off the machine. On the new one, with Docker and this
repository:

```
scripts/install --from-backup bugis-2026-12-05.dump --page-key page --name bugis
```

- **It checks before it changes anything:** the file against its SHA-256, the chain of every event, and every balance
  against its entries. If one doesn't hold, it stops, and what was there is as it was.
- **A backup of an older version** is brought up to this one. One of a newer version is refused: install that version.
- **The owner gets a new credential,** in the install's folder, and the old ones stop working. The other people's and
  agents' keys work as before; the last lines say whose, and the one command that ends them all.
- **Was the computer stolen?** Add `--stolen`, and leave `--page-key` out: no key but the owner's new one works, and
  everybody enrols again for the approval page, before the shop serves anyone. On a shop that runs, the same with
  `scripts/ledgerd --name bugis credential reset-owner --stolen`.
- **Without the page's key** everything else comes back, and people enrol again for the approval page.
- **What was done after the backup is not in it.** Look at the last event (`tql event list`) and enter what is missing.
- **It goes into a new install only,** never over a shop somebody has worked in.
- **The proof** is `scripts/tests/install_from_backup_test.sh`: a day's work, a backup, the machine lost, and the shop
  back with every event, and a new sale after the last one.

## Upgrading

- **An install:** back up (`scripts/backup --name <name>`), then run the same `scripts/install` again: it makes the
  image from the new build, migrates and replaces the service.
- **A shop with many articles, or with years of papers** (core migration 0113): deliveries, refunds, a customer's record, files and the nightly comparison no longer
  slow down with what the shop has. The upgrade makes ten indexes; tried with 200,000 papers and 840,000 lines of entries it took under two seconds
  and 31 MB. Nothing is written meanwhile, so upgrade after closing time.
- **"Stock on hand" of an old shop** (core migration 0114) starts from today's balances and no longer adds up every entry since the first day. It is
  right as long as the balances are. Each night compares them with the entries: when the last comparison found a difference or didn't end, the
  report says so in one line, on the page above the figures, and for a CSV in the command's answer (`doubt`). Then look at the tasks (`tql task list`).
- **Names in Tamil on an install made before 25 December 2026:** the fonts folder is yours, so an upgrade adds nothing to it. Once:
  `cp /usr/share/fonts/truetype/noto/NotoSansTamil-Regular.ttf ~/.ledger/<name>/fonts/` (Debian and Ubuntu: the package
  `fonts-noto-core`). It is used at once.
- **Stock in a report, for the manager of one shop** (core migration 0085): when goods had moved between shops, or were opened for
  two in one command, their stock report was wrong, and could show another shop's place; so was stock by unit, for everybody.
  It is right now, for past days too. `tql balance list` was right all along.
- **A night that failed** (core migration 0087): `tql status` forgot it within minutes, as the jobs that run every fifteen seconds pushed it out.
  It stays now until the job runs again. Look once after the upgrade. The runs of those jobs that did nothing go after 30 days, the failed
  ones after a year, up to a minute's work each night: the first nights clear what has gathered.
- **"Have you a 38?"** `tql stock list --item SHOE` (or `--sku`, a barcode too): every size at every place the reader sees, on hand, promised, free
  and on its way; `--location` alone: what lies there. Staff may, and their agents; it says no cost to anybody. For the assistant agent it comes with
  version 1.5 of the stock pack: `ledgerd pack upgrade`.
- **Two shops:** staff of one aren't told what the other has. To let them read it in words ("last one"), for an article they name:
  `tql setting set --code stock.other_shops --value true` (version 1.5 of the stock pack). An agent is never told. The guided set-up doesn't ask it.
- **Goods that came yesterday** (or in the month before): `tql stock receive ... --effective-at 2027-01-31T15:00:00+08:00`. The goods, their value and what
  you owe stand on that day, so its month's end is right. Never in the future. A loss takes the same: `tql stock adjust ... --effective-at`.
  - **What was sold in between keeps the cost it was sold at.** The answer says how many (`sold_since`), and their cost to who may read it. Where you
    sold more than the books had, before the delivery was entered, those stand at the cost known then. The delivery settles the difference on the day
    they were sold, or on its own day if that is later. The answer says so (`settled`).
  - **By staff it waits for approval** (version 1.5 of the stock pack; until you upgrade it, it does not). An agent's waits for its person.
  - A delivery or a loss that waited stands on the day it was asked, no longer on the day somebody said yes.
  - **Not a delivery of before you opened your stock:** what lay there on that day was counted by `tql stock open`, so it would be there twice.
  - A loss is checked against what lies there now, not on that day. Undone, a delivery goes back today, not on its day.
- **Goods sent and not arrived after 7 days** are a task of the shop they were going to, with what is missing: take them in, or write off what was
  lost. `tql stock late` lists them. Closed by hand while some are missing, it comes again after as many days. Another number of days:
  `tql setting set --code stock.transit_days --value 14` (version 1.6 of the stock pack; 7 without it).
  - After the upgrade look once: old ones all come the first night. More than ten for one shop are one task of that
    shop: it says how many, and `tql stock late` lists them.
  - **Sent to the wrong shop, or turned up at another:** `tql stock move --of SM-000012 --to LOC-BUGIS` takes it in there. Who sent it calls it
    back so. Nobody tells the shop it was meant for.
  - An arrival isn't undone. Taken in at the wrong place, move the goods on from there.
- **Closing a shop** (core migration 0088): it closes only when it is empty: no goods in it or on their way to it, no open count, no hold. The
  refusal names what is in the way. Before, goods in a closed shop could not be got out, and could still be sent into it.
  Its answer says how many of its invoices are not paid, and how many requests wait there: approved now, they are refused. What it had sent to another shop still arrives there, or at a third (`--to`); not back in the closed one.
- **What a closed shop has sold** (core migration 0112): any shop refunds or exchanges it, by the number on the receipt and with its own
  location: `tql refund record --of S-000012 --location LOC-BUGIS …`. The refund is that shop's paper, under its people's limits, whether the goods
  come back or not; without a location it is the owner's. Money back without the goods waits for that shop's manager above 20.00, as with any sale
  (version 1.4 of the sales pack).
  Whoever has such a number, or tries one, reads what that sale was: its articles and prices, not its customer and not its cost.
  **It lowers the sales of the shop that takes the goods,** and the cash is out of that shop's drawer: the shop that sold keeps its figures. Each such answer
  names the closed shop (`closed_unit`); to see a shop's own sales apart, leave out the refunds of a closed shop's papers.
  An invoice of it is paid to whoever takes payments for the unit above it, or to the owner; the payment stands in that unit, not in the shop where
  the money was handed over: count it there, or that shop's drawer is over by it. One nobody will pay is refunded, not voided: `--restock false` where
  the goods are gone.
- **A shop closed by mistake:** `tql unit open --unit SHOP-TAMPINES`, by who may close one: the owner. Nothing between is changed. Who had rights
  there has them again. An earlier paper of a closed shop is put right the same way: open it, undo the paper, close it again.
- **More than one install on a machine:** an install made or upgraded from 25 December 2026 on keeps its image under a name of its own,
  `tensorquay-ledgerd:ledger-<name>`. An upgrade gives that name to the new image, and the one before it
  is gone then: the way back is the backup, with the older version's programs. An install made before that day may have lost its image to
  another install's build: its service goes on, and `scripts/ledgerd` says that the image is no longer there. Upgrade it as above.
- **By hand:** stop the service, back up, replace the programs, `ledgerd migrate`, start the service.
- **A program older than the database refuses to start** ("the database is at schema version N, newer than this
  program knows (M)"),
  so an upgrade cannot be undone by starting the old program. To go back, restore the backup taken before the upgrade.
- **The rows of imported files go, for good** (core migration 0080). The upgrade deletes the cells of every row that is applied,
  and of files that are cancelled or applied whole; the batch, its counts and what became of each row stay. In the first night
  after it the job `clear-imports` ends every file nobody has touched for 30 days. Finish what you still need before you
  upgrade; the backup taken before it has the rows.
- **A report you saved under a pack's code stays yours** (core migration 0094). `ledgerd pack upgrade` keeps it, says so under `kept`,
  and gives the command that takes the pack's in its place. A measure of yours under a name the pack brings stops the upgrade
  before its first step, and says what to do.
- **Reports say less and say it better** (core migration 0094). A line whose values are all 0 because nothing in the period
  belongs to it is gone, for programs that read the answer too: `row_count` is smaller. The CSV file of a report has the page's
  heads instead of codes, and a column more for each place or item: a program that reads the file by its heads needs the new
  ones, or asks `tql report run`, whose names stay. The packs' labels come with `ledgerd pack upgrade`. With the fashion pack's
  1.1 a sell-through is what was sold of what was sold and is left, so that the stock a shop began with counts.
- **Limits and rules on an amount set before begin to hold.** Until M8 they did nothing on sales, invoices, refunds and
  payouts, though they were accepted. See them before you upgrade: `tql rule list` for the rules with the fact
  `amount_minor`, and `tql profile export --file now.toml`, where a permission with a limit has a line `limits`.
- **A program of your own that sells with a clerk's key gets no costs any more:** `cost_minor`, `value_minor`, `average_minor`,
  `unit_cost_minor` and `valuation` are left out of its answers. If it needs them, give its role `class:cost`.
- **A business whose guided set-up was run before 26 December 2026** may have people with the role `cashier`, which the set-up
  made then. That role can't record a sale, posts any journal at its shop without approval, so also money out of the drawer,
  and reads the balance of every account that belongs to no shop, such as wages. An upgrade changes no role of yours. For each
  of them, once: `tql role grant --actor mei --role staff --units BUGIS --key mei-staff`, then
  `tql role revoke --grant <its id> --key mei-cashier`; `tql grant list --role cashier` shows who holds it, with
  the ids. The set-up now names `staff` for the till; your answers file with
  the old word is read as if it said the new one. Whoever goes on with `cashier` at least takes the wide reading from it:
  `tql permission set --role cashier --resource group:master-data-read --scope location --key cashier-sight`.
  **The same holds for a role of your own:** a session sees as far as the widest of its read permissions.
  `group:master-data-read` at a location already reads every item, party and setting, so give it the scope you give
  `group:journal-read`; `permission set` warns when the two differ.
- **Take one command away from a role:** `tql permission set --role staff --resource command:stock.adjust --remove true`.
  - **Where the role has it by its group** (here `group:stock-losses`), that is refused: the role would still have it. Under `instead` stand the commands
    that do it; run them in their order: every other command of the group first, given as the group was, then the group away, and last the command
    itself, so that the history says what was taken away. What the role has by itself stays as it is, and is named. **A number a day** held for the
    group together; now each command has that number of its own. What a later version adds to the group, the role doesn't get by itself any more.
  - **Where the role has the command by itself as well,** that permission goes, and the answer warns that the group still gives the command.
  - **Who has another role as well** may still have the command by that one: the answer names them.
  - Taking away what the role hasn't got changes nothing, and the answer warns: look for a mistyped name.
- **What goods cost is told to who holds `class:cost`:** the owner, a manager, the accountant and their back-office agents. Staff
  and the assistant agent get the same answers without it; `tql describe <command>` lists such parts under `left_out`.
  Events (`tql event list`) are shown without it too; what is stored, and its hash, are whole. **Whoever reads the journal
  (`group:journal-read`) can work out costs:** the books are shown whole, by
  `tql document get`, on the page of goods received, in the reports by tax and in the tax return too. So can who reads the events of money journals.
  The answer to a command sent again leaves out the value of the stock (`valuation`) in the same way, and a task of the
  nightly comparison names the place of a difference without its amounts.
- **What a shop gives away waits for a person (Sales 1.4).** An earlier install gets it with `ledgerd pack upgrade`.
  - By staff or the back-office agent: a sale or an invoice that has given back more than 150.00 in all, credited or paid, over all
    its refunds and exchanges; more than 20.00 of it for goods that didn't return to the shelf; money that goes back by another
    way than it was paid; a discount of more than 20 % on a line, its
    share of the order's counted in. By staff: an invoice of more than 150.00 taken back whole.
  - An invoice whose payment you booked with `journal post` has no way it was paid by: each refund of it in money, by staff, waits. Record what
    customers pay with `payment record`.
  - By staff or any agent: goods sold for less than they cost. Who may read costs is told by how much; staff are not.
  - By any agent: `event reverse` of a sale, or of goods received, moved or counted. Its own journal it takes back alone.
  - A manager and the owner are warned, not stopped. `staff` record 20 refunds a day, and 20 exchanges, 20 voids, 20 payments
    undone and 20 refunds undone; a manager does the next. What a clerk's agent does counts in the clerk's number.
  - **In a clearance sale** a manager sells what goes for less than it cost, or approves each: a business can't switch off a
    pack's rule.
  - **A stricter bound of your own** stands beside the pack's:
    `tql rule set --code broken-over-5 --applies-to command:refund.record --effect approval --condition 'goods_not_back > 5.00' --roles staff`.
  - A role you gave `group:sales` yourself has no number a day. `tql describe <command>` lists what a rule may read (`facts`).
- **What goods cost is not moved unasked (Stock 1.3).** A sale under its cost waits, and every receipt moves that cost. An earlier install
  gets this with `ledgerd pack upgrade`.
  - By staff or the back-office agent: goods received at under half or over twice what they cost until now wait for a person. That is
    the cost typed on the last receipt somebody else made, or another person approved; where nobody else ever received them, on one's own first.
    Where nobody else may say yes, as in a business of one person, the owner's own yes to their agent counts: a price that moved for good is asked about once, not at every delivery.
    What a clerk's agent receives is the clerk's.
  - So does the first cost of goods that were counted without one and are sold out since. Where some are still there, `stock open` gives
    them their cost, for everybody. Goods new to the ledger pass: whoever receives them first sets their cost. Look at it.
  - A manager and the owner are warned, not stopped, at a receipt and at `stock open`. By any agent, `event reverse` of a receipt waits.
  - Staff are told that a cost is far, not how far. By trying more and more (`--dry-run`) they can still find about what goods cost.
  - **A yes is to every cost on the paper,** also to those the words don't name: read them all before you approve.
  - **What it doesn't stop:** a clerk alone can bring a cost down to about half, with one large receipt; two who receive by turns can bring it further.
  - **One key a person.** Where all share a till key, nobody is somebody else, and the first receipt stays the measure.
  - Goods sold under another article's number no rule sees. Count: that is the guard for it.
- **`group:audit` at one unit** gives the events of that unit only. Their numbers have no gaps in the whole business, so the
  reader can tell from them how much happens at the others, not what.
- **A role can have a limit on an amount:** the most one command of it may move, and how many a day.
  `tql permission set --role till --resource command:sale.record --scope unit --limits 'amount_minor:10000;currency:SGD;per_day:50'`.
  - **Say `--scope unit`:** without it the role gets the command in every shop. Where the role has the command's group in its own shops only, the
    answer warns, with the right line.
  - A sale, an invoice, a quote, a payment and a refund count with their total, tax in it and discounts off; an exchange with
    the goods given back, whatever is paid on top: 100.00 stops a swap of shoes at 120.00 for others at 120.00; a payout with its gross; goods received or lost with their cost; a journal with its lines.
  - A command in another currency is over the limit, whatever its amount.
  - A rule's bound on an amount (`--fact amount_minor`) counts the same way.
  - Goods lost, a void and a reversal count with what the goods cost. Who may not read costs is told that they are over the
    limit or the rule's bound, and not by what. Still, trying more and more pieces shows where the bound lies, and so about what
    one costs: give staff no limit in money on what is lost, but a number a day.
  - On a command that moves no money such a limit is refused. On a group the answer says for which commands it holds.
  - Who approves a held command keeps to their own limit too.
  - **Which limit counts:** within a role, a limit on a command goes before one on its group. Who has two roles may do what either of them allows,
    each in its own shops: a manager in one shop who is staff in another has the staff's limits there. A number a day counts what was done in the
    shops where that role holds. Goods moved straight from one shop to another count at both; an amount that lands in two shops counts whole at each.
  - Which inputs a command may have, and that it is only proposed, do not go before the group: take the group away for that (above, "Take one command away from a role").

## Who may do what, and somebody leaves

- **Who holds which role, and where:** `tql grant list`. Of one person: `tql grant list --actor mei`; who holds one role:
  `--role staff`; what has ended too: `--ended true`. Only who may give roles sees it.
- **Another role:** give the new one (`tql role grant --actor mei --role manager --units BUGIS`), then take the old one back
  with the id that the list shows: `tql role revoke --grant <id>`. It stops at once.
- **Somebody leaves, or a machine is stolen:** `tql actor disable --actor mei` first. It stops the person, every key of theirs and
  those of their agents, at once. Then, in peace, take back their roles by the list, and end their sign-in (`tql signin revoke
  --actor mei`). What they recorded stays, with their name.

## Something was typed wrong, or the line was lost

- **A sale, a delivery, a journal that should not be there:** `tql event reverse --event S-000003 --reason "typed twice"`, with the
  number on the paper. Goods, cost and money go back, and both entries stay to be seen. Without `--effective-at` it is undone
  today: last month's figures keep it. The answer says both days. Where some of the goods were sold since, what is left is worth what the
  other deliveries cost, and the rest goes to the cost of goods: the answer says so (`put_right`). Should the number be
  somebody's key as well, nothing is undone and the refusal names both.
- **The night's check says that what the books hold some goods at doesn't fit what is there:** it is left from something undone before
  Ledger put that right. Receive one of them at its usual cost and undo that (`tql event reverse`): the value is put right with it.
- **What was refunded, exchanged, paid or invoiced** has its own way back, and the refusal names it: `tql refund reverse`,
  `tql payment reverse`, `tql invoice void`.
- **No answer came back:** the command may be done or not. The error names its key: send the same line once more with
  `--key <it>`, and it is done once, whichever way the first went. The same line without the key would be a second sale.

## Employees

Don't keep employees' personal data in Ledger yet (a phone number, an address, leave, pay): every role that serves
customers could read it. The `employee` role is there for a later version. `party add` warns when it is given.

## Limits

Measured on a capped machine (PostgreSQL with 2 CPUs and 2 GB, `ledgerd` with 2 CPUs and 1 GB) with a shop of 20,000
item variants and a year of its sales (`verification/M6/T8-budgets.md`):

| | Measured | Budget |
|---|---|---|
| A sale, 95th percentile | 14 ms | under 300 ms |
| Commands a second, 16 clients at once | 193 | at least 50 |
| A read as of a date, 95th percentile | 7 ms | under 200 ms |
| The nightly verification of a year (209,366 events) | 0.9 s | under 2 minutes |
| `ledgerd`'s memory | 12 MB | under 300 MB |
| The database after a year | 664 MB | 0.5 to 1 GB expected |


- **One business has one writer at a time:** commands are recorded one after another, in order. Reads do not wait.
- **A request is at most 1 MiB.**
- **A statement of a command runs at most `LEDGER_STATEMENT_TIMEOUT`.**
