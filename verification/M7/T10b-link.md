# Verification report: M7, task 10b, part 3: the approval link, the skill and the install

| | |
|---|---|
| Milestone | M7 Shared services |
| Task | T10b-3 of `docs/design/m7-shared-services.md` ("Task 10b in detail", "T10b-3 in detail") |
| Cases | APR-013 to APR-015 (`docs/design/test-cases/phase-1-first-shop.md`, section 8); decision 0014, item 2; F-AG-6 |
| Date | 9 December 2026 |
| Verdict | Passed. 18 breaks of 18 caught (the first run); 136 of 136 in eight earlier scripts run again |

With this part, task 10b is done: a person decides a held command from the agent's link, on a phone or a computer,
through the proxy.

## What was built

- **`LEDGER_PUBLIC_URL`,** the ledger's https address:
  - `https://<host>[:<port>]`, a trailing `/` allowed; anything else stops the start (78), naming the setting;
  - with it, a held answer carries `approval_url`, at the first hold and when the held command is sent again;
  - over MCP the link is in the tool's envelope;
  - `tql` adds a line for a person: `approve at <link>`;
  - an enrolment link is whole.
- **The Ledger skill, at exit 3:** give the person the link; never open it; never ask anyone for a sign-in code.
- **The install:**
  - `secrets/page`, the page's key: 64 hexadecimal digits, made once, given to the service's container as a file;
  - with `--https`, `LEDGER_PUBLIC_URL`; without it, none;
  - the service's container carries a signature of its image, port and address, and is made again when one of them
    changes;
  - with `--https`, the owner's enrolment link in `owner-enrol.url` (0600): once, when the owner is not enrolled. It
    is never in the install's output.
- **`docs/OPERATING.md`:**
  - a new section, "Approve from a phone or a computer";
  - the setting `LEDGER_PUBLIC_URL`;
  - the page's key, in the folder and in the note on backups.

## What it must do

