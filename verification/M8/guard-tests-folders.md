# Verification report: M8: the guard tests leave nothing in the temporary folder

| | |
|---|---|
| Milestone | M8 |
| Task | what the tests leave on the machine they run on |
| Cases | BLD-026 |
| Date | 25 December 2026 |
| Base | `c042c77` (main) and the end-to-end run's breaks on it |
| Verdict | **Done.** Red first, the whole check passes |

**What was wrong:** the guard tests make scratch repositories with the project's hooks, 56 a run, and left them all in the temporary folder. Every
whole check runs them, so a developer's machine filled up: 12,439 such folders and 5 GB on one, all made since 13 December. Nothing in them is anybody's data.

**What was changed:** `scripts/tests/guard_test.sh` puts everything it makes, and everything the tools it calls make, into one folder, which goes at its
end, also when it is stopped half-way. After a KILL the folder stays; nothing can clean up then. Folders of earlier runs are not touched.

**Not done:** some of the tests of the crates leave `ledger-...` folders in the same place. They are a change of their own.

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/guard-tests-folders.red.log` | the guard tests as they were: both checks of BLD-026 fail, nothing else |
| Green | `evidence/guard-tests-folders.green.log` | every tool test passes |
| The whole check | `evidence/guard-tests-folders-workspace.green.log` | `check: all passed`, on main: 1,806 tests pass, none fails, 5 are ignored; 2,588 break anchors, each on one line |

There is no break script: the old line is the only way to break it, and red is that.

```
scripts/tests/tools_test.sh
scripts/check
```
