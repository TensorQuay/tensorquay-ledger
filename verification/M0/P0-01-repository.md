# Verification report: P0-01, repository, build and guardrails

| | |
|---|---|
| Milestone | M0 Ground |
| Work package | P0-01 |
| Date | 24 November 2026 |
| Verdict | **Verified**, with the limits listed under "Not covered" |

## What was built

- A Rust workspace with a pinned toolchain and its first crate, `ledger-sim`, with one function, `version()`.
- `scripts/check`: the one check (format, lint, tests, guardrail tests, evidence audit).
- `scripts/capped`: starts a build or a test with a limit on memory and parallel jobs.
- `scripts/verify` and `scripts/term-shot`: capture a run as evidence, and make an image of it.
- `scripts/audit-evidence`: recomputes every hash in every manifest.
- Two hooks, `.githooks/pre-commit` and `.githooks/commit-msg`.

## What it must do

Requirement F-VE-6. Cases of `docs/VERIFICATION.md`, section 12:

| Case | Proven by | Result |
|---|---|---|
| BLD-001 The check on a clean tree passes | The whole check run | Passed |
| BLD-002 A commit while the check fails is refused | 2 guardrail tests | Passed |
| BLD-003 Code without its verification report is refused | 4 guardrail tests | Passed |
| BLD-004 Attribution lines, loose messages and private paths are refused | 3 guardrail tests | Passed |
| BLD-005 Changed, unlisted or untracked evidence fails the audit | 5 guardrail tests | Passed |
| BLD-006 The capped wrapper sets the limits | 2 guardrail tests | Passed |
| BLD-007 A captured run is whole, has no private path, an image and hashes; a "red" run that passes is an error | 5 guardrail tests | Passed |
| `version()` has three numeric parts | Unit test `version_has_three_numeric_parts` | Passed |

## Run it again

```
git config core.hooksPath .githooks
scripts/check
scripts/tests/guard_test.sh
scripts/capped cargo test --workspace
```

## Red: the runs before the code

| Evidence | What it shows |
|---|---|
| `evidence/P0-01-guardrails.red.log` | 8 of 19 guardrail tests fail: there are no hooks and no audit yet |
| `evidence/P0-01-build.red.log` | The unit test does not compile: `version` does not exist |
| `evidence/P0-01-audit-tracked.red.log` | The test added for the sixth finding fails alone: 20 passed, 1 failed |

## Green: the runs after the code

| Evidence | What it shows |
|---|---|
| `evidence/P0-01-guardrails.green.log` | 19 passed, 0 failed, with no error anywhere in the log (before the sixth finding) |
| `evidence/P0-01-audit-tracked.green.log` | All 21 guardrail tests pass, with the new one |
| `evidence/P0-01-build.green.log` | 1 unit test passed |
| `evidence/P0-01-check.green.log` | The whole check on the final state: format, lint, 1 unit test, 21 guardrail tests, the evidence audit, all passed |

## Screenshots

| Image | What it shows |
|---|---|
| `evidence/P0-01-guardrails.red.png` | The failing guardrail run |
| `evidence/P0-01-guardrails.green.png` | The passing guardrail run |
| `evidence/P0-01-build.red.png` | The compile error before `version()` existed |
| `evidence/P0-01-build.green.png` | The passing unit test |
| `evidence/P0-01-check.green.png` | The whole check passing |
| `evidence/P0-01-audit-tracked.red.png` | The one failing test for untracked evidence |
| `evidence/P0-01-audit-tracked.green.png` | All 21 guardrail tests passing |

## What self-verification found

Six faults were found by looking at the evidence, not by the tests passing:

1. The first guardrail tests could pass for the wrong reason: one step used up the staged change, so the next
   "refused" was only "nothing to commit". Each test now makes its own change.
2. The scratch repository's first commit was itself refused by the new hooks, which broke later steps. The hooks now
   start after that commit.
3. A run showed 19 passed while its log still held two set-up errors: two tests had passed with no code change
   staged. A refusal now counts only if it carries the guard's own message.
4. The image of a run coloured passing lines red when they contained words such as "refused". Colour now follows
   the result a line reports.
5. The capture tool wrote the temporary-directory marker twice in a path. Fixed.
6. The evidence logs were ignored by git, so a fresh copy of the repository would have held reports without their
   proof. The audit passed all the same, because it looked only at the files on this machine. The logs are now
   tracked, and the audit refuses evidence that git does not track. This one was built test first: the new test
   failed alone, then passed.

## Not covered

- `scripts/capped`, `scripts/verify` and `scripts/term-shot` were written before their tests, because they are what
  captures evidence. They have passing runs only (BLD-006, BLD-007), no failing run before them.
- The hooks run on the developer's machine. Nothing yet prevents a person from switching them off; there is no
  server-side check because the repository is not on a host.
- Private names are refused from a list kept on each machine, not from the repository.
- An image here is made from a log, not taken from a screen.
- No dependency has been added yet, so nothing is proven about third-party code.

## Environment

Base commit `49ae17a` plus this change. rustc 1.100.0, cargo 1.100.0, Linux x86_64. Runs captured on
23 November 2026 between 16:20 and 16:40 UTC (24 November, local time).
