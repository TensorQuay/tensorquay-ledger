# Verification report: M4, task 7: failures

| | |
|---|---|
| Milestone | M4 Gate and `tql` |
| Task | T7 of `docs/design/m4-gate-tql.md` (GAT-014, GAT-022, GAT-024, GAT-025; CLI-022) |
| Date | 30 November 2026 |
| Verdict | **Verified**: a service that dies in the middle of a command leaves nothing half-written, and the same key then commits once; a plan whose second entry is refused writes nothing of the first; a command past its time limit, or without its database, is an error that may be retried, and nothing is written or kept to send later |

## What was built

- **The statement time limit:**
  - every transaction the gate opens sets `statement_timeout`, with who is asking, in the same statement: 10 seconds,
    or what `Gate::with_statement_timeout` gives;
  - `ledgerd serve` reads `LEDGER_STATEMENT_TIMEOUT` (whole milliseconds, or a number with `ms`, `s` or `min`; up to
    an hour). Anything else stops it at start, exit 78, naming the variable.
- **Fault points:**
  - a feature `fault-points` of `ledger-gate`, passed on by `ledgerd` for its tests only. A normal build has none and
    never reads `LEDGER_FAULT_POINT`; a test runs the normal service with it set, and nothing changes;
  - `before-event`: the command's work is done, then the process aborts before its event;
  - `second-entry`: a journal's plan gets a second entry whose lines do not balance;
  - the in-process tests set the point on the gate (`with_fault_point`), not through the process's environment.
- **The check** builds and tests the fault points before the workspace's tests, which then build everything normally
  again: no build with fault points is left behind.
- **No change** was needed for the database away: the gate already answers `error`, retry true, and keeps nothing.
  The test is a guard.

**A change of the design, found while writing the tests:** the design named a third point, `slow`, to hold a command
past its limit. A test can do that with no test-only code: it holds the event table (`lock table ... in exclusive
mode`, which lets reads through), so the command's event must wait. `slow` was dropped. The design says so.

## What it must do

| Case | Test | Result |
|---|---|---|
| GAT-014 | `crates/ledgerd/tests/crash.rs`, `gat_014_the_service_dies_in_the_middle_nothing_is_half_written_and_the_key_commits_once` (the real service; no answer, the process gone, nothing written; started again, the key commits once, and again is the stored answer) | Passed |
| GAT-022 | `crates/ledger-gate/tests/fault_points.rs`, `gat_022_a_plan_of_two_entries_the_second_unbalanced_writes_nothing_of_the_first` (exit 2, `entry.balances`; no event, entry or balance); without the point the same gate commits | Passed |
| GAT-024 | `crates/ledger-gate/tests/failures.rs`, `gat_024_a_command_past_the_time_limit_is_an_error_that_may_be_retried_and_writes_nothing` (exit 1, retry; nothing written; the key commits once the table is free) | Passed |
| The limit | `the_statement_time_limit_is_ten_seconds_unless_the_gate_is_given_another` | Passed |
| GAT-024, the service | `crates/ledgerd/tests/serve.rs`, `gat_024_through_the_service_its_limit_holds` (added before the breaks ran); `the_statement_time_limit_is_read_at_start` (exit 78) | Passed |
| GAT-025 | `gat_025_the_database_away_is_an_error_that_may_be_retried_and_nothing_is_queued` (a guard: it passed before the code) | Passed |
| CLI-022 | `crates/tql/tests/tql.rs`, `cli_022_the_service_away_is_exit_1_with_an_error_that_may_be_retried` (since M1) | Passed |
| A normal build | `a_normal_build_never_reads_the_fault_point` (only without the feature) | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up && scripts/capped cargo build
scripts/capped cargo test -p ledger-gate --test failures
scripts/capped cargo test -p ledger-gate -p ledgerd --features fault-points --test fault_points --test crash
timeout 3600 verification/M4/T7-failures-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T7-failures.red.log` | Before the code (on the builders' bare shape): no limit (`0`), and the command waited the whole 5 s; the database away already answered as it must |
| `evidence/T7-serve.red.log` | A limit that cannot be read did not stop the service (exit 1 later, not 78); a normal build already ignores the point |
| `evidence/T7-faults.red.log` | The plan of two entries committed |
| `evidence/T7-crash.red.log` | The service answered instead of dying |
| `evidence/T7-failures.green.log`, `T7-serve.green.log`, `T7-faults.green.log`, `T7-crash.green.log` | After it: every one passes (3, 3, 2, 1) |
| `evidence/T7-check.green.log` | The whole check, with its new step for the fault points: 380 Rust tests (3 of them only with the feature), 44 guardrail tests, 39 tool tests, 385 break anchors found once each, the secret scan, the evidence audit |

## The tests were tested

| Evidence | What it shows |
|---|---|
| `evidence/T7-failures-mutation.red.log` | Nine breaks, nine caught on the first run, each run with and without the fault points: no transaction has a limit; the default is a minute; the gate ignores the limit it is given; the service does not give its limit to the gate; a limit that cannot be read is ignored; the database away may not be retried; the point before the event does not stop the process; the second entry is not posted; a normal build obeys the fault point |

## What self-verification found

- **A third fault point was not needed:** a held lock makes a command wait past its limit, so test-only code stays at
  two points.
- **A red run captured for the wrong reason:** cargo takes one test name before `--`, and the first service red
  stopped at its arguments. It was discarded and captured again with the names after `--`.
- **A fault of my first code:** the second entry was one line, which the kernel refuses as invalid (exit 4) before it
  looks at the balance. It is now two lines that do not balance (exit 2, `entry.balances`), as GAT-022 asks.
- **A test missing, seen while writing the breaks:** nothing showed that the service gives its limit to the gate. A
  test was added first (`gat_024_through_the_service_its_limit_holds`).

## Not covered

- The job worker's own transactions now have the same limit, but no test holds them up.
- `kill -9` of the database itself mid-command is not run. The database's own atomicity is what GAT-014 relies on, and
  the abort test shows the gate leaves it nothing to finish.
