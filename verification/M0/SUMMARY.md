# Milestone summary: M0, Ground

| | |
|---|---|
| Milestone | M0 Ground (`docs/design/DEV-PLAN.md`, section 4) |
| Closed | 24 November 2026 |
| Result of the exit test | **Passed**: the repository builds with one command and refuses a bad commit; a hand-written case runs and a wrong expectation fails; the simulator produces two tiny worlds and their answer keys |

## What the milestone had to show

"The repository builds; a hand-written case runs; the simulator frame produces two tiny worlds and their answer
keys." Its cases are the `BLD`, `RUN` and `SIM` cases of `docs/design/test-cases/phase-0-foundation.md`, section 3.

| Work package | Cases | State |
|---|---|---|
| P0-01 Repository, build and guardrails | BLD-001 to BLD-010 | All verified |
| P0-02 Cases and runner | RUN-001 to RUN-010 | All verified |
| P0-03 Simulator and answer key, first part | SIM-001 to SIM-005, SIM-007 to SIM-009 | All verified |
| | SIM-006 | Not in this milestone: it needs the command line (M4) |

## The reports

| Report | What it covers |
|---|---|
| `P0-01-repository.md` | The workspace, the one check, the commit hooks, the capped build wrapper, the evidence tools |
| `P0-01b-evidence-truth.md` | A log named green must record a pass, and a log named red a failure |
| `P0-01c-evidence-header.md` | No private path in the head of an evidence log |
| `P0-01d-no-secrets.md` | No secret and no secret-holding file can be committed; the audit of the whole history |
| `P0-01e-history-rewrite.md` | The history rewritten before publishing; the project's identity on every commit |
| `P0-02-case-format.md` | Case files in TOML, read strictly |
| `P0-02-runner.md` | One case run against a command-line program and judged |
| `P0-02-suite.md` | A whole suite, the report by requirement, the record checked as unchanged |
| `P0-03-answer-key.md` | The seeded random source and the answer-key ledger |
| `P0-03-worlds.md` | The calendar, the two tiny worlds, the planted cases |

## The state at the close

| | |
|---|---|
| Code | One crate, `ledger-sim`: the case format, the runner, the random source, the answer key, the calendar, the worlds |
| Tests | 82 tests of the crate and 41 guardrail tests, all passing in `scripts/check` |
| Evidence | Every run log and image is listed with its hash in `MANIFEST.sha256`, and the check recomputes them |
| Decisions | `docs/decisions/0001` to `0004` |
| Run it again | `scripts/check` |

## What the work itself taught

Kept here because each cost a correction, and each is now guarded:

- Tests can pass for the wrong reason. Since the first task, tests that pass on their first run are tested by
  breaking the code on purpose.
- Evidence can say the opposite of its name. The audit now refuses a green log that records a failure.
- A test of a hook must be run through a real commit, not only by hand.
- Times, counts and ids in a report come from the logs, not from memory.
- Reading the output finds what no test asks: a warehouse nobody used, a planted case that lost its turn, a kernel
  rule named after one trade.

## What M0 does not show

- Nothing of the product runs yet: no database, no service, no command line. The runner has been tried against a
  stand-in program only.
- The worlds hold journals only, and their commands are not yet arguments of the command line.
- The answer key has no holds, no versions and no history.

## Next

M1, the walking skeleton: the database, the service and the command line, with one command from end to end, and
case W1-001 (the hand-worked first day of the shop, through the command line, equal to the answer key). The plan is
re-estimated at the end of M1, as it says.
