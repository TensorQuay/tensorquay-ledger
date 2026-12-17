# Verification report: M6, task 1: the jobs

| | |
|---|---|
| Milestone | M6 Foundation exit |
| Task | T1 of `docs/design/m6-foundation-exit.md` ("Task 1 in detail"; sections 5 and 6; decision 0010) |
| Cases | JOB-002, JOB-004, JOB-006; one worker at a time per kind |
| Date | 5 December 2026 |
| Verdict | **Verified.** Each run of a job is recorded. One worker at a time holds a kind. A worker killed in the middle of a run (a real process, aborted) leaves its run `running`; the next worker marks it `abandoned`, does the rest, and each hold is voided once. Every write of a job is by the actor `job` |

## What was built

- **Migration 0031:**
  - `control.job_run`: kind, worker, start, end, status, outcome; outside the chain, as decision 0010 says.
  - The service's only ways to it: `control.job_begin` (abandons the kind's `running` rows, records the new run),
    `control.job_end` and `control.job_runs`.
- **`ledger-gate`, module `jobs`:**
  - `JobKind` (`expire`, `follow-up`) and `JobRun` (`Busy`, or `Ran` with its id, status and outcome).
  - `Gate::run_job`: takes the kind's session advisory lock on a connection of its own, records the run, does the kind's
    work (the existing `expire_due` and `follow_up_due`), records how it ended, and unlocks. If the unlock fails, the
    connection is closed instead of returned to the pool.
- **The fault point `job.after-one`,** in a test build only: the process aborts after the first item of a run.
- **`ledgerd`:**
  - the serve loop runs every kind through `run_job` at each tick;
  - `ledgerd job run <kind>` runs one kind once for the operator and prints the run as JSON (exit 2 names the kinds
    for an unknown one).

## What it must do

| Case | Test | Result |
|---|---|---|
| JOB-002, JOB-006: a held command and a hold past their time each expire as an event of `job`; the run is `done`, counting 2; a second run counts 0 and voids nothing twice | `job_002_held_commands_and_holds_past_their_time_expire_as_events_of_the_job` | Passed |
| One worker at a time: while another holds the kind's lock, `run_job` is `Busy` and records nothing; another kind still runs; once the lock is free, the kind runs | `a_second_worker_finds_the_kind_busy_and_writes_nothing` | Passed |
| JOB-004 at the gate: a run left `running` by a dead worker that had voided the first hold is `abandoned` (naming who found it); the second hold and the request are done; each hold is voided once | `job_004_a_run_left_running_by_a_dead_worker_is_abandoned_and_its_work_done_once` | Passed |
| JOB-006: every event keyed by a job (`expire:`, `follow-up:`, `close:`) is by `job`; three events by `job` in all | `job_006_every_write_of_a_job_names_the_job` | Passed |
| The kinds are named; an unknown word names both | `the_kinds_are_named` | Passed |
| `ledgerd job run expire` runs once and prints the run | `ledgerd_job_run_runs_a_kind_once_and_prints_the_run` | Passed |
| `ledgerd job run nightly` exits 2, naming the kinds | `an_unknown_kind_is_named` | Passed |
| JOB-004 with a real process: `ledgerd job run expire` with `job.after-one` aborts after voiding the first hold, its run `running`; a second `ledgerd job run expire` voids only the second; each hold once; runs `abandoned`, `done` | `job_004_a_killed_worker_s_job_is_run_by_another_once` (feature `fault-points`) | Passed |
| Every earlier case | `scripts/check` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo test -p ledger-gate --test jobs
scripts/capped cargo test -p ledgerd --test jobs
scripts/capped cargo test -p ledgerd --features fault-points --test jobs
CARGO_INCREMENTAL=0 timeout 3500 verification/M6/T1-jobs-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T1-jobs.red.log` | Before the code: the tests do not build (no `jobs` module, no `run_job`) |
| `evidence/T1-jobs.green.log` | After: the gate's five tests, and `ledgerd`'s three with the fault points |
| `evidence/T1-jobs-mutations.red.log` | Seven breaks, seven caught |

## The tests were tested

Seven breaks in `T1-jobs-mutations.sh`, each caught:
- a second worker runs a kind another holds;
- a dead worker's run is never abandoned;
- a run that did its work is recorded as failed;
- a run does not say what it did;
- expiry is written by the owner, not the job;
- the service's loop runs only expiry;
- a kind's work is not run.

## What self-verification found

- **Two lines of the new code repeated the anchors of earlier breaks.** The fault point's `std::process::abort();` and
  `job run`'s sign-in line were each the same text as a break of M4 and M1, so those breaks could no longer find their
  line once (BLD-012). The new lines are worded differently; every anchor is again found once.
- **Deliberate lists updated:**
  - the service role's allowed functions (three new ones);
  - the migrations, now 31.

## Not covered

- **A lock that is never released while its worker lives** is not observable from outside: the same session can take it
  again. If the unlock fails, the connection is closed, which ends the lock with it.
- **`ledgerd job run` signs in as the service role** like `serve`. No test fails if it used the owner's role instead,
  because the job's functions work for both. The role is read from the same settings as `serve`'s.
- **The nightly kinds** (reconciliation and verification) are task 2.
