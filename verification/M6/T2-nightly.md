# Verification report: M6, task 2: reconciliation and the nightly verification

| | |
|---|---|
| Milestone | M6 Foundation exit |
| Task | T2 of `docs/design/m6-foundation-exit.md` ("Task 2 in detail"; sections 6.2 and 6.3; decision 0010) |
| Cases | JOB-001, JOB-003, JOB-005; the job's own commands; the nightly schedule |
| Date | 5 December 2026 |
| Verdict | **Verified.** Every balance is reconciled with the entry lines it summarises: posted and pending-out, money and quantities, open holds only. Clean data writes nothing. A tampered balance, a tampered hold, a deleted balance row and a tampered quantity are each found and raised as one task, never a second. The whole chain is verified nightly and recorded by an event; a changed event is found and raised. Only the job may write either record. Through `ledgerd`, the same |

## What was built

- **Migration 0032:**
  - `kernel.reconcile`, the comparison;
  - `control.report_differences` and `control.record_checkpoint`, the two records;
  - `control.nightly_due`, the schedule;
  - the job's permissions.
- **The gate:**
  - two built-in commands, `reconcile.report` and `audit.checkpoint`, refused to anyone but the job (rule `job.only`);
  - `JobKind::Reconcile` and `JobKind::Verify`;
  - `Gate::job_due`.
- **`ledgerd`:** the serve loop runs a nightly kind only when it is due. `ledgerd job run reconcile` and `ledgerd job run
  verify` run them at any time.

## What it must do

| Case | Test | Result |
|---|---|---|
| JOB-005: a shop with money, stock, an open hold and a voided one reconciles with a count of 0; no event, no task | `job_005_clean_data_reconciles_with_nothing_written` | Passed |
| JOB-001: 5.00 added to CASH by SQL as the owner. One `reconcile.report` by `job`, one task naming CASH, SGD, 55.00 and 50.00. The next run opens no second task | `job_001_a_tampered_balance_is_found_and_raised_as_a_task` | Passed |
| A tampered pending-out and a deleted balance row: two differences, each named | `a_tampered_hold_and_a_missing_balance_are_found_too` | Passed |
| A tampered quantity: named with its SKU, 4 against 3 | `a_tampered_quantity_is_found` | Passed |
| JOB-003: the checkpoint by `job` holds the number of events and the latest hash `audit.verify` gives | `job_003_the_nightly_verification_records_the_latest_hash` | Passed |
| An event changed by the administrator: the checkpoint says not ok, at event 2, and a `chain` task opens | `a_broken_chain_is_recorded_and_raised_as_a_task` | Passed |
| The owner's `audit.checkpoint` and `reconcile.report` are refused, rule `job.only` | `only_the_job_writes_a_report_or_a_checkpoint` | Passed |
| A nightly kind is due from its hour (02:00 local) until four hours after it, once: not at 01:59 or 06:00; not again after a done run | `a_nightly_kind_is_due_once_a_night_within_four_hours_of_its_hour` | Passed |
| Through `ledgerd`: a fresh business reconciles clean and verifies. After the administrator changes event 2, `ledgerd job run verify` reports not ok at event 2 and the task says so | `T2-nightly-proof.sh`, in the green log | Passed |
| Task 1's job tests, and every earlier case | `jobs.rs`; `scripts/check` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo test -p ledger-gate --test nightly --test jobs
scripts/capped cargo build -p ledgerd && verification/M6/T2-nightly-proof.sh
CARGO_INCREMENTAL=0 timeout 3500 verification/M6/T2-nightly-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T2-nightly.red.log` | Before the code: the tests do not build (no `Reconcile` or `Verify`) |
| `evidence/T2-nightly.green.log` | After: the nightly and job tests, and the proof through `ledgerd` |
| `evidence/T2-nightly-mutations.red.log` | Twelve breaks, twelve caught |
| `evidence/T1-jobs-mutations.red.log` | Task 1's seven breaks again, after this task rewrote the lines three of them touch: seven caught |

## The tests were tested

Twelve breaks in `T2-nightly-mutations.sh`, each caught:
- **Reconciliation:**
  - posted money not reconciled;
  - posted quantities not reconciled;
  - pending-out money not reconciled;
  - a resolved hold still counted as open;
  - clean data writing a report;
  - a difference already open opening a second task.
- **Verification:**
  - the verification not recorded;
  - a broken chain raising no task.
- **The job's commands:** anyone writing the job's report or checkpoint.
- **The schedule:**
  - a nightly kind due all day;
  - a nightly kind running again after a done run;
  - the service's loop running a nightly kind whenever.

## What self-verification found

- **A service started in the day wrote last night's checkpoint** into the first thing it served. A nightly kind was
  due "after its hour with no run done", so at 11:00 the verification ran at once. W1-001's count of events went from 28
  to 29.
  - **Fix:** a nightly kind is due only from its hour until four hours after it. A service down for a while at night
    still catches up.
  - The design is updated.
- **The first tests were all money, with no resolved hold.** A reconciliation that ignored quantities or counted voided
  holds would have passed. The shop now has stock and a voided hold, and a test tampers with a quantity.
- **One break went unnoticed at first:** a nightly kind running again after a done run. After the window was added, the
  only check of it was at 09:00, outside the window anyway. A check inside the window was added, and it is caught.
- **Three of task 1's breaks pointed at lines this task rewrote.** They were re-pointed and task 1's breaks run again:
  seven of seven.

## Not covered

- **The whole chain is verified every night,** not from the last checkpoint. One verifier, no second copy. Task 8
  measures a year's chain against its two-minute budget.
- **The service loop's schedule is proved by the first day's count of events,** which holds outside the nightly window
  (06:00 to 02:00 local). A run of the check between 02:00 and 06:00 would see the nightly kinds run, as they should.
- **Reconciliation's single moment** (REPEATABLE READ, read only) is not observed by a test: it would need a write
  between two of its reads.
