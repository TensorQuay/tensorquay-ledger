# Verification report: the check builds `tql` before the fault-point tests that drive it

| | |
|---|---|
| Milestone | M7 Shared services: a fix of task 3's line in `scripts/check`, found while committing M8's design |
| Fix of | `verification/M7/T3-install-failures.md` (PCK-015 joined the check's fault-point stage in task 3) |
| Date | 16 December 2026 |
| Verdict | **Verified.** On a target with no `tql`, the fault-point stage now builds it and passes; without the new line the same target fails PCK-015, and `scripts/check` passes whole |

## The fault

- `scripts/check` runs the fault-point tests before the workspace's tests, because the fault points are built only for
  them. Since task 3 these include `ledgerd`'s `packs_interrupted` (PCK-015).
- PCK-015 runs the `tql` program that sits beside `ledgerd` in the target. `cargo test -p ledgerd` builds `ledgerd`
  and its tests, not `tql`: `ledgerd` may not depend on `tql` (`docs/design/DEPENDENCIES.md`, section 4).
- So the stage passed only on a target where `tql` had been built before, which the workspace's tests of an earlier
  run had always done. On a target without it the stage failed, whatever the change.
- **Found on 16 December 2026:** the commit of M8's design (documents only) was refused by the pre-commit hook:
  PCK-015 panicked at `packs_interrupted.rs:56` with "No such file or directory".

## What was changed

- `scripts/check`, the fault-point stage: `scripts/capped cargo build -p tql --quiet` before its tests, with a comment
  saying why.

## How it was verified

| Run | Target | Result |
|---|---|---|
| The fault-point test alone, without the new line | `target/debug/tql` and the `tql` executables in `target/debug/deps` deleted | PCK-015 FAILED: "No such file or directory"; 1 passed, 1 failed |
| The same, after the new line's build | the same target | 2 passed, 0 failed |
| `scripts/check`, whole, from the pre-commit hook | `tql` deleted first, as above | All passed |

The first row is the break: the line taken out fails the stage on such a target, so the line is what makes it pass.
