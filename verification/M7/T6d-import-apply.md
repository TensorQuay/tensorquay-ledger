# Verification report: M7, task 6d: an import's apply

| | |
|---|---|
| Milestone | M7 Shared services |
| Task | T6d of `docs/design/m7-shared-services.md` ("Task 6d in detail") |
| Cases | IMP-006, IMP-007, IMP-008, IMP-009; IMP-011 end to end (`docs/design/test-cases/phase-1-first-shop.md`, section 5) |
| Date | 7 December 2026 |
| Verdict | Passed. 788 tests pass; 43 breaks of 43 caught, and 201 of 201 in three earlier scripts run again; 10,000 rows previewed and applied in 64 s on the capped machine |

## What was built

- **`ledger-services::imports::apply`:** a page of a previewed batch applied. Each row that becomes a command is run
  for real, in order, as the caller, with the row's key (`row_key`) and the import as its source; a failing row does
  not stop the others. The key of the page is asked for before any row is run; there is no dry run (the preview is
  the dry run).
- **The command `import.apply`** (group `master-data`, registry `m7.11`): the record of a page. It plans the page again
  in its own transaction and records each row as the database finds it: `applied` with the event that makes it done,
  `held`, `skipped` or `failed`. The last page decides the batch: `applied`, or `partly_applied`. Its event keeps the
  batch, the mapping's digest, the page and its counts.
- **One function plans a page** (`plan_rows`), for the plan (`Gate::import_plan`, which now takes its step:
  `import.preview` or `import.apply`) and for the record.
- **A row held for approval** is `held`, with its request's number, and is `done` once the request is committed: a
  held command keeps the row's key on its request, and the approval's event is the one the request names. The
  preview says `held` too, and its `done` no longer takes a request's event for a row's.
- **Migration 0050:** `control.import_row` gains `outcome` and `event_id` (its own check refuses an `applied` row
  without an event); `control.import_batch` gains `applied_counts` and `applied_event_id`; `control.import_page`
  replaced (a row's own event, a request pending or committed); `control.map_import` replaced (a batch partly applied
  takes a new mapping); `control.apply_import`.
- **`tql import apply --batch <batch>`:** pages, adds up, lists the rows not applied; `import preview` and
  `import apply` are one function of `tql`. A dry run of apply is the command itself, which the service refuses.
- **`scripts/bench --imports`** also applies the 1,000 and the 10,000 rows, timed.
- **Import is five parts, not four:** cancel, the person's permissions, two applies at once and a held row approved
  and applied again are part 6e.

## What it must do

