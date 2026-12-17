# Verification report: P0-02, first task: the case file format

| | |
|---|---|
| Milestone | M0 Ground |
| Work package | P0-02 Cases and runner; this report covers its first task of three |
| Date | 24 November 2026 |
| Verdict | **Verified**, with the limits listed under "Not covered" |

## What was built

The module `case` of the simulator crate:

- `parse_case(text)`: reads one case from TOML and refuses a case that is malformed or contradicts itself.
- `load_dir(dir)`: reads every case file under a directory, sorted by id; a file must be named after its id, and
  an id may be used once.
- The types `Case`, `Given`, `Step`, `Then`, `ExpectedError` and `CaseError`.

## What it must do

Requirement F-VE-6, and the rules of case design in `docs/VERIFICATION.md`, section 3. Decision record
`docs/decisions/0003-case-files-in-toml.md`. The runner cases RUN-001 to RUN-003 belong to the next two tasks.

| Function | Test (in `crates/ledger-sim/tests/case_format.rs`) | Result |
|---|---|---|
| `parse_case` | `the_reference_case_parses_with_every_field` | Passed |
| `parse_case` | `a_minimal_case_parses` | Passed |
| `parse_case` | `a_case_without_an_id_is_refused_and_the_message_names_the_field` | Passed |
| `parse_case` | `an_unknown_key_is_refused_and_named` | Passed |
| `parse_case` | `an_id_must_be_an_area_and_three_digits` | Passed |
| `parse_case` | `covers_must_hold_requirement_ids` | Passed |
| `parse_case` | `a_case_needs_at_least_one_step` | Passed |
| `parse_case` | `level_and_exit_code_must_be_in_range` | Passed |
| `parse_case` | `the_expected_error_must_agree_with_the_exit_code` | Passed |
| `parse_case` | `every_refusal_starts_with_the_field_at_fault` | Passed |
| `load_dir` | `a_directory_loads_sorted_by_id` | Passed |
| `load_dir` | `a_file_must_be_named_after_its_id` | Passed |
| `load_dir` | `an_id_is_never_used_twice` | Passed |
| `load_dir` | `a_broken_file_is_named_in_the_error` | Passed |

## Run it again

```
scripts/capped cargo test --workspace
scripts/capped cargo test --test case_format every_refusal -- --nocapture
scripts/check
```

## Red: the run before the code

| Evidence | What it shows |
|---|---|
| `evidence/P0-02-case-format.red.log` | The tests do not compile: the module `case` does not exist |

## Green: the runs after the code

| Evidence | What it shows |
|---|---|
| `evidence/P0-02-case-format.green.log` | 13 tests of the format pass, with the unit test of P0-01 |
| `evidence/P0-02-case-messages.green.log` | Every refusal message, printed: each starts with the field at fault |
| `evidence/P0-02-check.green.log` | The whole check on the final state: 15 tests, 25 guardrail tests, the evidence audit, all passed (captured again after the correction below) |

## Screenshots

| Image | What it shows |
|---|---|
| `evidence/P0-02-case-format.red.png` | The compile error before the module existed |
| `evidence/P0-02-case-format.green.png` | The format tests passing |
| `evidence/P0-02-case-messages.green.png` | The ten refusal messages as a person would read them |
| `evidence/P0-02-check.green.png` | The whole check passing |

## What self-verification found

1. The first 13 tests proved that a refusal mentions the right field, not that its message can be understood. A
   fourteenth test now prints every refusal into the evidence and requires each to start with the field at fault.
   This test was written after the code; it has a passing run only.
2. The verification plan showed case files in YAML. The format was decided as TOML before any case was written
   (decision 0003), and the plan was corrected in the same change.

3. The first capture of the whole check for this task failed, and was filed as a pass: the report named its own
   check log before the log existed, and the result was not read before the commit. The audit now refuses a log
   whose name disagrees with its exit code, and the check was captured again. See `P0-01b-evidence-truth.md`.

## Not covered

- Nothing runs a case yet. The runner and its report are the next two tasks of P0-02 (cases RUN-001 to RUN-003).
- A step can only be a `tql` command line. Steps for a message to the agent and for a file come with the packages
  that need them.
- `then` can state the exit code, the error and "record unchanged". Expected documents, entries and balances come
  with the runner and the kernel.
- Two libraries were added and are trusted as they are: serde and toml, with what they bring in
  (equivalent hashbrown indexmap proc-macro2 quote serde serde_core serde_derive serde_spanned syn toml toml_datetime toml_parser toml_writer unicode-ident winnow).

## Environment

Base commit `6d6ad97` plus this change. rustc 1.100.0, cargo 1.100.0, Linux x86_64. Runs captured on
23 November 2026 between 16:25 and 16:35 UTC (24 November, local time).
