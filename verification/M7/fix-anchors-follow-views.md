# Verification report: the check of break anchors follows a view (case BLD-016)

| | |
|---|---|
| Milestone | M7 Shared services: a fix found by task 5c |
| Case | BLD-016, beside BLD-012 and BLD-013 (`scripts/tests/tools_test.sh`) |
| Date | 6 December 2026 |
| Verdict | **Verified.** A break on a view that a later migration replaces is named, as one on a function is. Run on task 5's script as it stood before I re-pointed it, the check names all seven breaks |

## The fault

A break script breaks one line on purpose and the tests must fail. `scripts/check-break-anchors` names a break that
can no longer do that. Since M5 (BLD-013) it names a break on a function that a later migration defines again: such a
break changes nothing the database runs, so "caught" or "missed" would mean nothing.

It did not look at views. Task 5c's migration 0043 replaced the view `reporting.journal_line` to add two columns.
Seven of task 5's breaks still pointed at the view in migration 0041. The check passed. I saw it only because I had
just written the replacement, and re-pointed the seven by hand.

## The fix

- The check finds the definition a migration's line belongs to: a function, or now a view
  (`create view` or `create or replace view`, up to the end of its statement).
- A break inside a view that a later migration of the same folder defines again is named, with both files.
- A line after a view's end belongs to no view. A view never defined again is left alone.

## What it must do

| Case | Test | Result |
|---|---|---|
| BLD-016: a break on a view a later migration replaces is named, with both files | `tools_test.sh` | Passed |
| BLD-016: a break on the view in force is accepted | `tools_test.sh` | Passed |
| BLD-016: a break after a view's end, and one on a view never replaced, are accepted | `tools_test.sh` | Passed |
| BLD-012 and BLD-013, as before | `tools_test.sh`: 53 tests | Passed |
| The repository as it is: 787 breaks, each found on one line of a definition in force | `scripts/check-break-anchors` | Passed |
| The real case: task 5's script as it was before the seven were re-pointed | By hand, below | Seven named |

**The real case, run by hand:** task 5's script with its seven view breaks pointed back at migration 0041:

```
break anchors: 23, 7 cannot be run as written
... 'a hold is counted as posted': reporting.journal_line in migrations/0041_reporting.sql is replaced by
    0043_report_fields.sql, so the break changes nothing that runs
... (six more, each named the same way)
```

## Run it again

```
bash scripts/tests/tools_test.sh
scripts/check-break-anchors
timeout 3600 verification/M7/fix-anchors-follow-views-mutations.sh
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/fix-anchors-views.red.log` | Before the fix: the new test fails, "it was accepted" |
| `evidence/fix-anchors-views.green.log` | After: 53 tool tests pass |
| `evidence/fix-anchors-views-mutations.red.log` | Four breaks of the fix, four caught |
| `evidence/fix-anchors-views-rerun-M4.red.log` | The breaks of the first fix of this tool (BLD-012), run again: 8 of 8 |

## The tests were tested

Four breaks of the check itself in `fix-anchors-follow-views-mutations.sh`, each caught by the tool tests:
- a view is not looked for;
- a line after a view's end is taken as the view's;
- a later definition of a view is not counted;
- anything in a migration counts as replaced.

The eight breaks of the first fix of this tool (BLD-012, `verification/M4/fix-break-anchors-mutations.sh`) were run
again: all caught.

## Not covered

- **Other objects a migration can replace:** a trigger, a policy, a table's constraint dropped and added again. No
  break points at one that was replaced; the check does not look.
- **A view dropped and made again under another name.** The check follows a name.
