# Verification report: M8: a pack that is in main never changes

| | |
|---|---|
| Milestone | M8 |
| Task | Nothing stopped a change to the file of a pack that shops have installed |
| Cases | BLD-030 |
| Date | 28 December 2026 |
| Base | ``1db4c5b`` (main) |
| Verdict | PASS |

## What was wrong

A shop holds the digest of each pack's file it installed. The same version from another file is refused, so one word changed in a file that is in main leaves every shop that has it unable to install that version again. That a change is
a new version was a habit, and no check asked for it.

## What it does now

`scripts/check-packs` compares every pack with main, as this branch left it: a file that changed or went is named, and the way out is said (a new version). A version that isn't in main yet is free, and so are the packs for tests, which no shop
installs. It is a step of the whole check, and of the check of records alone.

## Evidence

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/pack-files.red.log` | 7 fail on main's sources |
| Green | `evidence/pack-files.green.log` | 7 pass, none fails |
| Breaks | `evidence/pack-files-breaks-*.red.log` | 6 of 6 caught |
| A shop's whole life | `evidence/pack-files-walk.green.log` | every step holds |
| The whole check | `evidence/pack-files-workspace.green.log` | `check: all passed`: 2,332 tests pass, none fails, 6 are ignored; 3,530 break anchors, each on one line |

## Not done

- **A clone without main's history can't be checked:** the script says so and fails.

## Run it again

```
scripts/tests/packs_test.sh
verification/M8/pack-files-mutations.sh     # exits 1 when every break is caught
```
