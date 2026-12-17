# Verification report: M7, task 5f: saved reports

| | |
|---|---|
| Milestone | M7 Shared services |
| Task | T5f of `docs/design/m7-shared-services.md` ("Task 5f in detail") |
| Case | RPT-012 (`docs/design/test-cases/phase-1-first-shop.md`, section 4) |
| Date | 6 December 2026 |
| Verdict | **Verified.** A question is saved under a code and run again as saved: the same rows as the question asked directly, as whoever asks, with the report and its version named. It is checked when saved and again when run. A pack brings reports and takes them with it. With this part every case of the reporting model, RPT-001 to RPT-014, has its tests |

## What was built

- **`report.save`, `report.retire`** (commands, group `configuration`) and **`report.run`, `report.list`** (reads, group
  `journal-read`). Registry `m7.7`.
- **A saved report is a question kept under a code:** the inputs of `report.query` as given. It is checked against the
  model when it is saved. It runs as its asker: scope and field classes are the asker's. A period given at the run
  takes the place of the saved one.
- **A pack brings reports** in `[[reports]]`, saved by the installer; removal retires them. The reference pack
  `ref-reports`.
- **Migration 0046:** `control.saved_report`, `control.save_report`, `control.retire_report`.

## What it must do

| Case | Test | Result |
|---|---|---|
| RPT-012 at the gate: a report saved and run gives the rows of the question asked directly, and names itself and its version; run by the manager of one shop it gives that shop's rows; a period at the run replaces the saved one; any other input at the run is refused. Saved again: version 2, version 1 retired by the same event. The list shows each live report with its question as given. Retired: it no longer runs, is not retired twice, and saved once more is the next version | `rpt_012_a_saved_report_runs_as_saved` | Passed |
| A question that does not build is not saved (seven cases, each named, nothing written). A measure retired since: a fault at the run, naming it. Saving is configuration (manager, accountant, staff: exit 5); running and listing read the journal. The classes are the asker's: a report grouped by a cost field, saved by the owner, is refused to a clerk without the class | `a_report_is_checked_when_it_is_saved_and_again_when_it_is_run` | Passed |
| Through `tql` and `ledgerd pack`: `tql report save` in the words of the question; `tql report run` equals `tql report query`; `--period` at the run; a question that could not be asked is not saved (exit 4); a pack's report runs and is listed with origin `pack` beside the business's own; the pack removed, its report is retired and the business's stays; `tql report retire` | `rpt_012_saved_reports_through_tql_and_a_pack` | Passed |
| The planner: a pack's report is saved after the measures it asks for (the core's, this pack's or a required pack's); removed, it is retired; changed, saved again; dropped, retired | `a_pack_s_report_is_saved_and_retired_with_its_pack` | Passed |
| Every earlier case | `scripts/check` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo build -p ledgerd -p tql
scripts/capped cargo test -p ledger-services --test pack_plan
scripts/capped cargo test -p ledger-gate --test saved_reports
scripts/capped cargo test -p ledgerd --test packs
CARGO_INCREMENTAL=0 timeout 7200 verification/M7/T5f-saved-reports-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T5f-gate.red.log` | Before the code: "there is no command report.save" |
| `evidence/T5f-saved-reports.green.log` | After: the planner, the gate's saved reports, reports, measures, field measures, registry, functions and handlers, the packs and reports through `ledgerd` and `tql`, the served commands, the migrations |
| `evidence/T5f-saved-reports-mutations.red.log` | Fourteen breaks, fourteen caught |
| `evidence/T5f-rerun-*.red.log` | Seven earlier break scripts of M7 run again: all caught |

**Two tests were written with or after their code:** the planner's test of a pack's reports, and the test through
`tql`. The gate's tests were red first. The breaks show that each fails when the code is wrong.

## The tests were tested

Fourteen breaks in `T5f-saved-reports-mutations.sh`, each caught:

- **The functions (migration 0046):**
  - a report saved again leaves its earlier version live;
  - a retired report still runs;
  - a report the installer saves is the business's;
  - the next version of a report is not the next;
  - a report's name is kept when it is empty.
- **The gate:**
  - a period given at the run is ignored;
  - the answer does not name the report;
  - a retired report is run;
  - the list shows retired reports;
  - a question that does not build is saved;
  - the report's own code is kept in its question.
- **The planner:**
  - a pack's report is kept when the pack is removed;
  - a changed report stops an upgrade;
  - the core's measures are not known to the planner.

**Seven earlier scripts of M7 were run again,** because this task changed the planner and the gate's reports:
`T1-pack-plan` 16 of 16, `T4-remove` 15 of 15, `T4b-upgrade` 12 of 12 (one break re-pointed), `T5e-field-measures` 18
of 18 (one re-pointed), `T5-reporting` 23 of 23, `T5b-measures` 16 of 16, `T5c-fields` 15 of 15.

## What self-verification found

- **A pack's report was recorded as the business's own.** The function asked the event for the actor, and the event
  is written at the command's end, after the function has run. It reads the session's actor now, as the gate set it.
  The test through `ledgerd pack` caught it: the list showed `business` for the pack's report.
- **My tests reused the keys of their own fixture** (`r1`, `s1`), and the gate answered "the key was used for another
  request". The tests have keys of their own.

## Not covered

- **Periods that move with the day** ("this month", "last month"). A saved report keeps a fixed period or none; the
  period is given at the run.
- **A report saved by one person for themselves only.** A saved report is the business's.
- **Sending a report on a schedule, or as a document:** exports and documents are task 8.