| Case | Test | Result |
|---|---|---|
| A row held for approval is `held`, after done and before a duplicate | `imports::tests::imp_006_a_row_held_for_approval_is_held_after_done_and_before_a_duplicate` | Passed |
| IMP-006, IMP-007 at the gate: `import.apply` records each row as the database finds it: a row whose command committed under its key is applied with that event; a duplicate skipped; every other row failed, a row never run among them; the batch's state and counts at the last page; its event keeps no cell. After a fix to the mapping (a batch partly applied takes one; mapped, apply says "preview it first"), the rows applied before are done whatever their new key, and keep their first events; an apply in two pages decides the batch at the last, from every row | `imp_006_the_command_records_each_row_as_the_database_finds_it` | Passed |
| Apply is refused for a batch with no mapping, mapped but not previewed (also at the plan), a page beyond it, as a dry run, for a mapping changed since (exit 6), and for a batch applied or cancelled, saying its state (also at the plan); nothing is recorded | `apply_is_refused_where_the_batch_does_not_take_it` | Passed |
| A row whose command a rule holds for approval is `held`, with its request, and not run again; once another manager approves it, it is done, and its event is the approval's | `a_row_held_for_approval_is_held_then_done_once_approved` | Passed |
| `tql import apply` pages with keys of their own, adds up, lists the rows not applied; a dry run is the command itself, once, and the service's refusal is the answer | `imp_006_tql_import_apply_pages_and_adds_up` | Passed |
| IMP-006 and IMP-008 through `tql` and the running service: the clean file applied: forty `party.add` events by the importing person, each with the row's key and the import as its source; a dry run of apply refused by the service in its words, also when sent with a key; a request without a key runs no row. The same file again with the same mapping: every row done, no new party event; the second batch's own steps are its audit; the first batch, applied, is refused when its page is sent again | `imp_006_and_008_a_file_applied_then_the_same_file_again` | Passed |
| IMP-007: row 7's grade is not one its field takes: partly applied, 39 applied, row 7 failed naming its column, field and value; the page sent again with its key is a replay of the record; the mapping fixed, previewed and applied: applied, the 39 done, row 7 alone added | `imp_007_a_failing_row_does_not_stop_the_others` | Passed |
| IMP-009: the dups file applied: 35 applied, 5 skipped; with `update`: 37 applied (the two held parties get a new version), 3 skipped | `imp_009_duplicates_are_skipped_or_update_as_the_batch_says` | Passed |
| IMP-011: formula-like text (`=cmd|' /C calc'!A0`, `@SUM(A1)`) and a phone, applied, read back by `tql record get` as the text they were | `imp_011_formula_like_text_stays_text` | Passed |
| An items file applied: three items, twelve variants | `an_items_file_is_applied_with_its_variants` | Passed |
| An item's row refused (its barcode used): `failed` with the command's code and rule; its variants fail too, with `variant.add`'s reason; the other items applied | `an_item_row_refused_fails_with_its_variants` | Passed |
| A row held for approval through the service: `held` with its request; the batch partly applied | `a_row_held_for_approval_is_held_in_the_answer` | Passed |
| Every command and read reached through `tql` (CLI-010), `import.apply` among them | `cli_010_every_command_and_read_of_the_registry_is_reached_through_tql` | Passed |
| The schema, the functions the service may run, the registry (`m7.11`), the served commands; the preview's tests on the plan that now takes its step | `schema.rs`, `holds.rs`, `registry_version.rs`, `serve.rs`, `import_preview.rs` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo build -p ledgerd -p tql
scripts/capped cargo test -p ledger-control --lib imports::
scripts/capped cargo test -p ledger-gate --test import_apply --test import_preview
scripts/capped cargo test -p tql --test tql imp_006
scripts/capped cargo test -p ledgerd --test import_apply
CARGO_INCREMENTAL=0 timeout 14000 verification/M7/T6d-import-apply-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T6d-pure.red.log` | Before the held row: its test fails |
| `evidence/T6d-gate.red.log` | Before the command: "there is no command import.apply" |
| `evidence/T6d-tql.red.log` | Before `tql import apply`: one page, not three |
| `evidence/T6d-service.red.log` | Before the service's step: "there is no command or read import apply" |
| `evidence/T6d-import-apply.green.log` | After: the whole workspace, 788 passed, 0 failed |
| `evidence/T6d-bench.green.log`, `evidence/T6d-bench.json` | The measure, `scripts/bench --imports` on the capped machine: 1,000 parties previewed in 2.1 s and applied in 3.3 s; 10,000 previewed in 20.5 s and applied in 43.3 s, every row applied. The budget of phase 1 is ten minutes for 10,000 rows previewed and applied |
| `evidence/T6d-import-apply-mutations.red.log` | Forty-three breaks, forty-three caught (the second run, 12:40 to 12:55; the first missed four, see below) |
| `evidence/T6d-rerun-*.red.log` | The preview's, the mapping's and the upload's break scripts run again: 201 breaks, all caught (to 14:10) |

## The tests were tested

Forty-three breaks in `T6d-import-apply-mutations.sh`, each caught by a test that fails (none by a build that fails):

- **The pure part (1):** a held row run again.
- **The gate (8):** a held row not said by the plan; a row done, a held row or a duplicate recorded as failed; a row
  whose command did not commit recorded as applied; a batch applied or cancelled planned for apply; a batch mapped not
  told to be previewed first.
- **The command (3):** apply has a dry run; the record looks at no row; the event keeps the inputs.
- **The database (17):**
  - the page: a row's own event does not make it done; a request for approval makes a row done; an approved request
    does not; a row done by its own event recorded without it; a pending request not said; a request not found by its
    event;
  - the mapping: a batch partly applied takes no new mapping;
  - the record: a batch mapped recorded; not told to be previewed first; a page after the last row recorded; a
    changed mapping recorded all the same; every row recorded as failed; an applied row keeps no event; the page's
    counts not counted; no page the last; a batch with a skipped row partly applied; the batch's counts the last
    page's; the batch keeps no event of its apply.
- **The service's step (12):** `ledgerd` gives the apply straight to the gate; rows run without a key or as a dry run;
  a dry run refused as a request without a key; a row run under another key; a held row said to fail; an applied row
  called done; a failed row with no code, or no rule; the record given another mapping; the answer's state before
  the record; a replayed record not said; a row's source not its row.
- **`tql import apply` (2):** a dry run paged; the rows applied listed.

**Three earlier scripts were run again,** each because this task changed or replaced what it breaks:

| Script | Caught | Why again |
|---|---|---|
| M7 `T6c-import-preview` | 97 of 97 | The plan of a page moved into one function; `control.import_page` replaced (its breaks re-pointed to 0050); the service's counting and `tql`'s paging shared with apply |
| M7 `T6b-import-mapping` | 53 of 53 | `control.map_import` replaced (three breaks re-pointed to 0050); the gate's and the service's imports |
| M7 `T6a-import-upload` | 51 of 51 | The gate's imports and `tql` |

- **After the run:** no file left broken, no service left running, no stray file.
- **The anchor check:** 1,084 anchors, each on exactly one line.

## What self-verification found

- **A held command keeps its key on its request** (`approval.request`'s event), and its approval's event is named by
  the request. The preview's `done` took any event under a row's key, so a held row would have been called done. The
  design was corrected before any test, and `control.import_page` replaced.
- **A row's key holds the mapping's digest,** so after a fix the rows applied before would have been duplicates of
  the record. Each row keeps its event, and is done by it.
- **Two layers refused an applied row without an event:** a check in `control.apply_import` and the table's own. The
  first would have hidden a break of the gate's planning; it was taken out before the break run.
- **A replayed row command** (only two applies at once can cause one) had no test: the branch was taken out and goes
  to part 6e with its test.
- **The row's source was built in two places,** and the services' outcomes repeated the preview's lines: one helper
  each now (`source_of`, `counted`, `hidden`).
- **CLI-010:** `tql`'s own refusal of a dry-run apply answered under `tql`'s id, so the reach test could not see the
  command. A dry run of apply is now the command itself, refused by the service.
- **The owner is not held by an approval rule:** the first held-row test through the service imported as the owner
  and nothing was held. A manager imports there now.
- **A page sent again after its batch is applied is refused,** not replayed: the plan looks at the batch before the
  key. While the batch is partly applied the record replays (tested); after, the refusal says the batch is applied
  (tested), and is written into the design.
- **The first break run missed four breaks:**
  - two broke the targets of the record's plan; the record's outcome does not depend on them (a row not done, held or
    a duplicate failed, whatever its command), so the record plans with none, and that code is gone;
  - "a batch mapped is applied" broke a list an earlier branch makes unreachable; the break was moved to what the list
    does decide (an applied or cancelled batch), and a test of the plan for apply on those states was added;
  - "rows are run with a dry run" needs a key and a dry run together; no test sent both. A test sends them by hand.
  Each break that remains was caught by hand, and the whole script run again; no evidence of the first run is kept.
- **The plan's refactor moved break anchors** of the preview's script (and the replaced functions those of the
  mapping's): re-pointed to the lines and definitions in force, then both scripts run again.
- **My expectation of a first page's state was wrong:** after a fix and a new preview the batch is `previewed`, and a
  first page leaves it so. The test was corrected; the code was right.

## Not covered

- **Cancel, the person's permissions (IMP-010), two applies at once (IMP-014), a held row approved and applied
  again end to end:** part 6e.
- **Undoing an import:** each row is an ordinary event, reversed as any event is.
