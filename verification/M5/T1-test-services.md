# Verification report: M5, task 1: test services that end with their test

| | |
|---|---|
| Milestone | M5 Dictionary, rules, calculations |
| Task | T1 of `docs/design/m5-dictionary-rules-calculations.md` (the tool fix M4 left; "Task 1 in detail") |
| Date | 1 December 2026 |
| Verdict | **Verified**: a test service stops when its test ends, however the test ends, a SIGKILL included; the services left before this task are stopped at the start of every check, and nothing else is |

## The fault

Each end-to-end test stopped its `ledgerd` in `Drop`. That runs when a test ends or panics, but not when the test
process is killed: a break run's `timeout`, a Ctrl+C on `cargo test`. The service was then left running with process
1 as its parent, holding a port and database connections. On 30 November, 52 of them were found, and they made a
tool test fail by taking its port (M4, task 9; `../M4/fix-dev-db-port.md`).

## What was built

- **`LEDGER_STOP_WITH_STDIN=1`** (`crates/ledgerd/src/serve.rs`).
  - **What it does:** the service also stops, as on SIGTERM, when its standard input reaches its end. It says
    "ledgerd: its input closed; stopping", then "ledgerd: stopped", and exits 0.
  - **How:** the input is read on a plain thread, not the runtime's pool, so a read still waiting never holds up the
    process when it stops for another reason.
  - **Only when asked:** without the setting the input is ignored, as before (a service manager gives a service an
    empty input). Any other value is refused at start with exit 78, naming the setting, as the other settings are.
  - **Dependencies:** Tokio's `sync` feature, part of a dependency already used; no new crate.
- **One way to start a test service** (`crates/ledgerd/tests/support/mod.rs`).
  - The five end-to-end files that started the service the same way now share one helper. It sets the setting and
    keeps the only pipe to the service's input. When the test process ends in any way, the system closes the pipe,
    and the service stops by itself.
  - `serve.rs` and `crash.rs`, which start the service in their own ways, do the same. `serve.rs` keeps one test that
    starts a service without the setting, to show that the input is then ignored.
- **The reaper** (`scripts/stop-test-services`), run first by `scripts/check`. It stops the test services that a run
  before this task left behind: those that have the setting in their environment, run this repository's
  `target/debug/ledgerd` (also once that binary has been rebuilt, when the system names it "... (deleted)"), and have
  no parent left (process 1). A service started by a person, or by a test still running, is never touched.
- **The M1 break "SIGTERM does not stop it cleanly"** found its line no more (`.with_graceful_shutdown(stopped())` is
  now `stopped(input_closed)`). The break is the same, re-anchored on the new line with a note
  (`../M1/T6-service-mutations.sh`).

## What it must do

| Case | Test | Result |
|---|---|---|
| A service with the setting stops when its input closes, cleanly, and says why | `crates/ledgerd/tests/serve.rs`, `a_service_told_to_stop_with_its_input_stops_when_its_input_closes` | Passed |
| Without the setting, a closed input changes nothing | `without_the_setting_a_closed_input_changes_nothing` | Passed |
| A wrong value is refused at start, exit 78, naming the setting | `a_wrong_value_of_the_stop_setting_is_refused_at_start` | Passed |
| The reaper stops an orphaned test service, says how many, and stops one whose binary was rebuilt since | `scripts/tests/tools_test.sh`, the five `stop-test-services` tests | Passed |
| The reaper leaves alone a service without the mark, and a test service whose test is still running | the same | Passed |
| Every end-to-end test, on the shared helper | `cargo test -p ledgerd`; `crash.rs` with fault points | Passed |
| **A test killed with SIGKILL part way leaves no service behind** | `T1-killed-run.sh`: the property test's process is killed once its service answers | Passed: the service stopped by itself within 200 ms; none left |

## Run it again

