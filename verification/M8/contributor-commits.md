# Verification report: outside contributors' commits, and the sign-off

| | |
|---|---|
| Milestone | M8 Shop track: version 1 (the founder's direction of 17 December 2026: extensions from outside contributors) |
| Task | The commit rules a contributor meets: the project's identity asked only in a maintainer's clone; every commit signed off by its author under the Developer Certificate of Origin; a pull request's range checked for it; the check before publishing open to a signed-off contributor. Found on the way: the hooks' list of private names was never read in a worktree |
| Design | `CONTRIBUTING.md`, "Sign your work"; decision 0020, Consequences; `docs/DEV-RULES.md`, rule 12 and the guardrails table; cases BLD-004, BLD-010 and BLD-018 (`docs/design/test-cases/phase-0-foundation.md`) |
| Date | 17 December 2026 |
| Verdict | **Passed.** Red: 11 new cases fail on the tools as they are on `main`; green 74 of 74; 10 of 10 breaks caught, and the re-pointed older break caught; the whole check passed at the commit |

## Why

Until now every commit had to be made under the project's identity: the commit hook refused any other, and the check
before publishing failed on a history holding one. A contributor could not commit with the project's hooks, and a
merged contribution would have failed the check before the next release. The contribution notes ask every commit to
be signed off; nothing checked it.

## What was built

- **`.githooks/pre-commit`:** the project's identity is asked only when the clone says it is a maintainer's
  (`git config ledger.maintainer true`). A contributor's clone commits under their own name.
- **`.githooks/commit-msg`:** a commit is refused unless its message holds the line `Signed-off-by:` with its author's
  own name and address, as `git commit -s` writes it. The check comes last, so every older refusal keeps its words.
- **`scripts/check-signoff <base>..<head>`:** each commit of the range (merges aside) is signed off by its author;
  otherwise it names each commit that is not, and exits 1. CI runs it on a pull request's commits (next change).
- **`scripts/scan-secrets --publish-check`:** a commit by another identity passes when its author signed it off and
  its committer is the author or the project; that author's own address is then not counted among the history's
  e-mail addresses. An unsigned commit by another identity still fails the check.
- **Both hooks read the list of private names from the repository's common folder** (finding below).
- **Tests:** 20 commits of the guard tests that run with the hooks are now signed off. BLD-004 gains 4 cases (a file
  or a message holding a private name, in a clone and in a worktree); BLD-010 gains one (outside a maintainer's clone,
  a contributor's own identity is accepted); BLD-018 is new, 9 cases.
- **One older break re-pointed:** "any e-mail address is let through" (`verification/M6/T9-gate-mutations.sh`) named
  the e-mail line of the check, which now ends with the contributors' addresses; the anchor follows it.

## What it must do

**Red first** (`evidence/contributor-commits.red.log`): the new guard tests on the hooks and scan as they are on
`main`: 11 fail, each for want of the change (a private name taken in a worktree, in a file and in a message; a
contributor's identity refused; an unsigned commit taken; `check-signoff` not there; a signed-off contributor refused
by the check before publishing). The two private-name cases in a clone pass before and after: the list was always read
there. The case "and still refuses one its author
did not sign off" passes before and after: a guard for the breaks.

**Green** (`evidence/contributor-commits.green.log`): the guard tests, 74 of 74.

| Case | Result |
|---|---|
| BLD-004 a staged file holding a private name is refused (clone; worktree) | passes, both |
| BLD-004 a message holding a private name is refused (clone; worktree) | passes, both |
| BLD-010 a commit under another identity is refused (in a maintainer's clone) | passes |
| BLD-010 outside a maintainer's clone, a contributor's own identity is accepted | passes |
| BLD-018 a commit without a sign-off is refused | passes |
| BLD-018 a sign-off by someone else than the author is refused | passes |
| BLD-018 the author's own sign-off is accepted | passes |
| BLD-018 a range with a commit its author did not sign off is refused, naming it | passes |
| BLD-018 a range with a commit signed off by someone else than its author is refused | passes |
| BLD-018 a range whose every commit is signed off by its author passes | passes |
| BLD-018 check-signoff without a range is refused with its usage | passes |
| BLD-018 the check before publishing accepts a contributor's commit signed off by its author | passes |
| BLD-018 and still refuses one its author did not sign off | passes |

**On the public history:** the check before publishing, old and new, run on a fresh clone of the public repository
with this machine's list of private names: both "nothing found".

## Finding: the list of private names was never read in a worktree

Both hooks looked for the list at `.git/info/guard-deny`. In a worktree, `.git` is a file that points to the
repository, not a folder, so the test `[ -f .git/info/guard-deny ]` was false and the names were never checked, with
no word said. The check before publishing was right all along (it reads the common folder, case BLD-014), and no test
of the hooks used a worktree. Both hooks now read `git rev-parse --git-common-dir`.

What it could have let through: most changes of this project since the work moved to worktrees were made in one. Each branch not
yet merged, and the message of the commit waiting, were searched with the list: no line matches. The public history
was searched by the check before publishing, with the list, on a fresh clone of the public repository: nothing found.

## Breaks (`verification/M8/contributor-commits-mutations.sh`)

10 breaks, 10 caught (`evidence/contributor-commits-mutations.log`); the tests pass again once each is undone.

| Break | Tests that fail |
|---|---|
| the project's identity is asked of every clone, a contributor's too | 1 |
| the project's identity is asked of no clone, a maintainer's neither | 2 |
| a commit needs no sign-off | 3 |
| a commit signed off by anyone is taken | 2 |
| a range is taken whoever signed it off | 1 |
| a range with an unsigned commit passes | 2 |
| the check before publishing takes any other identity | 2 |
| the check before publishing refuses a signed-off contributor's own address | 1 |
| the commit hook reads the list of private names from .git/info, which a worktree does not have | 1 |
| the message hook reads the list of private names from .git/info, which a worktree does not have | 1 |

The first run of the breaks missed one: "a range is taken whoever signed it off" made no test fail, because no test
gave `check-signoff` a commit signed off by someone else. The case was added (BLD-018, the second range case); the run
is kept (`evidence/contributor-commits-mutations-1-missed.log`). Two breaks were added with the private-name fix.

The older break "any e-mail address is let through" (`verification/M6/T9-gate-mutations.sh`), re-pointed, was run
again with the rest of that file: 11 of 11 caught (`evidence/contributor-commits-m6-gate-mutations.log`).

## The whole check

`scripts/check`: run by the commit hook on this commit, which is refused unless it passes.

## Not in this change

The workflow that runs the whole check and `scripts/check-signoff` on every pull request, on GitHub's machines, follows
in its own change: the account that pushes needs GitHub's permission to change workflows. Until it lands, a
contributor's pull request is not checked by GitHub, and no contributor is invited.

## After merge

Each maintainer's clone sets `git config ledger.maintainer true` once; the clone's worktrees share it.

## Logs

`evidence/contributor-commits.red.log` and `.png`, `evidence/contributor-commits.green.log` and `.png`,
`evidence/contributor-commits-mutations.log`, `evidence/contributor-commits-mutations-1-missed.log`,
`evidence/contributor-commits-m6-gate-mutations.log`.
