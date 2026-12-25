# Verification report: M8, fix: a test leaves the repository of the commit it runs in alone

| | |
|---|---|
| Milestone | M8 |
| Task | The scratch repositories of the tools' tests, when the whole check runs in a commit's hook |
| Cases | BLD-028 (`scripts/tests/guard_test.sh`) |
| Date | 26 December 2026 |
| Base | `47a3bba` (main, two shops and a warehouse) |
| Verdict | **Done.** Red first. The whole check passes |

## What it is

A commit hands its hook `GIT_DIR` and `GIT_INDEX_FILE`, its own repository and index. When the code hasn't passed the whole check in the last
two hours, the hook runs it; and `break_again_test.sh`, new since yesterday, made a scratch repository there with `git add -A`: into the index of
the commit. The commit was refused by the evidence's check, and the index held ten files of the scratch repository in place of 3,943. The working
tree was whole; `git reset` and `git add -A` brought the index back. Nobody had seen it, as a commit with a fresh check runs only the records.

## What was changed

- `break_again_test.sh` and `tools_test.sh` take the commit's variables out of their environment first, as `guard_test.sh` always has.
- BLD-028: every test script that runs `git init` has that line, and `break_again_test.sh` is run as in a commit: the index is as it was.

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/tests-in-a-hook.red.log` | with the two scripts as they were: three of the four new checks fail, the emptied index among them |
| Green | `evidence/tests-in-a-hook.green.log` | 92 guard tests, none fails |
| The whole check | `evidence/tests-in-a-hook-workspace.green.log` | `check: all passed`, on main: 1,851 tests pass, none fails, 5 are ignored |

The red run is the break: the line taken out is what BLD-028 asks for.
