# Verification report: M5, task 1c: breaks that still test

| | |
|---|---|
| Milestone | M5 Dictionary, rules, calculations |
| Task | T1c of `docs/design/m5-dictionary-rules-calculations.md` ("Task 1c in detail") |
| Cases | BLD-013 (new); BLD-012 on the repository as it is |
| Date | 4 December 2026 |
| Verdict | **Verified.** The anchor check now names a break whose line a later migration replaced. All 62 such breaks are re-pointed to the definition in force. Every break script they are in was run again: every break is caught (see "The runs"). Three tests that could no longer catch their break were found and fixed |

## The fault

- **A break on a migration changes the text of a function as that migration defined it.** When a later migration
  replaces the function, the database runs the later text. The break then changes nothing that runs, and no test can
  fail.
- **BLD-012 checked only that a break's text is found.** The M2 task 1 re-run of task 1b found seven such breaks. The
  new check found 62 in M1 to M4.
  - 15 of the 62 were made by task 1b's own migration 0023, the same day.
  - The rest were made by migrations 0005, 0008, 0009, 0011, 0012, 0020 and 0021.

## What was built

- **`scripts/check-break-anchors`.** For a break on a migration it finds the function the line is in, and names the
  break when a later migration of the same folder defines that function again: "`<function>` in `<file>` is replaced
  by `<later file>`, so the break changes nothing that runs". A line outside any function is left as before.
- **62 breaks re-pointed**, each script gaining a variable `Lnnnn` for the migration in force and that file in its
  restore list:
  - **44 automatically:** the same line is in the definition in force, in the same function.
  - **8 to `write_entry` in 0012:** the line had moved from `post_entry` to `write_entry`.
  - **11 with a new anchor,** where the newer definition rewrote the line. Each break does the same harm as before.
    Examples:
    - "an account may go below zero" now breaks `if not bal.allow_negative and short then`;
    - "a version may take effect before the one it follows" breaks its unique message line with `where false`, because
      the check's own line is word for word the same in the party and the item functions;
    - the chain breaks of M2 task 6, M3 task 4 and M4 task 5 break the verifier of 0023.
- **M1's break "a preview needs a key" retired.** The default in `serve.rs` was removed: since M2 task 4 the gate
  supplies a preview's key, and its own break covers that.

## What it must do

| Case | Test (`scripts/tests/tools_test.sh`) | Result |
|---|---|---|
| BLD-013: a break on a function a later migration replaces is named, with both files | `BLD-013 a break on a function a later migration replaces is named, with both files` | Passed (red before the code) |
| BLD-013: a break on the definition in force is accepted | `BLD-013 a break on the definition in force is accepted` | Passed |
| BLD-013: a break on a line outside any function is accepted | `BLD-013 a break on a line outside any function is accepted` | Passed |
| BLD-012 on the repository as it is: every break found once, in a definition in force | `BLD-012 every break of every script finds its text once` | Passed: 467 breaks |

## The runs

Every break script with a re-pointed break was run again (`evidence/T1c-rerun-*.log`). In all: **173 caught, 0 missed**, in 16 scripts. The four that needed a fix, or a clean run, were run once more, and their logs hold that last run.

| Script | Caught | Missed |
|---|---|---|
| M1 T4 functions | 12 | 0 |
| M1 T6 service | 11 | 0 (one retired) |
| M2 T1 parties | 12 | 0 (seven missed before this task) |
| M2 T3 owes | 7 | 0 |
| M2 T4 holds | 18 | 0 |
| M2 T5 documents | 9 | 0 (after the new test; the first run missed one) |
| M2 T6 history | 11 | 0 (after the test was fixed; the first run missed one) |
| M2 T8 redact, merge | 9 | 0 |
| M2 T9 property | 8 | 0 |
| M3 T1 tree | 14 | 0 |
| M3 T3 actors | 12 | 0 |
| M3 T4 roles | 12 | 0 |
| M3 T6 limits | 9 | 0 |
| M3 T8 world table | 6 | 0 |
| M4 T4 rules | 13 | 0 (the run on a clean tree, see below) |
| M4 T5 approvals | 10 | 0 (after the test was fixed; the first run missed one) |

## What self-verification found

**Three tests that could no longer catch their break**, found by the runs. Each is fixed, and each fix was shown to
fail with its break.
- **"The counter is read without its lock" (M2 task 5).**
  - Why it went quiet: the callers of `ker_011` and `ker_015` share their accounts, so they wait for one another on the
    balance rows before a document number is taken, and no test needed the counter's lock.
  - Fix: a new test, `ker_011_callers_on_separate_accounts_get_numbers_without_gaps`. Sixteen callers, each with
    accounts of its own, post at once. Without the lock it failed three times in three.
- **"The service role may write a reversing entry" (M2 task 6).**
  - Why it went quiet: its test counted entries as the service role with no scope. Since M3 task 5 that role sees an
    entry only within a scope, so the count read 0 whatever was written.
  - Fix: the test now sets the scope to the whole business and checks that the count sees the entries at all.
- **"An approver need not reach where the command lands" (M4 task 5).**
  - Why it went quiet: since M4 task 6 the check of where a permit runs refuses the same case, with the same exit code,
    and the test looked only at the exit code.
  - Fix: the reach check is kept as a second line of defence, and the test now asserts its own words.

**One run is not used.** While the first run of M4 task 4's breaks was going, I applied two breaks by hand to
migrations 0009 and 0011 to study the misses above. That run could have built with them. It was run again with
nothing else touching the sources, and the table holds the second run. The lesson: never change the sources by hand
while a break script is running.

## Not covered

- **Breaks on lines outside functions** (tables, checks, grants, triggers) are not checked for a later replacement. A
  later migration that alters such an object makes the same kind of quiet break. Next: a check of `alter table` and
  `drop`/`create trigger` of the same object, when one is first needed.
- **A break the tests can no longer reach for other reasons** (code made redundant, a test that stopped seeing) is
  found only by running its script again. The three found here came from running all 16 scripts that the re-pointing
  touched.
