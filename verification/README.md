# Verification reports

Every function and module of TensorQuay Ledger has a report here with the evidence that it works
(`docs/DEV-RULES.md`). Evidence is captured by `scripts/verify`; `scripts/audit-evidence` checks every hash.

| Milestone | Work package | Report | Verdict |
|---|---|---|---|
| M0 Ground | P0-01 Repository, build and guardrails | `M0/P0-01-repository.md` | Verified, 24 November 2026 |
| M0 Ground | P0-01 Correction: an evidence log must tell the truth | `M0/P0-01b-evidence-truth.md` | Verified, 24 November 2026 |
| M0 Ground | P0-01 Correction: the head of an evidence log holds no private path | `M0/P0-01c-evidence-header.md` | Verified, 24 November 2026 |
| M0 Ground | P0-01 Addition: no secret and no private information in the repository | `M0/P0-01d-no-secrets.md` | Verified for secrets; the one name in the history was cleaned the same day (next row) |
| M0 Ground | P0-01 The history rewritten before publishing; the project's identity on every commit | `M0/P0-01e-history-rewrite.md` | Verified, 24 November 2026. The check before publishing passes |
| M0 Ground | P0-02 Cases and runner, first task: the case file format | `M0/P0-02-case-format.md` | Verified, 24 November 2026 |
| M0 Ground | P0-02 Cases and runner, second task: the suite runner | `M0/P0-02-runner.md` | Verified, 24 November 2026 |
| M0 Ground | P0-02 Cases and runner, third task: the suite and its report (the package is complete) | `M0/P0-02-suite.md` | Verified, 24 November 2026 |
| M0 Ground | P0-03 Simulator, first task: the random source and the answer-key ledger | `M0/P0-03-answer-key.md` | Verified, 24 November 2026 |
| M0 Ground | P0-03 Simulator, second task: the calendar, the two tiny worlds and their planted cases | `M0/P0-03-worlds.md` | Verified, 24 November 2026 |
| **M0 Ground** | **The milestone** | `M0/SUMMARY.md` | **Closed, 24 November 2026: the exit test passed** |
| M1 Walking skeleton | T1 Ground: the crate-graph check and the development database | `M1/T1-ground.md` | Verified, 24 November 2026 |
| M1 Walking skeleton | T2 The contract types: the reply envelope, error and exit codes, the request, the registry | `M1/T2-contract.md` | Verified, 24 November 2026 |

Commit ids changed when the history was rewritten on 24 November 2026. `COMMIT-IDS.md` gives the old and the new id
of each commit.
