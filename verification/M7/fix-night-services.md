# Verification report: a fix found in M7's task 6b: a test service followed the time of day

| | |
|---|---|
| Milestone | M7 Shared services (the fault is M6's: task 2, the nightly jobs) |
| Fix of | `verification/M6/T2-nightly.md`, found on 7 December 2026 by task 6b's break run, the first made at night |
| Date | 7 December 2026 |
| Design | `docs/design/m6-foundation-exit.md`, "Correction (7 December 2026)" |
| Verdict | **Passed.** The whole suite passes at night; 78 breaks of 78 caught, run from 04:17 to 05:28 Singapore time, inside the night's four hours |

## What was wrong

- **Every test service ran the nightly jobs.** A service runs the verification once a night, from 02:30 to 06:30 in
  the business's time zone, and records it as an event (`audit.checkpoint`). That is right for a real service. A test
  service did the same.
- **So some tests passed by day and could fail by night.** A test that counts events, or compares a record with its
  answer key, found one event more than it wrote. `a_command_its_preview_and_a_read_over_http` failed 6 times of 10
  between 03:53 and 03:55 Singapore time: in the run looked at, the checkpoint was written 7 ms after the test's own
  event.
- **A break was caught for the wrong reason.** "The service's loop runs a nightly kind whenever" (M6, task 2) was caught
  by `w1_001` only, through that one event too many. By night the same test fails on the code as it is.
- **Break runs at night could not be trusted.** Two of task 6b's re-runs ended `NOT RESTORED`, and a break could be
  counted as caught by a test that failed because of the hour.
- **Not seen before:** no break run and no full check had been made between 02:30 and 06:30 since M6's task 2.

## What was built

- **`Gate::run_due_jobs(kinds, worker)`** (`crates/ledger-gate/src/jobs.rs`): one pass. Each of `kinds` that is due is
  run once, in the usual order; the answer says what each did. The decision "is it due" left `ledgerd`'s loop, where no
  test could reach it without a real clock.
- **`LEDGER_JOBS`** (`crates/ledgerd/src/serve.rs`): the kinds a service runs itself, with a comma between them. Unset:
  all four, as before. An empty value or a word that is no kind stops the start (exit 78), naming the kinds. When it is
  set, the service says at every start which jobs are its own.
- **One command for every test service** (`crates/ledgerd/tests/support/mod.rs`, `service_command`): the database's
  settings, a port the system chooses, the stop with its input, and `LEDGER_JOBS=expire,follow-up`. The three harnesses
  (the shared one, `serve.rs`'s and `crash.rs`'s) start from it.
- **`TestDb::zone_at(hour)`** (`crates/ledger-kernel/src/testing.rs`): the fixed time zone where it is that hour now. A
  test of the nightly jobs puts its business where it is four in the night, or noon, whatever the hour it is run at.
- **`scripts/bench`** starts its service with the jobs of every tick only: it times the verification itself.
- **Two breaks of M6 re-pointed** to where the pass is now (tasks 1 and 2).
- **The operator notes** (`docs/OPERATING.md`): the setting, and how to tell that the nightly checks are not being run.

No migration. No command, input or read changed: the registry's version stays.

## What it must do

| Case | Test | Result |
|---|---|---|
| At noon a pass over all four runs the two of every tick and writes no event; at four in the night it runs all four in order, with one checkpoint; a second pass that night runs the two of every tick only | `one_pass_runs_each_kind_that_is_due_once` (`ledger-gate/tests/nightly.rs`) | Passed |
| A pass given `verify`, `expire`, `verify` runs `expire` then `verify`, each once; given none, nothing | `a_pass_runs_only_the_kinds_it_is_given` | Passed |
| The hour of a nightly kind cannot be read: the two of every tick run, the nightly kinds do not, and each says why | `a_kind_whose_hour_cannot_be_read_is_not_run_and_says_so` | Passed |
| `LEDGER_JOBS` empty, a word that is no kind, a list with one, an empty word in a list: exit 78, the setting and the kinds named, nothing listened on | `a_wrong_value_of_the_jobs_setting_is_refused_at_start` (`ledgerd/tests/jobs.rs`) | Passed |
| At four in the night, a hold past its time, a service told `verify, verify`: one verification recorded, no run of another kind, the hold left; at start it says its jobs | `the_service_runs_the_jobs_it_is_told_and_no_other` | Passed |
| The same, no setting: all four kinds in order, the hold voided, one checkpoint, and nothing said about the setting | `without_the_setting_the_service_runs_every_kind_that_is_due` | Passed |
| The command of every test service carries `LEDGER_JOBS=expire,follow-up`, the port and the stop | `a_test_service_runs_the_jobs_of_every_tick_only` | Passed |
| The whole suite at night | `cargo test --workspace`, three times between 04:05 and 04:16 Singapore time, inside the night's four hours | Passed |

**How a service test knows a pass is over:** the verification is the last kind of a pass. Once its run is `done`, what
the pass did not do can be said without waiting.

## Run it again

```
scripts/capped cargo test -p ledger-gate --test nightly --test jobs
scripts/capped cargo test -p ledgerd --test jobs --test serve
timeout 3000 verification/M7/fix-night-services-mutations.sh
timeout 3000 verification/M6/T2-nightly-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/fix-night-gate.red.log` | The gate's three tests of a pass before the pass was there: they do not build (`run_due_jobs` is not a method) |
| `evidence/fix-night-service.red.log` | The service as it was, under the new tests: a wrong `LEDGER_JOBS` starts the service, and a service told `verify` runs all four kinds. Two tests pass already: all four kinds without the setting (the behaviour was there; a test of it that needs no clock was not), and the test service's command (the harness was changed first) |
| `evidence/fix-night-services.green.log` | The whole workspace at 04:13 Singapore time: 752 passed, 0 failed |
| `evidence/fix-night-fault-points.green.log` | The crash test and the job tests in the build with fault points: 8 passed |
| `evidence/fix-night-services-mutations.red.log` | The fix's 14 breaks: each makes a test fail; the code restored, the tests pass again |
| `evidence/fix-night-rerun-*.red.log` | Seven earlier scripts run again on the fix, 64 breaks: all caught, each script ends restored |

## The tests were tested

`verification/M7/fix-night-services-mutations.sh`: 14 breaks, each on one line of the code, each caught by a test, the
code restored after and the tests passing again.

| Break | Caught by |
|---|---|
| **The pass at the gate** | |
| A pass runs a kind it was not given | `a_pass_runs_only_the_kinds_it_is_given`, `the_service_runs_the_jobs_it_is_told_and_no_other`; at night the M1 test too |
| A pass does not run a kind that is due | `one_pass_runs_each_kind_that_is_due_once` and 4 more |
| A kind whose hour cannot be read is passed over in silence | `a_kind_whose_hour_cannot_be_read_is_not_run_and_says_so` |
| A kind whose hour cannot be read does not say why | the same |
| **The setting** | |
| The service runs every kind whatever it is told | `the_service_runs_the_jobs_it_is_told_and_no_other`; at night the M1 test too |
| Without the setting the service runs no job | `without_the_setting_the_service_runs_every_kind_that_is_due` |
| A word that is no kind is passed over | `a_wrong_value_of_the_jobs_setting_is_refused_at_start` |
| A space beside a comma is refused | `the_service_runs_the_jobs_it_is_told_and_no_other` |
| A wrong value is refused without naming the setting | `a_wrong_value_of_the_jobs_setting_is_refused_at_start` |
| The service does not say which jobs are its own | `the_service_runs_the_jobs_it_is_told_and_no_other` |
| The service says the jobs as written, not its own | the same |
| **The test services** | |
| A test service runs the nightly jobs too | `a_test_service_runs_the_jobs_of_every_tick_only`; at night the M1 test too |
| A test service does not stop with its input | `a_test_service_runs_the_jobs_of_every_tick_only` |
| The zone of a test is three hours off | `one_pass_runs_each_kind_that_is_due_once` and 3 more |

**"At night the M1 test too"** is the fault itself, shown on purpose: with the nightly jobs back in a test service,
`a_command_its_preview_and_a_read_over_http` fails again between 02:30 and 06:30. Each of those three breaks is also
caught by a test that does not depend on the hour.

**Earlier scripts run again on the fix**, because it changed their code or their harness:

| Script | Why again | Breaks caught |
|---|---|---|
| `verification/M6/T2-nightly-mutations.sh` | one break re-pointed to the pass; the nightly tests use `zone_at` | 12 of 12 |
| `verification/M6/T1-jobs-mutations.sh` | one break re-pointed to the pass | 7 of 7 |
| `verification/M6/T3-bypass-mutations.sh` | its services start from the one command | 5 of 5 |
| `verification/M5/T1-test-services-mutations.sh` | the harness it breaks was changed | 8 of 8 |
| `verification/M4/T7-failures-mutations.sh` | `serve.rs`; `crash.rs` starts from the one command | 9 of 9 |
| `verification/M1/T6-service-mutations.sh` | `serve.rs` and its tests | 11 of 11 |
| `verification/M3/T3-actors-mutations.sh` | the script that ended `NOT RESTORED` in task 6b's run | 12 of 12 |

- **All eight scripts ran between 04:17 and 05:28 Singapore time**, the hours in which a break run could not be trusted
  before. Each ended with the tests passing on the code as it is.
- **"A pass runs a nightly kind whenever"** (M6, task 2) is now caught by `one_pass_runs_each_kind_that_is_due_once`, at
  noon in the test's zone: no longer through one event too many in the first day's record.
- **`scripts/check-break-anchors`:** 891 anchors, each on exactly one line.

## What self-verification found

- **The failing test was not the task's.** Task 6b's break run ended with two scripts `NOT RESTORED`. The test that
  failed on the code as it is was an M1 test of the service. Its events were printed: the second was the job's
  checkpoint. The mapping was set aside and this was fixed first.
- **The same test passed 4 times of 10.** The checkpoint and the test's own event race: a test that fails now and then
  at night is worse than one that always fails.
- **A break lost its target.** The new setting's refusal was first written like the statement limit's, and M4's break
  "a limit that cannot be read is ignored" then matched two lines. `scripts/check-break-anchors` said so. The setting
  is now read in one function of its own.
- **Two M6 breaks pointed at the loop that moved.** Both were re-pointed to the pass at the gate, and their scripts run
  again (below).
- **An unused import showed in the fault-points build only.** `crash.rs` is built with fault points alone; the second
  lint pass found it.
- **One test was written after its code:** `a_kind_whose_hour_cannot_be_read_is_not_run_and_says_so`. Its two breaks
  show whether it bites.

## Left as it is

- **The hand-check sheets and proof scripts of M3 to M6** start a service as an operator does (`HAND-CHECK-rehearsal.sh`,
  `T4-proof.sh`, `T1b-proof.sh`, `T5-restore-drill.sh`). Between 02:30 and 06:30 Singapore time their record holds the
  night's checkpoint as well. They show a real service and were not changed. The next sheet (M7's exit) says so.
- **A break of M1's task 6 leaves one service running.** "Health does not reach the database" makes
  `without_the_setting_a_closed_input_changes_nothing` fail before it stops its service, and that service has no stop
  with its input (the test is about that), so the reaper does not know it. Seen after this run: one `ledgerd serve`
  with no parent, stopped by hand. Older than this fix (M5, task 1). The harness of `serve.rs` needs a stop when a
  test ends early; it comes with task 6b, which runs that script again.
- **The tests leave small folders in the system's temporary folder** (the new job tests too: two short files a run).
  The suite did so before; a clean-up is a task of its own.
- **`scripts/bench` was not run again:** its figures were taken by day. That a setting reaches a service started its way
  (`systemd-run --scope`) was checked by hand: `LEDGER_JOBS=nightly` stops the start with exit 78.