```
. .dev/local.env && scripts/dev-db up && scripts/capped cargo build
scripts/capped cargo test -p ledgerd --test serve
scripts/tests/tools_test.sh
verification/M5/T1-killed-run.sh
timeout 3600 verification/M5/T1-test-services-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T1-serve.red.log` | Before the code: the service ignores the setting. It never stops when its input closes (`None`), and a wrong value is not refused (it goes on to the database: exit 1, not 78). The test without the setting passes, as it must |
| `evidence/T1-tools.red.log` | Before the reaper: its two tests that need it fail (no such script); the two "left alone" tests pass |
| `evidence/T1-serve.green.log` | After: 17 tests of `ledgerd serve` pass |
| `evidence/T1-tools.green.log` | After: 47 tool tests pass |
| `evidence/T1-killed-run.green.log` | The proof end to end |
| `evidence/T1-test-services-mutations.log` | The eight breaks of this task: 8 caught by behavioural tests, 0 missed |
| `evidence/T1-test-services-mutations.run1-vacuous.log` | The first complete run, kept: its harness counted BLD-012 and could not see failing serve tests |
| `evidence/T1-M1-service-mutations-rerun.log` | M1's service breaks run again with the moved line: 11 caught, 1 missed (older than this task; see "Not covered") |

## The tests were tested

Eight breaks, in `T1-test-services-mutations.sh`. Each must be caught by the serve tests, the tool tests or the
killed-run proof:
- the setting read but the input never watched;
- any value taken;
- the input watched without the setting;
- the end of the input never told;
- the test services started without the setting;
- the reaper stopping a service whose test is still running;
- the reaper ignoring the mark;
- the reaper not knowing a rebuilt binary.

The first run of the breaks was stopped part way by the session's tool, which ran short of memory while another job
on the machine was using most of it. It left the working tree as it was, and no service behind: the services of the stopped run stopped by
themselves.

**The runs that count (4 December):**
- `evidence/T1-test-services-mutations.log`: **8 caught, 0 missed.** Each break is caught by a behavioural test: a
  serve test, a tool test or the killed-run proof. BLD-012 is not counted (see "What self-verification found").
- `evidence/T1-M1-service-mutations-rerun.log`, M1's service breaks with the moved line: **11 caught, 1 missed.** The
  missed one is "a preview needs a key". That miss is not from this task; see "Not covered".

## What self-verification found

- **The first complete run of the breaks proved nothing (4 December).** It reported "8 caught, 0 missed", but the
  harness would have reported that for any break:
  - it ran `cargo test -q`, and in quiet mode the test runner prints no `test <name> ... FAILED` line, so a failing
    serve test was never counted;
  - it counted BLD-012 ("every break still finds its text"), which fails whenever a break is applied, because the
    break itself removes the text.
  
  Two breaks ("any value taken", "the input watched without the setting") were "caught" by BLD-012 alone. The harness
  now runs the serve tests without `-q` and leaves BLD-012 out of the count. The run is kept as
  `evidence/T1-test-services-mutations.run1-vacuous.log`, and the run that counts is
  `evidence/T1-test-services-mutations.log`.
- **The services of a killed test run stopped by themselves, for real.** The break run that the session's tool
  stopped had started test services; none was left after it.
- **No test covered a binary rebuilt since the service started.** Writing the breaks showed it. That was the
  situation of 30 November, when the 52 services ran binaries replaced since. A fifth tool test now covers it.
- **Reading the input on Tokio's pool would have hung the stop.** At its end, the runtime waits for its blocking
  threads. A SIGTERM with the pipe still open would then have waited for ever. The read is on a plain thread.

## Not covered

- **M1's break "a preview needs a key" is no longer caught. This is older than this task, found by its re-run.**
  - **Why:** `serve.rs` turns a missing idempotency key into `"dry-run"` for a preview. Since M2's task 4, the gate does
    the same itself (`None if dry_run => "dry-run"` in `ledger-gate`, guarded by M2's own break of that name).
  - **So:** the line in `serve.rs` has done nothing that a test can see since then, and removing it breaks nothing.
  - **Follow-up (not this task, which is about test services):** remove the line and retire M1's break, or keep it on
    purpose and say so. Logged for M5 as a small clean-up.

- A killed test's throwaway database is left behind. `TestDb` drops it when the test ends normally, as before. The
  databases left by killed runs are a separate clean-up, not part of this task.
