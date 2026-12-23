# Verification report: M8: the README's first steps run as they are printed

| | |
|---|---|
| Milestone | M8 (the fault is as old as the README's section "Trying it") |
| Task | A stranger can try Ledger from a fresh clone (BLD-021) |
| Found | 23 December 2026, by copying the README's lines into a fresh clone, on `8ea0247` |
| Date | 23 December 2026 |
| Base | `8ea0247` (main) |
| Verdict | **Done.** Shown red first. Every break is caught: 6 of 6. The whole check passes |

## What was wrong

Every line after the first failed for anybody but us:
1. **The settings were never read.** `scripts/dev-db up` writes them to `.dev/db.env`; no line loaded that file, so `ledgerd` stopped with
   "the setting LEDGER_DB_HOST is missing".
2. **Nothing made the database.** With the settings read, `ledgerd` stopped with `database "ledger" does not exist`. Our tests make
   databases of their own, and an install makes its own too, so nothing noticed.
3. **The lines pasted in one go ran ahead of the service,** which had not started to answer.
4. **One name for two settings.** `scripts/capped` took the number of parallel jobs of a build from `LEDGER_JOBS`, and `ledgerd serve` takes
   from it which of the business's jobs it runs. Whoever gave the build two jobs, for a small machine, could not start the service. The
   new test found it, in its first run inside the whole check.
5. **Remarks behind the commands** are read as words of the command by some shells, zsh among them. Read, not tried.

## What was changed

- `scripts/dev-db up` makes the database `ledger`, which belongs to the schema's owner. A database server that runs already isn't changed.
- `scripts/capped` takes the number from `LEDGER_BUILD_JOBS`. `LEDGER_JOBS` is the service's alone, as `docs/OPERATING.md` has it.
- The README's lines read the settings and wait for the service; the remarks stand below them. `CONTRIBUTING.md`: the remarks too.

## What it must do

| Promise | Test, in `scripts/tests/tools_test.sh` unless named |
|---|---|
| the lines run as they are printed, in one go, and the balance list says S$40.00 | BLD-021: it takes them from the README |
| the number of a build's jobs is no setting of the service | BLD-021, run with `LEDGER_BUILD_JOBS=2`; BLD-006 in `guard_test.sh`, run with `LEDGER_JOBS=verify` |
| the database is there, and its owner's | `dev-db: the ledger's own database is there, and its owner's` |

BLD-021 changes two things: the port is a free one, and `cargo build` does nothing, as the check has built the programs before it.

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/first-steps.red.log` | on main's README and script: the two tests fail, the other 83 pass |
| Red | `evidence/first-steps-jobs.red.log` | the wrapper as it was: BLD-006 fails with the new name |
| Green | `evidence/first-steps.green.log` | all 85 pass |
| Breaks | `evidence/first-steps-breaks.red.log` | 6 of 6 caught |

## Not done

- **Tried on Linux with bash only.** Not on a Mac, and not in zsh.
- **The build itself** is not part of the test. A fresh clone was built on 23 December for the run in `end-to-end.md`.
- The other commands in the notes are not tested yet; a test for all of them comes with the list of requests that wait.
