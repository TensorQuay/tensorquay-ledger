# Verification report: M1, task 7: `tql`

| | |
|---|---|
| Milestone | M1 Walking skeleton |
| Task | T7 of `docs/design/m1-walking-skeleton.md` |
| Date | 28 November 2026 |
| Verdict | **Verified**, with the limits listed under "Not covered" |

## What was built

The crate `tql`, a program of its own (`crates/tql/src/main.rs`). It depends on `ledger-api` alone within the workspace,
and outside it on `serde_json` and `ureq` 3.5.2 with no TLS (decision 0005; the service is on this machine).

- **It knows no command.** It asks the running service for the registry (`GET /v1/commands`) and builds each command
  from it. The words name a command or a read: `tql journal post` is `journal.post`. A word the registry does not know
  is invalid input (exit 4) that lists what the service knows.
- **Inputs are flags.** `--name value`, with dashes for underscores (`--effective-at`). A list of records is the same
  flag in the singular, given again (`--line` for `lines`), each time as `field=value` pairs separated by commas. A
  whole number and a flag go as JSON; everything else as text, for the service to check. `--json '<inputs>'` gives
  all the inputs at once, and only alone. `--key`, `--dry-run` and `--reason` belong to commands; a read refuses them.
- **Nothing is sent that is known to be wrong.** A flag that is not an input, a flag without its value, a record pair
  without `=`, a field that is not a field, a whole number that is not one, and a missing required input are named,
  with exit 4, before any request.
- **The key.** `--key` is the idempotency key. Without it, `tql` makes one that will not repeat and the reply shows it.
  A dry run sends none.
- **The answer.** The one envelope of the service, as it came, on standard output, and its exit code: 0 done or
  preview, 2 refused, 4 invalid, 6 conflict, 3 and 5 when approvals and access come. The service away: exit 1 with an
  error that may be retried and names where `tql` looked (`LEDGER_URL`, default `http://127.0.0.1:7460`). An answer
  that is not an envelope: exit 1, saying so.
- **It never asks.** It never reads standard input.

The design's example of `tql journal post` wrote `variant=` for a field the registry calls `sku`; the example was
corrected in this change.

## How it was tested

The rule of the crates (`docs/design/DEPENDENCIES.md`) lets `tql` use `ledger-api` alone, and a dependency of its tests
counts too, so its tests cannot start the real service. They run the real `tql` program against a small service of
their own: it serves a registry built with the types of `ledger-api`, records every request it is sent, and answers what
each test tells it. That shows exactly what `tql` sends and what it does with each answer. `tql` against the real
service is task 8, where the simulator drives it.

## What it must do

| Case | Test (in `crates/tql/tests/tql.rs`) | Result |
|---|---|---|
| CLI-001 | `cli_001_a_command_is_built_from_the_registry_and_its_reply_is_one_envelope`: the request is `POST /v1/commands/journal.post` with the key and exactly the inputs and reason the flags gave; standard output is one envelope; exit 0 | Passed |
| Kinds | `each_input_is_sent_as_its_kind` (a whole number as a number; a flag alone is true) | Passed |
| `--json` | `json_gives_all_the_inputs_at_once` | Passed |
| CLI-002 | `cli_002_a_refusal_leaves_with_exit_2_and_names_the_rule` (with its facts) | Passed |
| Each exit code | `the_exit_code_follows_the_envelope_for_every_error` (all six error codes) | Passed |
| CLI-004 | `cli_004_a_missing_input_is_named_and_nothing_waits`: standard input open and never written; exit 4 naming `--line` in well under 5 s; nothing sent | Passed |
| Wrong input | `input_that_is_not_right_is_named_before_anything_is_sent` (six kinds) | Passed |
| What does not belong together | `what_does_not_belong_together_is_refused_before_anything_is_sent` | Passed |
| GAT-004 | `gat_004_a_command_that_does_not_exist_leaves_with_exit_4` (and no words at all) | Passed |
| CLI-015 | `cli_015_a_replay_is_shown_as_the_service_sends_it_and_leaves_with_0` | Passed |
| The key | `without_a_key_tql_makes_one_and_shows_it_and_a_dry_run_sends_none` | Passed |
| Reads | `a_read_is_a_get_with_its_inputs_in_the_query` | Passed |
| CLI-022 | `cli_022_the_service_away_is_exit_1_with_an_error_that_may_be_retried` | Passed |
| Not an envelope | `an_answer_that_is_not_an_envelope_is_exit_1_and_says_so` | Passed |

## Run it again

```
scripts/capped cargo test -p tql
verification/M1/T7-tql-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T7-tql.red.log` (28 Nov, 05:56 UTC) | The thirteen tests before the code: all fail, `tql` does nothing |
| `evidence/T7-tql.green.log` (28 Nov, 06:35 UTC) | Fourteen pass |
| `evidence/T7-check.green.log` | The whole check: 159 Rust tests, the crate graph (6 crates, 6 edges, all allowed), 43 guardrail tests, 32 tool tests, the secret scan, the evidence audit |

## The tests were tested

| Evidence | What it shows |
|---|---|
| `evidence/T7-tql-mutation.red.log` (28 Nov, 06:35 UTC) | Fourteen breaks, fourteen caught: a dry run sent as a commit; the given key ignored; a command without its key; a read without its inputs; an exit code that ignores the envelope; an error status taken as a failed call; the service away not to be retried; a list of records named in the plural; no check of required inputs; a whole number sent as text; an unknown field of a record sent; a flag at the end taken without a value; a read that takes a key; `--json` mixed with input flags |

## What self-verification found

- **Two refusals no test sent.** The first run of the breaks caught 12 of 14. `tql` refused a key, a dry run or a
  reason on a read, and `--json` together with input flags, but no test tried either, so switching the refusals off
  changed nothing. A test was added first for both. Second run: 14 of 14.
- **A word in the design that the registry does not use.** The design's example wrote `variant=`; the registry's field
  is `sku`, and `tql` takes the registry's words. The example now says `sku=`.

## Not covered

- `tql` against the real service: task 8, through the simulator.
- `tql describe`, `tql commands`, `tql apply -f`, `--fields`, `--limit`, `--cursor`, `tql status` and a table for people
  (CLI-003, 010 to 013, 016 to 018, 021): later tasks, as the case list places them.
- CLI-019 (a credential never in the output): there are no credentials until M3.

## Screenshots

| Image | What it shows |
|---|---|
| `evidence/T7-tql.red.png`, `evidence/T7-tql.green.png` | The tests failing before the code, then passing |
| `evidence/T7-tql-mutation.red.png` | The fourteen breaks, each caught by name |
| `evidence/T7-check.green.png` | The whole check, all passed |
