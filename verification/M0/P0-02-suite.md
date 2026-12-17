# Verification report: P0-02, third task: the suite and its report

| | |
|---|---|
| Milestone | M0 Ground |
| Work package | P0-02 Cases and runner; this report covers its third and last task |
| Date | 24 November 2026 |
| Verdict | **Verified**, with the limits listed under "Not covered". With this task the work package is complete |

## What was built

- `run_suite(dir, config)`: runs every case under a directory, in id order. One failure does not stop the others.
- `SuiteReport`: the count of passed, failed, not runnable and broken; the same by requirement; a text report that is
  the same on every run; and an exit code that is 0 only if at least one case ran and all passed.
- "Record unchanged": a case that expects it is judged on the record itself. The runner asks the program for a hash of
  the record before and after. With no way to read the state, such a case is an error, never a pass.
- `scan_dir(dir)` in the case module: a file that is not a well-formed case is listed as broken and does not stop the
  others.
- The program `ledger-sim run-cases --program <path> <directory>`.

## What it must do

Cases RUN-003 and RUN-007 to RUN-010 of `docs/design/test-cases/phase-0-foundation.md`. Requirement F-VE-6. The work
package's own test: "a hand-written case runs and reports pass or fail".

| Case or function | Test (in `crates/ledger-sim/tests/suite.rs`) | Result |
|---|---|---|
| RUN-003 | `run_003_the_report_is_by_case_and_by_requirement` | Passed |
| RUN-007 | `run_007_one_failure_does_not_hide_the_rest` | Passed |
| RUN-008 | `run_008_record_unchanged_is_checked_not_assumed` | Passed |
| RUN-009 | `run_009_the_same_suite_twice_gives_the_same_report` | Passed |
| RUN-010 | `run_010_a_broken_case_file_is_counted_apart_and_the_rest_still_run` | Passed |
| `SuiteReport::exit_code` | `an_empty_suite_is_not_a_pass` | Passed |
| The program | `the_program_runs_a_directory_of_cases_and_reports` | Passed |

## Run it again

```
scripts/capped cargo test --workspace
scripts/capped cargo test --test suite run_003 -- --nocapture
target/debug/ledger-sim run-cases --program crates/ledger-sim/tests/fixtures/stub-tql.sh <a directory of cases>
scripts/check
```

## Red: the run before the code

| Evidence | What it shows |
|---|---|
| `evidence/P0-02-suite.red.log` | The tests do not compile: `run_suite` and `RunConfig::new` do not exist |

## Green: the runs after the code

| Evidence | What it shows |
|---|---|
| `evidence/P0-02-suite.green.log` | 7 suite tests pass, with the 26 earlier tests: 33 in all |
| `evidence/P0-02-suite-report.green.log` | The text report for five cases, two failing, over three requirements |
| `evidence/P0-02-program.green.log` | The program itself running two hand-written case files: all passed |
| `evidence/P0-02-suite-check.green.log` | The whole check on the final state |

## Screenshots

| Image | What it shows |
|---|---|
| `evidence/P0-02-suite.red.png` | The compile errors before the code |
| `evidence/P0-02-suite.green.png` | The tests passing |
| `evidence/P0-02-suite-report.green.png` | The report as a person reads it |
| `evidence/P0-02-program.green.png` | The program's own output |
| `evidence/P0-02-suite-check.green.png` | The whole check passing |

## What self-verification found

1. **An edit that did not land.** Two changes to the source were written against lines the formatter had since
   re-wrapped, so they did not apply, and the build said so at once. Nothing wrong was committed; the changes were
   applied again against the formatted text. From now on the source is read before it is changed.
2. **The report was read, not only counted.** A failing case lists every reason on its own line, and the report names
   no path of this machine and no time, which is what lets two runs be compared.

## Not covered

- The cases themselves. The 230 cases of the foundation are designed; so far the runner has only run cases written
  for its own tests, against a stand-in. Real cases need the real command line, which starts in M1.
- "Record unchanged" depends on the program giving a true hash of the record. The stand-in's hash is a file hash; the
  real one arrives with the kernel.
- Expected documents, entries and balances after a case are not compared yet; only the exit code, the reply and
  "record unchanged" are.
- A stopped step can leave a process of its own running, as said in the report of the second task.

## Environment

Base commit `b7a54ef` plus this change. rustc 1.100.0, cargo 1.100.0, Linux x86_64. Runs captured on
24 November 2026 between 01:35 and 01:50 UTC (09:35 to 09:50 local time).
