# Verification report: P0-02, second task: the suite runner

| | |
|---|---|
| Milestone | M0 Ground |
| Work package | P0-02 Cases and runner; this report covers its second task of three |
| Date | 24 November 2026 |
| Verdict | **Verified**, with the limits listed under "Not covered" |

## What was built

The module `runner` of the simulator crate:

- `run_case(case, config)`: runs the steps of a case against a command-line program, in order, and judges the last
  one. Each earlier step must succeed. A step that takes too long is stopped.
- `split_args(text)`: splits a step's text into arguments as a shell would.
- The types `RunConfig`, `Outcome` (pass, fail with every reason, or error), `StepRun` and `CaseResult`.
- A stand-in command line for the tests, `crates/ledger-sim/tests/fixtures/stub-tql.sh`.

## What it must do

Cases RUN-001, RUN-002, RUN-004, RUN-005 and RUN-006 of `docs/design/test-cases/phase-0-foundation.md`.
Requirement F-VE-6.

| Case or function | Test (in `crates/ledger-sim/tests/runner.rs`) | Result |
|---|---|---|
| RUN-001 | `run_001_a_true_case_passes` | Passed |
| RUN-002 | `run_002_a_false_case_fails_and_shows_expected_against_actual` | Passed |
| RUN-004 | `run_004_a_missing_program_is_an_error_not_a_pass` | Passed |
| RUN-005 | `run_005_a_step_that_hangs_is_stopped_and_fails` | Passed |
| RUN-006 | `run_006_a_reply_that_is_not_the_envelope_fails_and_says_why` | Passed |
| `run_case` | `a_refusal_with_the_right_rule_passes_and_with_the_wrong_rule_fails` | Passed |
| `run_case` | `a_reply_must_agree_with_its_exit_code` | Passed |
| `run_case` | `steps_run_in_order_and_only_the_last_is_judged` | Passed |
| `run_case` | `an_earlier_step_must_succeed` | Passed |
| `run_case` | `every_difference_is_listed_in_words_a_person_can_act_on` | Passed |
| `split_args` | `arguments_are_split_as_a_shell_would` | Passed |

## Run it again

```
scripts/capped cargo test --workspace
scripts/capped cargo test --test runner every_difference -- --nocapture
scripts/check
```

## Red: the run before the code

| Evidence | What it shows |
|---|---|
| `evidence/P0-02-runner.red.log` | The tests do not compile: the module `runner` does not exist |

## Green: the runs after the code

| Evidence | What it shows |
|---|---|
| `evidence/P0-02-runner.green.log` | 10 runner tests pass, with the 15 earlier tests |
| `evidence/P0-02-runner-messages.green.log` | Seven failure messages, printed as a person would read them |
| `evidence/P0-02-runner-check.green.log` | The whole check on the final state |

## Screenshots

| Image | What it shows |
|---|---|
| `evidence/P0-02-runner.red.png` | The compile error before the module existed |
| `evidence/P0-02-runner.green.png` | The runner tests passing |
| `evidence/P0-02-runner-messages.green.png` | The failure messages |
| `evidence/P0-02-runner-check.green.png` | The whole check passing |

## What self-verification found

Reading the logs found no fault this time. Two things were checked beyond the tests:

1. **Stray processes.** After the timeout tests no process started by them was left running.
2. **The messages.** A failing case names every difference, not only the first: for one case with three faults, the
   exit code, the error code and the rule are each listed with expected against actual. The eleventh test, which
   prints them, was written after the code and has a passing run only.

## Not covered

- The suite: running many cases, the report by case and by requirement, "record unchanged", the same suite twice,
  and broken case files (RUN-003, RUN-007 to RUN-010). These are the third task.
- A step that is stopped is killed itself; a process it started is not. The runner does not wait for such a
  process, so it cannot hang, but it can leave one running. Killing a whole group needs code the workspace forbids
  (`unsafe`), so it is left out for now.
- Only the last step is judged against the case. What the record shows after it is not checked yet.
- The stand-in is a shell script, so these tests run on Linux and macOS only.
- One library was added and is trusted as it is: serde_json, with what it brings in (itoa memchr serde_json zmij).

## Environment

Base commit `c481a4a` plus this change. rustc 1.100.0, cargo 1.100.0, Linux x86_64. Runs captured on
24 November 2026 between 01:14 and 01:25 UTC (09:14 to 09:25 local time).
