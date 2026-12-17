# Verification report: a fix to the break scripts: every break can still be run

| | |
|---|---|
| Milestone | M4 (found during task 1; the stale breaks are of M1 to M3) |
| Date | 30 November 2026 |
| Case | BLD-012 (new) |
| Verdict | **Verified** |

## The fault

A break script breaks the code on purpose, one line at a time, to prove that the tests catch it. Each break names
its file and the exact text to change, and refuses to run (counting itself as missed) when that text is not on
exactly one line. When later work changes such a line, the break silently stops being runnable: its own task's
report still says it was caught, but running the script again would print "NOT RUN". Nothing looked for that.

Task 1 of M4 moved code and found eight of its own moved breaks this way, with a rough script of the moment. That
script also showed older breaks already stale, but it misread some of them.

## The fix

- **`scripts/check-break-anchors`** reads every break of every `verification/*/*-mutations.sh` the way bash does:
  - continued lines are joined;
  - simple variables are expanded, folders included (`$H/mod.rs`);
  - `\$` is read as `$` only inside double quotes;
  - both forms of `breaks` are understood: the current one with a file, and M1's older one, whose file is the script's
    `src`.
  It then names each break whose text is not on exactly one line of its file. It runs in the whole check
  (`scripts/check`, "break anchors"), so a change that leaves a break behind now fails the check, by name.
- **The breaks it found stale, re-anchored on the same faults in the code as it is now**: nine, in four scripts
  (M1 T5 four, M2 T1 one, M3 T3 one, M3 T4 three).
- **Where a break's text had become two or three identical lines, the duplicate became one definition**, so that one
  break now covers every place:
  - the live grant (not revoked, within its dates) was written out in three queries of `ledger-control`; it is now one
    `live_grant!()`;
  - "the version valid at a time" was in both record reads of the gate (parties, items); it is now one `version_at!()`;
  - the kernel's refusal and conflict were two identical blocks in the gate's `database()`; they are now one.
  These three changes change no behaviour, and the whole suite passes. Two more breaks pointed at the merged blocks
  (M1 T5 "a refusal comes back as invalid input", M2 T2 "a kernel conflict is not read as a conflict"), and they were
  re-anchored with them.
- **Not stale, though the rough script said so**: M1 T8's four breaks, M3 T3's sign-in log and M3 T6's lock. These are
  the escaped `\$` inside double quotes, which bash reads as `$`. T1's report is corrected.

## What it must do

| Case | Test (`scripts/tests/tools_test.sh`) | Result |
|---|---|---|
| BLD-012 | Every break of every script finds its text once, in the repository as it is (313 breaks) | Passed |
| BLD-012 | The older form of a break, without a file, reads the script's `src` | Passed |
| BLD-012 | Files named by variables, a folder, and a break over three lines are read | Passed |
| BLD-012 | A break whose text is gone is named | Passed |
| BLD-012 | A break whose text is on two lines is named | Passed |
| BLD-012 | Every stale break is named, not only the first | Passed |

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/fix-break-anchors.red.log` | Before the fix: the tool tests of BLD-012 fail (no tool) |
| `evidence/fix-break-anchors.green.log` | After it: all 39 tool tests pass |
| `evidence/fix-break-anchors-acc006.green.log` | ACC-006 with its journal where the agent's own grant reaches, passing on the code as it is |
| `evidence/fix-break-anchors-check.green.log` | The whole check, the new step among it |

## The tests were tested

| Evidence | What it shows |
|---|---|
| `evidence/fix-break-anchors-mutation.red.log` | Eight breaks of the tool, eight caught: a text on two lines let through; a text that is gone let through; a break over three lines not joined; a file named through a variable not found; only the first stale break named; the older form reading its file from the wrong place; a stale break not failing the check; an escaped `$` keeping its backslash |
| `evidence/fix-break-anchors-rerun-mutation.red.log` | The eleven re-anchored breaks, run again on the code as it is (the second run, after ACC-006 was made exact): eleven caught |

## Run it again

```
scripts/check-break-anchors
scripts/tests/tools_test.sh
timeout 1800 verification/M4/fix-break-anchors-mutations.sh
. .dev/local.env && scripts/dev-db up && timeout 3600 verification/M4/fix-break-anchors-rerun-mutations.sh
```

## What self-verification found

- **Running the eleven re-anchored breaks found a test that had stopped testing what it says.** "An agent may do more
  than its person" was caught by no test. ACC-006 gives the agent `agent-a` a role that posts journals and expects its
  journal refused, because its person (`staff`) may not. But the journal landed in RETAIL, where the agent's own grant
  (at SHOP-BUGIS) does not reach, so it was refused for where it landed, whatever the person may do. When task 4 of M3
  wrote the test there was no landing check and it was exact; task 5 added the check and masked it. The journal now
  lands in SHOP-BUGIS, so only its person can refuse it (`evidence/fix-break-anchors-acc006.green.log`); the second run
  caught all eleven breaks. The rule itself was never broken: the code always intersected.

- **The new tool misread a break of its own break script.** It first turned `\$` into `$` in every word, where bash
  does so only inside double quotes; an anchor in single quotes then went unfound. Now the escape is read by the quote
  it is in.
- **The test fixtures had no `breaks()` function**, and the tool first took a script without one for the older form;
  the current form is now the default, and the older form is tested on a fixture of its own.

## Not covered

- A break whose text is still there but no longer means its fault (code that moved its meaning elsewhere) is not
  found by this check. The re-run of a task's script, or the next break run near it, finds those.