| Promise | Test | Result |
|---|---|---|
| APR-013: a held answer carries `approval_url` (the address, `/approve/`, the request's number): at the first hold, sent again with its key, over MCP; `tql`'s words show it; an enrolment link is whole; with no address, no link | `approval_page::a_held_answer_carries_the_link_when_the_address_is_set`, and every older test (no address) | Passed |
| An address of plain http, with a path, a user, a query, a space, port 0 or 99999, or no host stops the start; a trailing `/` is taken | `approval_page::a_public_address_with_more_than_https_and_a_host_stops_the_service` | Passed |
| APR-014: the skill gives the person the link, never opens it, never asks for a code | `agent_skill::the_rules_of_the_architecture_are_there` | Passed |
| The install makes the page's key once (64 hexadecimal digits, 0600) and gives it to the service as a file; with `--https` the service knows its address, and without it, it does not | `install_test.sh` (5 checks) | Passed |
| The owner's enrolment link is in the folder (0600), never in the output or in what Docker shows; a run again makes no new one and writes nothing | `install_test.sh` (3) | Passed |
| APR-015: the page answers through the proxy, by the hybrid exchange, with its headers; the owner's link opens through it, with the app's link. The client is not `tql`: the pinned PostgreSQL image's OpenSSL 3.5, on the install's network, trusting the install's root and nothing else | `install_test.sh` (3) | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo build -p ledgerd -p tql && scripts/capped cargo test -p ledgerd --test approval_page
scripts/capped cargo test -p ledgerd --test agent_skill
scripts/tests/install_test.sh
CARGO_INCREMENTAL=0 verification/M7/T10b-link-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T10b-link.red.log` | Before: the address not checked, and no link in a held answer (16 passed, 2 failed) |
| `evidence/T10b-link.green.log` | After: 18 of 18 |
| `evidence/T10b-skill.red.log`, `T10b-skill.green.log` | The skill's three lines: missing, then 4 of 4 |
| `evidence/T10b-install.red.log` | Before the install's part: 74 passed, 6 failed. The page through the proxy passed already: its routes came with part 2 |
| `evidence/T10b-install.green.log` | After: 81 of 81, with the check the breaks asked for |
| `evidence/T10b3-workspace.green.log` | The whole workspace, 892 passed, 0 failed |
| `evidence/T10b-link-mutations.red.log` | Eighteen breaks, eighteen caught (the first run) |
| `evidence/T10b3-rerun-*.red.log` | Eight earlier break scripts run again |

## The tests were tested

Eighteen breaks in `T10b-link-mutations.sh`, each caught (the first run):
- **The address and the link (9):**
  - plain http taken;
  - a trailing slash refused;
  - a user or a space in the host taken;
  - port 0 or 99999 taken;
  - the service not giving the gate its address;
  - no link at the first hold, or when the held command is sent again;
  - an enrolment link only a path;
  - `tql` not showing the link.
- **The skill (2):** the link not given; the agent let to open it and ask for a code.
- **The install (7):**
  - the key not made, or made again on every run;
  - the key not given to the service;
  - the address not given;
  - the address kept after a run without `--https`;
  - the owner's link made on every run, or printed.

**Eight earlier scripts were run again:** those with a break within ten lines of a change, and on code whose shape
changed.

| Script | Caught | Why again |
|---|---|---|
| M7 `T10b-signin` | 35 of 35 | its break on the enrolment link was re-pointed: the link is whole now |
| M7 `T9b-skill` | 15 of 15 | the skill's exit codes and its "Never" list gained a line each |
| M7 `T7c-install` | 36 of 36 | the service's step changed: its signature, the key, the address; its break re-pointed |
| M6 `T5-restore` | 4 of 4 | the answer to a held command sent again gained the link |
| M4 `T7-failures` | 9 of 9 | the service gives the gate its address beside its limit |
| M1 `T6-service` | 11 of 11 | the service's start reads one setting more |
| M3 `T5-scope` | 8 of 8 | a command's step carries the address beside the landing check |
| M4 `T8-tql` | 18 of 18 | `tql`'s words for a held command gained the link, beside the refusal's line |

The other breaks within ten lines of a change were not run again. Each is beside code that was inserted, on a line
that did not change:
- the replay's next branch: M1 `T5-gate`, M3 `T4-roles`, `fix-break-anchors-rerun`;
- M4 `T4-rules`, which is M3 `T5-scope`'s break, moved.

- **After each run:** no file was left broken.
- **The anchor check:** 1,331 anchors, each on exactly one line. Two earlier breaks were re-pointed to their lines as
  they now read: M7 `T7c-install` "the service is made again on every run", and M7 `T10b-signin` "the link shown is
  not its token".

## What self-verification found

- **A second client of the hybrid exchange was at hand:** the pinned PostgreSQL image is Debian 13, whose OpenSSL 3.5
  speaks `X25519MLKEM768`.
  - The test reaches the proxy with it from the install's own network, trusting the install's root, with no
    `tql` in the way.
  - It is the first check of the proxy's exchange by a client this project did not write.
- **Writing the breaks found one promise with no test:** that a run without `--https` takes the address away from the
  service. A check was added before the run, and the break was caught.
- **The publish check found a new e-mail address in the commit:** a test's address with a user in it,
  a user's name before the shop's own test host, reads as one. It is `https://mei@example.com` now, a reserved
  example. The break it
  catches ("a host with a user or a space is taken") was checked again on its own after the change, and is still
  caught. The commit was made again before anything was pushed.
- **The page's routes made APR-015 pass before the install's part:** the red run shows it, and the rest failed for
  want of the key and the link.

## Not covered

- **A phone that trusts the install's own authority:** a shop's phone must have `tls-root.crt` installed to open the
  page without a warning, and phones make that a few steps. A certificate from a public authority, for a name reached
  from the internet, removes them. It comes later, if a shop asks (decision 0014, item 1).
- **The gate's replay of an approval** (found in part 2): `tql approval approve` sent twice with one key gets a
  conflict. Written down for the gate.
- **The page in Chinese,** and a list of every request waiting for a person: later.
