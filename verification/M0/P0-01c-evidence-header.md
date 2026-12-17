# Verification report: P0-01, correction: the head of an evidence log holds no private path

| | |
|---|---|
| Milestone | M0 Ground |
| Work package | P0-01, a correction found while reading the evidence of P0-02 |
| Date | 24 November 2026 |
| Verdict | **Verified** |

## What went wrong

`scripts/verify` replaced the repository's path, the home directory and the temporary directory in the output it
captured, but not in the command line it writes at the head of the log. One log of P0-02
(`evidence/P0-02-program.green.log`) shows a scratch directory there. That one is harmless; a home path in the same
place would have been refused by the commit hook, so nothing private was ever committed. The tool did less than
`docs/DEV-RULES.md` says it does.

## What was built

The command line at the head of a log now passes through the same replacement as the output.

## What it must do

Case BLD-007 of `docs/design/test-cases/phase-0-foundation.md`, with one more test:

| Test (in `scripts/tests/guard_test.sh`) | Result |
|---|---|
| BLD-007 the command line at the head of a log holds no private path | Passed |

## Run it again

```
scripts/tests/guard_test.sh
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/P0-01c-evidence-header.red.log` | The new test fails alone before the fix: 25 passed, 1 failed |
| `evidence/P0-01c-evidence-header.green.log` | All 26 guardrail tests pass |
| `evidence/P0-01c-evidence-header.red.png` | The failing run |
| `evidence/P0-01c-evidence-header.green.png` | The passing run |
| `evidence/P0-01c-check.green.log` | The whole check on the final state |

## Not covered

- The earlier log keeps its scratch path; evidence is not edited after it is hashed.
- The replacement knows three paths. A private path of another kind, written by a program into its own output, is
  still caught only by the commit hook.

## Environment

Base commit `bde9711` plus this change. Linux x86_64. Captured on 24 November 2026 at 01:54 UTC (09:54 local time).
