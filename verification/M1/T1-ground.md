# Verification report: M1, task 1: ground (the crate-graph check and the development database)

| | |
|---|---|
| Milestone | M1 Walking skeleton |
| Task | T1 of `docs/design/m1-walking-skeleton.md` |
| Date | 24 November 2026 |
| Verdict | **Verified**, with the limits listed under "Not covered" |

## What was built

- `scripts/check-crate-graph`: reads the table of `docs/design/DEPENDENCIES.md`, section 4, and the real crate graph,
  and names every dependency between crates that the table does not allow, and every crate that has no row.
  A dependency of the tests counts too. `scripts/check` runs it.
- `scripts/dev-db up | down | status`: a PostgreSQL 18 for development and the tests, in a container of the
  developer's own, the image pinned by its digest. It listens on this machine only. It makes one long password for
  each of three roles (the administrator of the container, `ledger_owner`, `ledger_app`), keeps them in
  `.dev/db.env`, which only its owner can read and git ignores, and never shows them.
- `scripts/scan-secrets` now finds a password or token written out in capitals, as a settings file writes it.
- `scripts/tests/tools_test.sh`, run by `scripts/check`.

Decision record: `docs/decisions/0005-m1-technology.md`.

## What it must do

Cases DEP-001, BLD-011 and BLD-009 of `docs/design/test-cases/phase-0-foundation.md`.

| Case | Tests (in `scripts/tests/tools_test.sh`, or `guard_test.sh` for BLD-009) | Result |
|---|---|---|
| DEP-001 | 12 tests: the workspace as it is passes; the crates of the design wired as designed pass; refused, each by name: the command line using the kernel, the simulator using anything, a module using a module, a dependency upward, a dependency of the tests, the service using the simulator or the command line, a crate with no row, the shared services using the service; every bad edge is named, not only the first | Passed |
| BLD-011 | 19 tests: `status` before, `up`, the settings file and who can read it, its eight values, long passwords never shown, a password for each role, this machine only, every role asked for its password, each role signs in with its own, the service role has no special rights, PostgreSQL 18, a wrong password refused, `up` twice, `status`, `down`, `status` after, the settings kept, an unknown word, git ignores the file | Passed |
| BLD-009, widened | 2 new tests: a password in capitals and a token in capitals are refused | Passed |

## Run it again

```
scripts/dev-db up
scripts/tests/tools_test.sh
scripts/tests/guard_test.sh
verification/M1/T1-ground-mutations.sh
scripts/check
```

The tests need Docker. A developer's own settings, such as where Docker listens, go in `.dev/local.env`.

## Red: the runs before the code

| Evidence | What it shows |
|---|---|
| `evidence/T1-ground.red.log` | 29 of 30 tool tests fail: neither tool exists. The one that passes is "git ignores the settings file": that line of `.gitignore` had to go in before this run, for the reason under "What self-verification found", point 1 |
| `evidence/T1-secrets-capitals.red.log` | A password and a token in capitals are accepted by the commit hook: 2 tests fail |

## Green: the runs after the code

| Evidence | What it shows |
|---|---|
| `evidence/T1-ground.green.log` | 31 tool tests pass |
| `evidence/T1-secrets-capitals.green.log` | 43 guardrail tests pass |
| `evidence/T1-check.green.log` | The whole check, which now runs the crate-graph check and the tool tests |

## The tests were tested

| Evidence | What it shows |
|---|---|
| `evidence/T1-ground-mutation.red.log` | Six deliberate breaks of the two tools, six caught: the service may depend on anything; a crate with no row is let through; "and below" is not followed; the settings file readable by others; the service role given the owner's password; `up` printing a password. The tools are restored after each |

## What self-verification found

1. **A private file was staged.** The first run of the new tests left my own `.dev/local.env` staged for commit:
   `.dev/` was not yet in `.gitignore`. It was unstaged and the line added before anything was committed. The test
   "git ignores the settings file" now guards it.
2. **A test that passed with nothing there.** In the first red run, "down keeps the settings" passed although no
   settings file existed: it compared two empty results. It now requires the file.
3. **Sign-in tests that proved nothing.** The first passing run showed a wrong password accepted. The tests
   connected from inside the container to its own loopback address, which the image trusts without a password; so
   the tests of the right passwords were empty too. They now connect to the container's outer address. A new test
   opens a connection from this machine as each role and reads the server's first answer: it asks for a password
   every time.
4. **A gap in the secret scan.** Writing the settings file showed that the scan looked for `password=` only in small
   letters, and would have let `LEDGER_DB_APP_PASSWORD=...` through in a committed file or an evidence log. Tests
   first, then the fix.

## Screenshots

| Image | What it shows |
|---|---|
| `evidence/T1-ground.red.png`, `evidence/T1-ground.green.png` | The tool tests failing and passing |
| `evidence/T1-secrets-capitals.red.png`, `evidence/T1-secrets-capitals.green.png` | The two new guardrail tests failing and passing |
| `evidence/T1-ground-mutation.red.png` | The six breaks, each caught by name |
| `evidence/T1-check.green.png` | The whole check passing |

## Not covered

- The crate-graph check has one crate to look at today. Its rules are tested with made-up workspaces; the first
  real edge comes with the next task.
- "This machine only" is tested by where the container's port is published, and by what the server asks of a
  connection from this machine. No connection was tried from another machine.
- Inside the container, a process is trusted without a password. That is the image's own setting and is left as it
  is: the container holds nothing but the database.
- The development database runs with its protection against power loss switched off, for speed. It is for
  development and tests only; the settings of a real installation are designed with operations, in M6.
- The break "listen on every address" was left out of the deliberate breaks on purpose: it would have opened a
  port of a shared machine, even for a second.

## Environment

Base commit `5dc0d21` plus this change. Docker 29.8.1 (rootless), the image PostgreSQL 18.7, Python 3, Linux x86_64.
Runs captured on 24 November 2026; each log records its own time at its head.
