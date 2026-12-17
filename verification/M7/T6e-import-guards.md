# Verification report: M7, task 6e: what guards an import

| | |
|---|---|
| Milestone | M7 Shared services |
| Task | T6e of `docs/design/m7-shared-services.md` ("Task 6e in detail") |
| Cases | IMP-010, IMP-013, IMP-014 (`docs/design/test-cases/phase-1-first-shop.md`, section 5) |
| Date | 7 December 2026 |
| Verdict | Passed. 793 tests pass; 8 breaks of 8 caught, and 140 of 140 in two earlier scripts run again. The import is complete: IMP-001 to IMP-014 |

## What was built

- **`import.cancel`** (command, group `master-data`, registry `m7.12`): a batch none of whose rows is applied yet
  (uploading, uploaded, mapped, previewed) is cancelled; the answer says what it was. A batch applied or partly
  applied is refused (its rows are events), and one cancelled already. Every step after refuses a cancelled batch.
- **A batch applied may be applied again** (a correction to task 6d): every row is `done`, nothing is run, and the
  answer says `applied`. Two applies at once, or a page sent again after a lost answer, record each row once.
- **A row whose command another apply committed at the same moment** (a replay of its key) is `done` in the answer.
- **Migration 0051:** `control.cancel_import`; `control.apply_import` replaced (a batch applied takes the record of a
  page again).
- **The import is complete:** upload, map, preview, apply and cancel (IMP-001 to IMP-014).

## What it must do

| Case | Test | Result |
|---|---|---|
| IMP-013 at the gate: a batch uploaded, mapped or previewed is cancelled, and says what it was; sent again with its key, a replay; with another key, refused (cancelled already); map, preview and apply refuse it; a batch applied or partly applied is refused, saying so; a batch not there; who may not bring master data in may not cancel (exit 5); its event keeps no cell | `imp_013_a_batch_is_cancelled_before_it_is_applied` | Passed |
| A batch applied, applied again: every row as it was, still applied; a cancelled batch refused by apply and by the plan for apply | `imp_006_the_command_records_each_row_as_the_database_finds_it`, `apply_is_refused_where_the_batch_does_not_take_it` | Passed |
| IMP-013 through `tql`: a previewed batch cancelled; apply refused, saying so; nothing written; the list shows it cancelled | `imp_013_a_batch_is_cancelled_before_apply` | Passed |
| IMP-010: a person who may bring files in and add parties, not items: the preview of an items file says `forbidden` for every row; apply fails every row, `forbidden`, counted; nothing written. A person who may preview and not apply is refused before any row is run (exit 5) | `imp_010_an_import_cannot_exceed_its_person` | Passed (as task 6d built it) |
| IMP-014: two applies of one batch at the same moment, each with its own key: both answers say applied; between them each row is applied once and done in the other; forty `party.add` events, forty parties, each row recorded once with its event | `imp_014_two_applies_of_one_batch_at_once` | Passed (six runs) |
| A held row approved by another person, then the batch applied again: applied, every row done, the record updated | `a_held_row_approved_then_the_batch_applied_again` | Passed (as task 6d built it) |
| The first batch's last page sent again with its key, after the batch is applied: a replay, every row done, nothing run | `imp_006_and_008_a_file_applied_then_the_same_file_again` | Passed |
| The schema, the functions, the registry (`m7.12`), the served commands, CLI-010 | `schema.rs`, `holds.rs`, `registry_version.rs`, `serve.rs`, `tql_service.rs` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo build -p ledgerd -p tql
scripts/capped cargo test -p ledger-gate --test import_guards --test import_apply
scripts/capped cargo test -p ledgerd --test import_apply
CARGO_INCREMENTAL=0 timeout 14000 verification/M7/T6e-import-guards-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T6e-gate.red.log` | Before the command: "there is no command import.cancel" |
| `evidence/T6e-gate-apply.red.log` | Before the correction: a batch applied, applied again, is refused |
| `evidence/T6e-service.red.log` | Before the code: IMP-013 ("there is no command or read import cancel") and IMP-014 (the slower apply refused) fail; IMP-010 and the held row pass, as task 6d built them |
| `evidence/T6e-import-guards.green.log` | After: the whole workspace, 793 passed, 0 failed |
| `evidence/T6e-import-guards-mutations.red.log` | Eight breaks, eight caught (the second run; the first missed one, see below) |
| `evidence/T6e-rerun-*.red.log` | Apply's and the preview's break scripts run again: 140 breaks, all caught (14:47 to 15:34) |

## The tests were tested

Eight breaks in `T6e-import-guards-mutations.sh`, each caught by a test that fails (none by a build that fails):

- **The gate (2):** a batch applied not planned for apply; `import.cancel` doing another function's work.
- **The database (5):** a batch applied or partly applied cancelled; a batch cancelled not said to be cancelled
  already; a batch cancelled keeping its state; the answer not saying what the batch was; a batch applied not recorded
  again.
- **The service (1):** a row committed by another apply at the same moment called applied.

**Two earlier scripts were run again,** because this task replaced or changed what they break:

| Script | Caught | Why again |
|---|---|---|
| M7 `T6d-import-apply` | 43 of 43 | `control.apply_import` replaced (its breaks re-pointed to 0051); the plan for apply and the service's apply changed |
| M7 `T6c-import-preview` | 97 of 97 | The plan of a page (`Gate::import_plan`) changed |

- **After each run:** no file left broken, no service left running, no stray file.
- **The anchor check:** 1,092 anchors, each on exactly one line.

## What self-verification found

- **Two applies at once showed task 6d's refusal of an applied batch was wrong:** the slower apply was refused and the
  answers did not agree. Corrected in the design first, then the tests of task 6d changed with it, then the code.
- **Two cases needed no new code:** task 6d already ran each row as its person, and made a held row done once
  approved. Their tests were written first and passed.
- **The first break run missed one break,** "a batch cancelled is not said to be cancelled already": the test asked
  for the word "cancelled", which every refusal of that batch holds (it names the state). The refusals' own words are
  asked for now; the break was caught by hand, and the script run again.
- **Whether the two applies really meet** was checked, not assumed: with the replay's branch broken by hand the test
  failed four runs of four.
- **The new migration replaces `control.apply_import`,** so task 6d's breaks on it were re-pointed, and its script run
  again with the preview's.

## Not covered

- **Reversing an import:** each row is an ordinary event, reversed as any event is.
