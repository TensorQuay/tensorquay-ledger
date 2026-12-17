# Verification report: M1, task 5: the gate and three commands

| | |
|---|---|
| Milestone | M1 Walking skeleton |
| Task | T5 of `docs/design/m1-walking-skeleton.md` |
| Date | 28 November 2026 |
| Verdict | **Verified**, with the limits listed under "Not covered" |

## What was built

The crate `ledger-gate`, which depends on `ledger-api` alone at run time (the crate graph allows it `ledger-kernel`
too; it calls the kernel through the database, not through Rust).

- `Gate::open(pool)`: the gate over the one business of the database, through the service role.
- `registry()`: three commands (`account.add`, `item.add`, `journal.post`) and two reads (`balance.list`,
  `state.hash`), each input with its kind; a list of records names the fields of each record.
- `run(command, request, key, dry_run)`, in the steps of section 5 of the design: find the command (an unknown one
  is invalid input that names it); require the Idempotency-Key; validate every input, naming the field and its place
  in a list (`lines[1].quantity`); look the key up (the same command and inputs give the stored result, marked as
  replayed; other inputs are a conflict, exit 6); open one transaction with the business set; call the kernel
  functions; then either roll it all back and answer with a preview (a dry run) or write the event last and commit.
  A refusal of the kernel comes back with its rule and its facts; invalid input with its message.
- `read(name, inputs)`: the balances of one account or of all; a hash of the record (the last event's hash and every
  balance). Reads write nothing.
- An unexpected database error reaches the caller as a plain message and the service's log with its cause.

## What it must do

| Case | Test (in `crates/ledger-gate/tests/gate.rs`) | Result |
|---|---|---|
| The registry | `the_registry_names_the_three_commands_and_the_two_reads` | Passed |
| GAT-001 | `gat_001_a_dry_run_writes_nothing` (state hash, events and balance unchanged) | Passed |
| GAT-002 | `gat_002_the_commit_equals_the_preview` (balances field by field) | Passed |
| GAT-003 | `gat_003_malformed_input_is_refused_naming_the_field` | Passed |
| GAT-004 | `gat_004_a_command_that_does_not_exist_is_invalid` (and names it) | Passed |
| GAT-005 | `gat_005_a_dry_run_of_a_refusal_gives_the_same_refusal_as_the_commit` (same rule, same facts) | Passed |
| EVT-002 | `evt_002_a_repeated_key_returns_the_stored_result_and_writes_nothing` | Passed |
| EVT-003 | `evt_003_a_key_reused_with_other_inputs_is_a_conflict_and_writes_nothing` | Passed |
| KER-009 | `ker_009_an_account_that_does_not_exist_is_invalid_and_named` | Passed |
| The key | `a_command_needs_a_key_and_a_read_takes_none` | Passed |
| The gate's own checks | `the_gate_alone_refuses_what_the_kernel_would_let_through` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo test -p ledger-gate
verification/M1/T5-gate-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T5-gate.red.log` (28 Nov, 02:35 UTC) | The tests before the code: they do not compile, there is no gate |
| `evidence/T5-gate.green.log` (28 Nov, 03:35 UTC) | 11 tests pass |
| `evidence/T5-check.green.log` | The whole check: 136 Rust tests, the crate graph (5 crates, 3 edges, all allowed), 43 guardrail tests, 32 tool tests, the secret scan, the evidence audit |

## The tests were tested

| Evidence | What it shows |
|---|---|
| `evidence/T5-gate-mutation.red.log` (28 Nov, 03:35 UTC) | Eleven breaks, eleven caught: a dry run that commits; a dry run called a result; no key lookup; a reused key taken as a replay; a reused key not a conflict; a command without a key; no input check; a kernel refusal returned as invalid input; a refusal without its facts; one account's balances showing every account; an unknown command handled anyway |

## What self-verification found

- **A cause hidden by a plain message.** The first run failed with "the record could not be read or written": the
  gate called `foundation.current_business()` itself, which the service role may not execute (every function is
  closed to everyone unless granted). The gate now binds the business id, and an unexpected database error is
  written to the service's log so that its cause is never lost again.
- **Two gaps the breaks found.** The first run of the breaks caught 5, missed 2 and could not run 4.
  - Without the gate's own validation, the kernel still refused every bad input the tests sent: defence in depth,
    but the gate's checks were untested. A test was added first: inputs only the gate refuses (a name the command
    does not take; a flag written `"yes"`, which the database would read as true).
  - The test of an unknown command did not check that the refusal names it. It does now.
  - The four that did not run were written on two lines, and the check that a break is there exactly once reads
    each line as its own pattern. They were rewritten on one line; a note in the script says so.
- Second run: 11 of 11.

## Not covered

- Authentication, permissions, scope and limits, the rules engine and the state token: later milestones (section 5).
- Many callers at once (KER-011): the database takes the lock; a concurrent test comes with the service (task 6).
- The HTTP interface and the command line: tasks 6 and 7.

## Screenshots

| Image | What it shows |
|---|---|
| `evidence/T5-gate.red.png`, `evidence/T5-gate.green.png` | The tests failing to compile, then passing |
| `evidence/T5-gate-mutation.red.png` | The eleven breaks, each caught by name |
| `evidence/T5-check.green.png` | The whole check, all passed |
