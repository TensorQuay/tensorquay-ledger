# Verification report: P0-01, correction: an evidence log must tell the truth

| | |
|---|---|
| Milestone | M0 Ground |
| Work package | P0-01, a correction found while verifying P0-02 |
| Date | 24 November 2026 |
| Verdict | **Verified** |

## What went wrong

The commit of the case file format kept a file named `P0-02-check.green.log` as proof that the whole check passed.
That file recorded a failed run (exit code 1). The report had named its own check log before the log existed; the
audit rightly objected; and the result was not read before the commit. A failed run was filed as a pass.

## What was built

- `scripts/audit-evidence` now refuses a log named green that records a failure, and a log named red that records
  a pass. The name of an evidence file must agree with the exit code inside it.
- `scripts/verify` tells the audit which run it is capturing, so a report may name that run before its log exists.
  Any other evidence a report names must exist.

## What it must do

Case BLD-008 of `docs/VERIFICATION.md`, section 12. Requirement F-VE-6.

| Test (in `scripts/tests/guard_test.sh`) | Result |
|---|---|
| BLD-008 a log named green that records a failure fails the audit | Passed |
| BLD-008 a log named red that records a pass fails the audit | Passed |
| BLD-008 a report that names evidence which does not exist fails the audit | Passed |
| BLD-008 the run being captured may be named by its report | Passed |

## Run it again

```
scripts/tests/guard_test.sh
scripts/audit-evidence
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/P0-01b-evidence-truth.red.log` | Three of the four new tests fail before the code: 22 passed, 3 failed |
| `evidence/P0-01b-evidence-truth.green.log` | All 25 guardrail tests pass |
| `evidence/P0-01b-evidence-truth.red.png` | The failing run |
| `evidence/P0-01b-evidence-truth.green.png` | The passing run |

## What self-verification found

1. The fault itself, by reading the evidence instead of trusting its name.
2. Once the new rule existed it refused the mislabelled log at once, and also two older test fixtures that were not
   realistic logs (they had no exit code). The fixtures were corrected; the rule was not weakened.
3. `evidence/P0-02-check.green.log` was captured again and now records a true pass. The failed capture remains in
   the history of the repository, in the commit before this one.

## Not covered

- The audit checks that a log's name agrees with its exit code. It cannot check that a report's words agree with
  its logs; that still needs a reader.

## Environment

Base commit `e2012c7` plus this change. rustc 1.100.0, cargo 1.100.0, Linux x86_64. Captured on 23 November 2026
around 16:40 UTC (24 November, local time).
