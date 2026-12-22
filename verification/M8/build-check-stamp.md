# Verification report: M8, build: the code that has just passed the whole check is not checked again at its commit

| | |
|---|---|
| Milestone | M8 |
| Task | Build: the check's stamp (case BLD-019) |
| Date | 22 December 2026 |
| Verdict | **Done.** The first test was red before the change; the break series catches 9 of 9. The whole check passes |

## What it is

A change was checked whole three times: before its commit (the run kept as evidence), by the commit's own hook a minute later, and again before it is merged. The
second run read the same code as the first. It took about nine minutes, on a machine that builds one thing at a time.

`scripts/check` now keeps a digest of what it checked, in the worktree's own git folder, never in the repository. A commit whose code has that digest, less than
two hours later, runs only what the commit can still have changed: the breaks' anchors, the scan for secrets, the evidence. Anything else runs the whole check.
The check before a merge is not touched: it is made on another worktree, which has no stamp of this code.

- `scripts/check-whole`: the check as it was, unchanged.
- `scripts/check`: runs it and keeps the stamp; `--records` runs the three.
- `scripts/check-stamp`: the digest, and whether it is fresh.
- `.githooks/pre-commit`: asks for the one or the other.

**What the digest covers:** every file of the index and the compiler's version, but for a milestone's reports, evidence and manifest, its design (`docs/design/m*.md`) and the
decisions. The rest of `docs/design` stays in: a test reads the cases, and the crate graph's check reads its table. Both were found by looking, not by a failure; a test now
looks for any other reader of a record.

**When there is no digest:** a file that differs from the index, or one git doesn't know: then nobody can say what was checked, and the whole check runs.

**Why two hours:** a test can depend on the hour of the day. One did, on the morning of the same day (`T8b4-fashion-pack.md`).

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/build-check-stamp.red.log` | with the old hook: the code just checked is checked whole again. The other ten tests pass, as the old hook always runs everything: the breaks show what they guard |
| Green | `evidence/build-check-stamp.green.log` | the guard tests, 85 of 85, 11 of them BLD-019's |
| Breaks | `evidence/build-check-stamp-mutations.red.log` | 9 of 9 caught |

**The series took two runs.** The first caught 8 of 9: with one stamp for all worktrees no test failed, because the second worktree held other code. The test now gives both the same
code. A second break was caught by the wrong test; it was rewritten.

## Not tested

- A compiler that changes between the check and the commit: its version is in the digest, but no test changes it.
- A change outside the repository that the tests use (the database's image, the clock's zone): the two hours bound it.
