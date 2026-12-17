# Verification report: P0-01, the history rewritten before publishing, and the project's identity

| | |
|---|---|
| Milestone | M0 Ground |
| Work package | P0-01, on the founder's instruction of 24 November 2026: "Rewrite the local history to remove the lines" |
| Date | 24 November 2026 |
| Verdict | **Verified.** The check before publishing now passes |

## What was done

1. **A backup** of the whole repository was made outside it, and verified, before anything was changed.
2. **The history was rewritten**, once, with two changes to every commit and no other:
   - the lines of `.gitignore` that named a tool's own folder and file were removed from every version of that file;
   - the author and the committer of every commit were set to the project's identity, `TensorQuay <dev@tensorquay.com>`,
     the address by which a hosting service shows the commits as the team's account.
3. **The earlier history was removed from the repository**: its backup references, the reference log and the
   unreachable objects. It exists now only in the backup, which is not to be published.
4. **A guard was added** so that this stays true: commits made here must carry the project's identity
   (`.githooks/identity`), and the check before publishing reads the author and committer of every commit.

A rewrite does not run the commit hooks. Every commit kept its message, its dates and all its other files.

## How it was verified

| Check | Result |
|---|---|
| Number of commits before and after | 23 and 23, with the same messages in the same order |
| The files of the last commit, before and after | Identical: the same tree id |
| Authors and committers in the history | One: `TensorQuay <dev@tensorquay.com>`, 23 of 23 |
| Lines of the history that hold a listed name | None (4 before) |
| Commits of the earlier history still in the repository | None of 23 |
| Secrets in the history | None, as before |
| Evidence against its manifests, after the rewrite | Matches: no evidence file changed |
| The whole check | Passes: 44 tests, 41 guardrail tests, the secret scan, the evidence audit |

The id of every commit changed. `verification/COMMIT-IDS.md` lists the id each commit had and the id it has now,
because evidence captured before the rewrite names commits by their old ids and evidence is never edited.

## What it must do

Case BLD-010 of `docs/design/test-cases/phase-0-foundation.md`.

| Test (in `scripts/tests/guard_test.sh`) | Result |
|---|---|
| BLD-010 a commit under another identity is refused | Passed |
| BLD-010 the same commit under the project's identity is accepted | Passed |
| BLD-010 the check before publishing passes when every commit carries the identity | Passed |
| BLD-010 the check before publishing fails on a commit by another identity | Passed |

## Run it again

```
git log --format='%an <%ae> | %cn <%ce>' | sort -u
scripts/scan-secrets --publish-check
scripts/tests/guard_test.sh
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/P0-01d-publish-check.red.log` | Before the rewrite: the check before publishing fails on 4 lines of the history |
| `evidence/P0-01e-publish-check.green.log` | After it: nothing found |
| `evidence/P0-01e-identity.red.log` | The four new tests before the guard: three fail |
| `evidence/P0-01e-identity.green.log` | All 41 guardrail tests pass |
| `evidence/P0-01e-check.green.log` | The whole check on the final state |
| `evidence/P0-01e-identity.red.png`, `evidence/P0-01e-identity.green.png` | The failing and the passing test runs |

## What self-verification found

**The tests passed by hand and failed inside a real commit.** The first attempt to commit this change was refused by
its own hook: 19 of the 41 guardrail tests failed there, though all 41 had just passed when run directly. A commit
hands its author to its hooks through the environment; the scratch repositories of the tests inherited the real
author, and the new identity guard then refused their commits. The tests now clear those variables, as they already
did for the repository and the index. The run by hand had not shown it, because only a real commit sets them.

| Evidence | What it shows |
|---|---|
| `evidence/P0-01e-in-hook.red.log` | The guardrail tests run as a commit hook runs them, before the fix: 19 fail |
| `evidence/P0-01e-in-hook.green.log` | The same, after the fix: all 41 pass |

## Not covered

- The guard on identity is for commits made by the team on its own machines. A public repository will also receive
  commits from others, under their own names; those are welcome and are not what this guard is about. The check
  before publishing is for the first publication, when every commit is the team's.
- Reports and evidence written before the rewrite still name the old ids. The table of ids is the bridge.
- The backup holds the earlier history, with the removed lines. It must stay private.

## Environment

The rewritten history, from its first commit to `63927a4` as it was (now `ce64f06`), plus this change. Linux x86_64.
Captured on 24 November 2026 between 02:28 and 02:32 UTC (10:28 to 10:32 local time), as the head of each log records.

A correction: this report and the two before it first gave capture times that were estimated, not read from the logs,
and were wrong by up to fifty minutes. The logs were right throughout; the three reports were corrected in one change.
