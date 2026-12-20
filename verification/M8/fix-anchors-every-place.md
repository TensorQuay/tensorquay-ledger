# Verification report: the anchor check read only a break's first place

| | |
|---|---|
| Milestone | M8 Shop track (the fault is in `scripts/check-break-anchors`, cases BLD-012 and BLD-013, M4 and M5 task 1c) |
| Found | 20 December 2026: in task 5c's rerun of task 5a's break script, two breaks did not run, and the check had passed |
| Date | 20 December 2026 |
| Verdict | **Passed.** The tool tests pass (71 of 71); the fix's 3 breaks and the anchor tool's 8 are all caught; the whole check passes |

## What was wrong

A break may change two places of its file: `breaks WHAT FILE TEXT BROKEN TEXT2 BROKEN2`. Its script runs it only when
both texts are there exactly once, and otherwise counts it as not run. `scripts/check-break-anchors` read the first text
only, so when later work changed the line of a second text, the check still passed, and the break was found dead only
when its script was run again. Task 5c's work changed the second place of two of task 5a's breaks, and that is how it
was seen.

The check also guessed the shape of a break from the number of its function's arguments. Five shapes are in use: the
common `WHAT FILE TEXT BROKEN` (128 scripts); the same with `file` in place of `src` (4); two places (3); one followed by
the tests to run (1); and the older `WHAT TEXT BROKEN`, whose file is the script's `src` (1).

## What was changed

- **The check reads each script's own `breaks()`**: the position of its file (`src` or `file`; none for the older form)
  and of each text it breaks (`from`, `from2`, ...). Every text is checked, by its own line, as the first one was. An
  argument that is not a text, such as a list of tests, is not read as one. A script with no function of its own takes
  the common shape, as before.
- **One break of the anchor tool's own script** (`verification/M4/fix-break-anchors-mutations.sh`, "the older form reads
  its file from the wrong place") pointed at a line this change replaces. It points at the line that does that work
  now, with the same break.

With the fix, the check reads 1946 places in every break script of the repository, each found on exactly one line.

## What it must do

| Test (`scripts/tests/tools_test.sh`) | Red | Green |
|---|---|---|
| BLD-012 a break of two places is accepted when both are there once | passed | passed |
| BLD-012 a break whose second place is gone is named | **failed** (it was accepted) | passed |
| BLD-012 the tests a break names after its texts are not read as a text | (added with the fix) | passed |
| Every earlier tool test (68) | passed | passed |

- **Red:** `evidence/fix-anchors-every-place.red.log`: 69 passed, 1 failed, before any change to the check.
- **Green:** `evidence/fix-anchors-every-place.green.log`: 71 of 71.

**Two notes on the tests, said plainly:**
- The two tests of two places were first written with no `breaks()` of their own. The first green run failed on one of
  them, because a script with no function takes the common shape of one text. They were given the function every real
  script of two places has (`from2`, `to2`). The red run stays valid for them: the old check read the fourth word of
  every break of that shape whatever the function said, so it accepted the second place's absence the same way.
- The guard on the tests argument came from the fix's first, simpler version, which read every other argument as a text
  and named 23 breaks of `verification/M8/T2c-moved-mutations.sh` whose fifth argument is their tests. It was never
  committed; the test keeps it from coming back.

## Breaks

`verification/M8/fix-anchors-every-place-mutations.sh`, run on the fixed check:

| Break | Caught by |
|---|---|
| only a break's first text is read | "a break whose second place is gone is named"; "every break of every script finds its text once" |
| every other argument read as a text, the tests too | "the tests a break names after its texts are not read as a text"; "every break of every script finds its text once" |
| the file's position not read from the script | "the older form of a break, without a file, reads the script's src"; "every break of every script finds its text once" |

Evidence: `evidence/fix-anchors-every-place-mutations.red.log`. The first run of the series, before the fix was staged,
lost the fix after its first break: the script restores the tool from git's index, and the fix was not yet in it. The
fix was staged and the series run again; the log is of the second run.

The anchor tool's own script (`verification/M4/fix-break-anchors-mutations.sh`), with its break re-pointed: 8 of 8 caught (`evidence/fix-anchors-rerun-M4-fix-break-anchors.red.log`).

## The whole check

`scripts/check`, run by the commit's own hook: all passed.
