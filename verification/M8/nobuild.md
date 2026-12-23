# Verification report: M8: a break that doesn't build is not caught

| | |
|---|---|
| Milestone | M8 (the fault is in the break scripts of M0 to M8) |
| Task | One rule in every break script, and a check that keeps it (BLD-020) |
| Found | 23 December 2026, with the way back from a backup: a break of M7 had counted as caught because the broken code did not build |
| Date | 23 December 2026 |
| Base | `f22d19b` (main); the tool tests and the try ran on `1eeeae0`, from which it differs in two documents only |
| Verdict | **Done.** Every script that builds was tried on a build that fails, on main's text and on the new one. The check's own breaks are all caught: 7 of 7. The whole check passes |

## What was wrong

A break script changes the code on purpose, runs tests, and counts the break as caught when one fails. Broken code that does not
build proves nothing about the tests. Of 157 scripts, 149 build something:

| What a script on main made of a failed build | Scripts |
|---|---|
| counted it as a failed test: **caught** | 67 |
| said "missed": the right end, the wrong word | 51 |
| said "not run", in every way it has of running its tests | 31 |

Two more holes of the same kind:
- **22 scripts rebuilt a program (`tql`, `ledgerd`) with its output thrown away and never looked whether that worked.** When it failed, the
  tests ran the program of the break before, and could fail for that one.
- **The last look could be blind:** after the breaks a script runs its tests once more, to say that the code is restored. In the newer
  scripts a build that failed there passed as restored.

## What was changed

- **One rule in all 149:** a failed build is said (`NOBUILD`, or cargo's own "could not compile"); the break is `NOT RUN`, it is counted with
  the missed ones, and the script ends as a failure. Every `cargo build` is looked at. A break shown by an install has its release
  built and looked at first. The last look takes a failed build as a failure. Done by a script that stops at a form it does not know; the
  difference was read for each form there is.
- **`scripts/check-break-anchors` asks each script for it** (BLD-020), and so does the whole check: a script that lacks a part of the rule is
  named with what it lacks.

## What it must do

| Promise | Shown by |
|---|---|
| in every script a failed build is `NOT RUN`, a failed test `CAUGHT`, and no failed test `MISSED` | `verification/M8/nobuild-try.py` |
| a script without the rule, or with a part of it, fails the check and is named | BLD-020 in `scripts/tests/tools_test.sh`: 8 tests |

`nobuild-try.py` runs the functions of each script as they are written, with a stand-in for cargo that fails to build, fails a test or passes:
508 tries. Nothing is built, so it takes seconds.

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/nobuild-try.red.log` | main's scripts: 132 of 508 tries are not as they must be, each on a build that fails |
| Green | `evidence/nobuild-try.green.log` | the scripts of this change: all 508 are |
| Tool tests | `evidence/nobuild-tools.green.log` | 83 tests pass, 8 of them BLD-020 |
| Breaks of the check | `evidence/nobuild-mutations.red.log` | 7 of 7 caught |
| The whole check | `evidence/nobuild-workspace.green.log` | `check: all passed`, on main: 1,663 tests pass, none fails, 1 is ignored; 2,282 break anchors, each on one line |

## Was any earlier evidence wrong?

One line. The scripts write the name of what failed under each caught break, and a failed build was written as "the build". That word was
searched in every evidence log of every milestone (`grep -E '^ +the build$' verification/*/evidence/*.log`): it stands under one break,
"the lost credential keeps working", in M7's two runs of `T11a-operator-mutations.sh`. That break was repaired with the way back from a backup,
and a test catches it. So no break was run again for this change.

The search can't see the second hole: a break caught by the program of the break before leaves no trace in a log. All older series are
run once more before version 1.

## Not done

- **31 scripts never check at the end that the tests pass again.** If a test failed on sound code, every break there would count as
  caught, so running a series once more doesn't show it by itself: each script's tests must first pass on the sound code. The run of
  all older series before version 1 does that first. They are, each `verification/<name>-mutations.sh`:
  `M5/T1-test-services`, `M7/T5g-money`, `M7/T8a-entries`, `M7/T8b-records`,
  `M7/T8c-voucher`, `M7/T8d-report-page`, `M7/T8e-files`, `M7/T9f-describe`,
  `M7/T9f-skill`, `M7/fix-page-origin`, `M8/H1-own-requests`, `M8/H2-second-press`,
  `M8/H3-refused-press`, `M8/H4-dry-run-decisions`, `M8/H5-committed-replay`, `M8/ONL-online-seller`,
  `M8/PCK-report-own-field`, `M8/T14d-connect`, `M8/T14d-skill`, `M8/T1a-key-valuation`,
  `M8/T1b-shop-small`, `M8/T2a-documents`, `M8/T2b-valuation`, `M8/T2c-module-seam`,
  `M8/T2c-moved`, `M8/T6a-customers`, `M8/T8a-measure-filter-window`, `M8/T8b1-pack-business-measures`,
  `M8/T8b2-variant-fields`, `M8/build-check-stamp`, `M8/fix-anchors-every-place`.
- **A break can also go blind** because later code keeps the same promise a second time. No reading of a script finds that; running all
  series once more does.
