# Verification report: M1, task 2: the contract types

| | |
|---|---|
| Milestone | M1 Walking skeleton |
| Task | T2 of `docs/design/m1-walking-skeleton.md` |
| Date | 24 November 2026 |
| Verdict | **Verified**, with the limits listed under "Not covered" |

## What was built

The crate `ledger-api`: types only, depending on nothing else of the workspace.

- `Reply`: the one envelope of every answer. It can only be made as a result, a preview or an error, so `ok`,
  `type`, `schema_version` and `correlation_id` always agree with what it carries. `to_json`, `from_json`,
  `exit_code`.
- `ErrorCode` with its exit code, `ErrorBody` (code, rule, message, facts, retry), `RuleRef`.
- `CommandRequest` and `Source`, read strictly.
- `Registry`, `CommandInfo`, `InputSpec`, `InputKind`: what the service can do and what each command takes.

## What it must do

Cases GAT-026 and CLI-014 of `docs/design/test-cases/phase-0-foundation.md`, as types: the same cases are shown
through the running service and the command line in tasks 6 and 7.

| Case or part | Test (in `crates/ledger-api/tests/contract.rs`) | Result |
|---|---|---|
| CLI-014 | `cli_014_each_error_code_has_its_own_exit_code` | Passed |
| CLI-014, against the document | `the_exit_codes_are_those_the_test_cases_state` reads the sentence of the test-case document itself | Passed |
| GAT-026 | `gat_026_a_result_has_the_envelope_and_then_its_result` | Passed |
| The design's own examples | `a_preview_is_the_reply_of_the_design`, `a_refusal_is_the_reply_of_the_design`, `a_request_is_the_request_of_the_design`: the JSON of the design, section 11, word for word | Passed |
| Errors | `an_error_with_no_rule_names_none_and_may_ask_for_a_retry`, `every_error_code_gives_its_exit_code_through_a_reply` | Passed |
| Replay and warnings | `a_replayed_result_says_so_and_carries_its_key`, `a_warning_rides_on_a_success` | Passed |
| Reading a reply | `a_reply_comes_back_from_its_text_unchanged`, `a_reply_that_breaks_the_envelope_is_refused`, `a_field_added_later_does_not_break_an_older_reader` | Passed |
| The request | `a_request_needs_only_its_inputs_and_refuses_what_it_does_not_know` | Passed |
| The registry | `the_registry_describes_a_command_and_its_inputs` | Passed |

## Run it again

```
scripts/capped cargo test -p ledger-api
verification/M1/T2-contract-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T2-contract.red.log` | The tests do not compile: none of the twelve types exists |
| `evidence/T2-contract.green.log` | 15 tests pass |
| `evidence/T2-check.green.log` | The whole check: 97 tests of the two crates, the crate graph (2 crates, no edge), 43 guardrail tests, 31 tool tests, the secret scan, the evidence audit |

## The tests were tested

All 15 tests passed on their first run, so the code was broken on purpose in seven ways.

| Evidence | What it shows |
|---|---|
| `evidence/T2-contract-mutation.red.log` | Seven breaks, seven caught: a conflict with another code's exit code; `ok` and `type` not checked against each other; a newer schema read as known; a success without its state token; an empty correlation id; a request with no inputs; a success with no result |

## What self-verification found

- **A name used twice.** The tests asked for `Reply::result(...)` to make a result and `reply.result()` to read it.
  One type cannot have both. The reader is now `result_value()`; the three places in the tests were changed before
  the first passing run.
- **What the design left unsaid.** Writing the tests against the design's own JSON showed seven small points the
  design did not settle: what a success always shows, where a key and a replay appear, how invalid input names its
  field, strict requests and loose replies, a newer schema, the shape of the registry. They are now in the design,
  section 11.

## Screenshots

| Image | What it shows |
|---|---|
| `evidence/T2-contract.red.png`, `evidence/T2-contract.green.png` | The tests failing to compile, then passing |
| `evidence/T2-contract-mutation.red.png` | The seven breaks, each caught by name |
| `evidence/T2-check.green.png` | The whole check passing |

## Not covered

- Nothing sends or receives these types yet. That the service's real replies have this shape is shown in task 6,
  and the exit codes of the real command line in task 7.
- The registry's description of inputs is our own small shape, not a published schema language. `tql describe`,
  which shows a contract in full, comes in M4.
- The simulator has its own table of error codes, because it shares no code with the service. The two are kept
  alike by each being tested against the test-case document, not against each other.

## Environment

Base commit `2765aff` plus this change. rustc 1.100.0, cargo 1.100.0, Linux x86_64. Runs captured on
24 November 2026; each log records its own time at its head.
