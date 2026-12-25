# Verification report: M8: breaks that were caught before run again in minutes

| | |
|---|---|
| Milestone | M8 |
| Task | running the older break series without asking every test of every break |
| Cases | BLD-027 (`scripts/tests/break_again_test.sh`) |
| Date | 25 December 2026 |
| Base | `b8f7e85` (main, who the set-up puts at the till) |
| Verdict | **Done.** Red first, every break caught, the whole check passes |

## What was wrong

A break script runs all the tests it names for each of its breaks: that is right for new code, where every test that notices should be seen. Run again
because a later change touched the same line, it asked thousands of tests what one could answer. The record of the last run already says which.

## What was changed (scripts only; no break script changes)

- **`scripts/break-again <break script> [<words>...]`** reads from the newest records which tests saw each break, and asks at most three of them, one
  of each crate first. One that fails is enough.
- **Only every test together may say "missed".** A break that its few tests don't see, one that isn't run, and one without a record is run with all of
  them. A test that was renamed or taken away is not asked: its break goes to all at once.
- **At the end the same few tests run on the sources as they are.** The whole check has the others.
- **`scripts/capped`** gives the names in `LEDGER_TESTS` to a `cargo test`. A build, and any command without that word, runs as before.
- **The records of the first milestones count too:** they name neither their script nor their day, so a break is known there by its words.
- **Stopped half-way,** once or more often, it waits until the broken file is put back. Killed hard (`kill -9`, out of memory) it can't: the sources stay broken
  until the test under way ends. Its first lines say so.
- **What it can't tell apart it doesn't guess:** a script with two breaks of the same words is refused, and a break whose words a loop or a variable makes is said as not run.
- It chooses the breaks itself: 99 of the 173 scripts had no way to run a single one. New breaks are run by their script, as before.

## How much it saves

2,632 breaks stand in 173 scripts of the base, this change's own not counted; 2,447 have a record whose tests are still there. Of the other 185 nearly all are seen by
checks that are no Rust tests (the install, the guards, the tools): for those nothing changes. Eight have no record.

The same two breaks of `verification/M4/T8-tql-mutations.sh`, both ways:

| | Processors | Time |
|---|---|---|
| By their script, 25 December in the afternoon | 4 | 36 minutes, with whatever it waited for its turn |
| By `scripts/break-again`, the evening of the same day | 2 | 3 min 16 s (2 by the tests of last time, 0 by every test) |

One script only: how long all of them take together is not measured yet.

## Not done

- **The build after each break is as it was.** It is most of the time that is left.
- **The first test that fails is believed:** a test that fails for another reason, such as time, counts as having seen the break. So it was before.

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/quick-breaks.red.log` | the test on the scripts as they were: 13 of its 15 checks fail; the others ask that something is not done, and hold there too |
| Green | `evidence/quick-breaks.green.log` | 15 of 15 |
| Breaks | `evidence/quick-breaks-breaks.red.log` | 17 of 17 caught, in the tool and in `scripts/capped` |
| Older breaks | `evidence/quick-breaks-older.red.log` | two breaks of M4 run again by the tool, with the time |
| The whole check | `evidence/quick-breaks-workspace.green.log` | `check: all passed`, on main: 1,842 tests pass, none fails, 5 are ignored; 2,666 break anchors, each on one line |

## Run it again

```
scripts/tests/break_again_test.sh                # builds nothing
verification/M8/quick-breaks-mutations.sh        # exits 1 when every break is caught
scripts/break-again verification/M4/T8-tql-mutations.sh "a full page"
```
