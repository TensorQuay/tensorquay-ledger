# Verification report: M4, task 8: `tql` for people and for agents

| | |
|---|---|
| Milestone | M4 Gate and `tql` |
| Task | T8 of `docs/design/m4-gate-tql.md` (CLI-003, 004, 010, 011, 013, 014, 016, 017, 019, 021) |
| Date | 30 November 2026 |
| Verdict | **Verified**: a person at a terminal reads tables and one-line answers, a program reads the envelope, with the same exit code; `tql commands`, `describe` and `status` answer from the registry and the service; the event list pages without a gap or a repeat and gives only the fields asked; every command and read of the real registry is reached through `tql` |

## What was built

- **`tql`:**
  - `--output table|json`. With neither, a table on a terminal and the envelope in a pipe. On `commands`, `describe`
    and `status`, `--json` is short for `--output json` (elsewhere it keeps its M1 meaning: all the inputs at once).
  - Tables:
    - a read's list as rows, one column per field;
    - a single record as "field: value" lines;
    - a command as one line (`done: ...`, `held: APR-..., approvers ...`, `refused: <rule>: <message>`);
    - then the warnings.
  - `tql commands`: every command and read with its words, its kind and its one line.
  - `tql describe <name>` (by the dotted name or by its words): checked against the registry first, then asked of the
    service.
  - `tql status` is the read `status.get`.
  - Codes go to a read as one text, separated by commas.
- **The gate:**
  - `Gate::describe`: the definition and its inputs, the permission (resource, group, `group:*`), the live rules that
    apply in words, one example made from the required inputs, the error codes with their exit codes (a read: 0, 1,
    4, 5; a command: 0 to 6), and the registry version.
  - `status.get` (group `self`): the schema version, the registry version, the last event, the last chain
    verification this gate answered (remembered when `audit.verify` runs), and the last backup (none yet).
  - `event.list` gains `cursor` (opaque, `tqc1.` and hex) and `fields`, and its result gives `next_cursor` after a
    full page.
- **The service:** `GET /v1/commands/{name}` answers `describe`. A read's codes in the query are split into a list, as
    its whole numbers are read as numbers.
- **Migration 0022:** `foundation.schema_version()`. The service role may not read the migrations' own table, and
    this door gives it that one number.
- Registry `m4.7`.

**Decisions recorded in the design** (section 9, "Task 8 in detail"):
- the output choice;
- `--json`'s two meanings;
- what describe and status give;
- the paging inputs.

## What it must do

| Case | Test | Result |
|---|---|---|
| CLI-003 | `crates/tql/tests/tql.rs`: `cli_003_piped_the_envelope_and_asked_a_table`; `cli_003_on_a_terminal_a_table` (run under `script`, a real terminal); `a_command_as_a_table_is_one_line_and_its_exit_code_stays`; `an_output_that_is_neither_is_named` | Passed |
| CLI-004 | `cli_004_a_missing_input_is_named_and_nothing_waits` (since M1) | Passed |
| CLI-010 | `crates/ledgerd/tests/tql_service.rs`, `cli_010_every_command_and_read_of_the_registry_is_reached_through_tql` (the real registry and service; a guard: `tql` already built everything from the registry) | Passed |
| CLI-011 | `crates/ledger-gate/tests/describe.rs`, `cli_011_describe_a_command_with_its_permission_rules_example_and_errors`, `describe_a_read_and_a_name_that_does_not_exist`; `tql.rs`, `cli_011_describe_asks_the_service_by_either_name` | Passed |
| CLI-013 | `describe.rs`, `cli_013_a_page_of_events_only_its_fields_and_a_cursor_without_gap_or_repeat` (30 events, pages of 10, two fields, a bad cursor exit 4) | Passed |
| CLI-014 | `the_exit_code_follows_the_envelope_for_every_error` (every error code, since M1) and CLI-001 (exit 0) | Passed |
| CLI-016 | `cli_016_commands_lists_every_command_and_read_with_its_one_line` | Passed |
| CLI-017 | `cli_017_a_changed_registry_is_taken_on_the_next_run` (a guard: `tql` asks for the registry on every run) | Passed |
| CLI-019 | `the_credential_goes_with_every_request_and_is_never_printed` (since M3) | Passed |
| CLI-021 | `cli_021_status_gives_versions_the_last_event_and_the_last_verification`; `cli_021_status_is_the_read_status_get` | Passed |
| End to end | `describe_status_commands_and_pages_through_the_real_service` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up && scripts/capped cargo build
scripts/capped cargo test -p ledger-gate --test describe
scripts/capped cargo test -p tql --test tql
scripts/capped cargo test -p ledgerd --test tql_service
timeout 3600 verification/M4/T8-tql-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T8-describe.red.log` | Before the code (the `describe` stub answering "not built yet"): the four gate tests fail |
| `evidence/T8-tql.red.log` | Seven `tql` tests fail; CLI-017, a guard, passes |
| `evidence/T8-service.red.log` | `tql commands` is not a command yet; CLI-010, a guard, passes |
| `evidence/T8-describe.green.log`, `T8-tql.green.log`, `T8-service.green.log` | After it: 4, 23 and 2 pass |
| `evidence/T8-check.green.log` | The whole check: 394 Rust tests, 44 guardrail tests, 39 tool tests, 403 break anchors found once each, the secret scan, the evidence audit |

## The tests were tested

| Evidence | What it shows |
|---|---|
| `evidence/T8-tql-mutation.red.log` | Eighteen breaks, eighteen caught: describe listing every rule, giving a read the command codes, an example without its required inputs; status forgetting the last verification; a cursor repeating an event, a full page called the last, fields keeping all, the cursor not read; the service without describe, its query keeping codes as text; a pipe given a table, `--output table` ignored; commands listing no read, describe asking by words, status not `status.get`, a refusal without its rule, codes sent as JSON text; and the moved M1 break (the exit code not following the envelope) |

## What self-verification found

- **The service role may not read `_sqlx_migrations`:** the first status answered "could not be read". A door
  (migration 0022) gives the version; the status test now expects version 22.
- **A read's query carried a list as one text:** found while building paging; the service now splits codes as it
  already read whole numbers.
- **A red run captured for the wrong reason, twice:**
  - the `--output xml` test passed before the code, since "is not an input" also named `--output`; it now asks for a
    message naming `table` and `json`;
  - my first edit of that test did not apply (formatting had already reflowed the line), and the capture ran on
    anyway.

  Both captures were discarded and the red run captured again.
- **Break anchors:**
  - M1's "the exit code does not follow the envelope" now points where every answer is checked (`enveloped`), with
    a note, and is run again here;
  - M3's "a refused registry taken for a broken service" was found twice: my table code's variable was renamed, so
    the original line stays the only one.

## Not covered

- `tql apply -f` (files of commands): task 9.
- Tables are plain text with spaces, not boxed or coloured, and wide cells are not cut.
- `last_backup` is always none until backups exist (M7).
