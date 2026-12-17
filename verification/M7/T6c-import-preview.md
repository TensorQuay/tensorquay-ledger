# Verification report: M7, task 6c: an import's preview

| | |
|---|---|
| Milestone | M7 Shared services |
| Task | T6c of `docs/design/m7-shared-services.md` ("Task 6c in detail") |
| Cases | IMP-005 (`docs/design/test-cases/phase-1-first-shop.md`, section 5) |
| Date | 7 December 2026 |
| Verdict | Passed. 776 tests pass; 97 breaks of 97 caught, and 104 of 104 in two earlier scripts run again; a preview of 10,000 rows in 20.7 s on the capped machine |

## What was built

- **The plan of a page,** `Gate::import_plan`: the inputs of `import.preview` checked as the command checks them,
  then whether the caller may run it, then the batch. For each row of the page: done, a duplicate of an earlier row,
  a duplicate of the record, a fault of its own, or the command it becomes with its inputs.
- **The pure part,** `ledger-control::imports`: `row_key` (the one place a row's key is made), `key_target`,
  `update_of`, and `Planner::row`, which decides what a row is from its cells, the mapping and what the gate found
  (`Situation`). A target says the list it is a field of (`within`). An items mapping that says `update` is a fault.
- **The command `import.preview`** (group `master-data`, registry `m7.10`): marks the batch previewed when the page
  reaches the last row; its event keeps the batch, the mapping's digest and the number of rows.
- **`ledger-services::imports::preview`:** the plan, then each row's command as a dry run, as the caller; the counts;
  the reasons of a parties file left out for who does not hold the class `personal`; on the last page, the mark.
- **Migration 0049:** `control.import_page` (definer, reads only), `control.preview_import`, and the batch's
  `previewed_event_id`.
- **`tql import preview --batch <batch>`:** every page, added up, one answer; stops if the mapping changes between
  pages. With `--after` or `--limit` it is the command itself.
- **A fixture of items,** `crates/tql/tests/fixtures/import/items-shoes.csv`: three made-up shoes, twelve variants.

## What it must do

| Case | Test | Result |
|---|---|---|
| The key of a row is made in one place: the same file with the same mapping gives the same key; another mapping, another key; within 200 characters. A party's row is known by its code, a variant's by its SKU. Only a party has an update. A variant's own fields, its attributes among them, are within its list | `imports::tests::imp_005_the_key_of_a_row_is_made_in_one_place` | Passed |
| IMP-005, pure: a party's row becomes `party.add` with every cell and the fixed values (an empty cell gives no input); a code the business holds, whatever its case, is a duplicate of the record, named as the business holds it; with `update`, `party.update` of that record with what it takes, `kind` and `roles` left out, an empty cell keeping what the record holds; an earlier row with the same key makes a duplicate of that row whatever `on_duplicate` says; done already comes first | `imports::tests::imp_005_a_party_s_row_becomes_party_add_or_party_update` | Passed |
| A row's own faults, each named by its column, its header and its field: a required cell empty; a value its field does not take; the row's first fault in the order of its columns | `imports::tests::imp_005_a_row_s_own_faults_are_named_by_its_column` | Passed |
| IMP-005, pure, items: the row that adds an item becomes `item.add` with its one variant and its attributes; a variant of an item the business holds becomes `variant.add`, judged by its variant's cells only; a variant of an earlier row's item is `variant.add` when applied and is checked now as that item with this variant alone; a variant whose item's row has a fault says which row to correct first; a SKU the business holds is a duplicate of the record | `imports::tests::imp_005_an_item_s_row_becomes_item_add_or_variant_add` | Passed |
| An items mapping that says `update` is a fault (a variant has no update); a parties mapping may say it | `imports::tests::imp_005_an_items_mapping_that_says_update_is_a_fault` | Passed |
| IMP-005 at the gate: the plan of the dups file: 34 commands; row 7's kind its field does not take, named by column 3; rows 11, 22, 33 duplicates of rows 1, 2, 3; rows 39, 40 duplicates of the record. A plan writes nothing. Pages: `from`, `through`, `more`; a duplicate is found in the whole batch, not in the page alone. With `update`, `party.update` with what it takes | `imp_005_the_plan_of_the_dups_file` | Passed |
| A row whose key has its event is done; a code the business holds in another case is the same code; another mapping is another key | `a_row_whose_key_has_its_event_is_done` | Passed |
| IMP-005 at the gate, items (`items-shoes.csv`): the first row of a code adds the item with its variant, the item as that row says; the rows after it are its variants; a first SKU the business holds leaves the item to the next row, on any page; a variant of an item the business holds; a SKU it holds; a SKU of an earlier row in another case; a new item whose first row is a duplicate; the item's code set for every row; `update` refused at `import.map` | `imp_005_the_plan_of_an_items_file` | Passed |
| `import.preview` marks the batch when the page reaches its last row; refuses a batch with no mapping ("map it first"), one applied or cancelled, a page not there or too large, an `after` that is not a number, a page before the last ("row 15 of 40"), and a mapping changed since (exit 6, at the plan and at the mark); its event keeps the batch, the mapping's digest and the number of rows, no cell; sent again with its key, a replay; again with another key, its own event; a new mapping makes the batch mapped again | `import_preview_marks_a_batch_whose_last_row_is_looked_at` | Passed |
| Who may: who may not bring master data in may not preview (exit 5), and nothing is looked at; a person without the class `personal` is not given the reasons, and nothing is logged; a manager is, and the read is logged | `who_may_preview_and_who_is_given_the_reasons` | Passed |
| `tql import preview --batch <batch>` asks page after page with keys of their own, adds up the counts and lists the rows that would not be done; as a dry run, every page is; with `--after` or `--limit`, the command itself; a mapping that changes between pages stops it (exit 6); a service without the command is told so in `tql`'s words and sent nothing | `imp_005_tql_import_preview_pages_and_adds_up` | Passed |
| IMP-005 through `tql` and the running service: the dups file (row 7 made wrong): the counts and the six rows that would not be done; no party exists after; the only new event is the preview's; a dry run marks nothing; three pages of 15 mark the batch at the last only; the last page sent again is a replay; without the class `personal` the reasons are null and a note says why, and nothing is logged | `imp_005_a_file_is_previewed_through_tql` | Passed |
| IMP-005 through the service, items: each row's command is a dry run as the caller; row 1's barcode used by another item: `refused`, rule `record.code-unique`, with the command's own words; row 2 a variant of row 1's item; nothing is added | `imp_005_an_items_file_is_previewed_through_tql` | Passed |
| Every command and read is reached through `tql` (CLI-010): a refusal of `import preview` keeps the service's request id | `cli_010_every_command_and_read_of_the_registry_is_reached_through_tql` | Passed |
| The schema, the functions the service may run, the registry's version (`m7.10`) and the served commands | `schema.rs`, `holds.rs`, `registry_version.rs`, `serve.rs` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo build -p ledgerd -p tql
scripts/capped cargo test -p ledger-control --lib imports::
scripts/capped cargo test -p ledger-gate --test import_preview
scripts/capped cargo test -p tql --test tql imp_005
scripts/capped cargo test -p ledgerd --test imports imp_005
CARGO_INCREMENTAL=0 timeout 14000 verification/M7/T6c-import-preview-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T6c-pure.red.log` | Before the pure part: its five tests fail |
| `evidence/T6c-gate.red.log` | Before the plan and the command: the five gate tests fail |
| `evidence/T6c-tql.red.log` | Before `tql import preview`: its test fails (one page, not three) |
| `evidence/T6c-service.red.log` | Before the service's step: "there is no command or read import preview" |
| `evidence/T6c-import-preview.green.log` | After: the whole workspace 776 passed, 0 failed |
| `evidence/T6c-bench.green.log`, `evidence/T6c-bench.json` | The measure: `scripts/bench --imports` on the capped machine: 1,000 parties previewed in 2.1 s, 10,000 in 20.7 s, every row would be done; the service's peak memory 48 MB |
| `evidence/T6c-import-preview-mutations.red.log` | Ninety-seven breaks, ninety-seven caught (the second run, 09:49 to 10:25; the first missed one, see below) |
| `evidence/T6c-rerun-*.red.log` | The mapping's and the upload's break scripts run again: 104 breaks, all caught (08:37 to 09:12) |

## The tests were tested

Ninety-seven breaks in `T6c-import-preview-mutations.sh`, each caught by a test that fails (none by a build that
fails):

- **The pure part (28):**
  - the key: the same for every mapping; the whole digest kept; an item's row known by its code;
  - an items mapping may say update; a variant's fields, or an attribute, not within the variant;
  - the order: a row done already run again; a duplicate of an earlier row run; a duplicate of the record never
    updated, or added again;
  - the values: an empty cell gives an input; a value sent as the text it was; a required cell may be empty; a value
    its field does not take let through; a fault names the next column's header;
  - an update: takes kind and roles; names the record as the file has it; requires what an add requires;
  - items: a variant of a held item named as the file has it; a variant of an earlier row's item checked as
    `variant.add`, or not saying which row adds its item, or naming its item as its own row has it; the fault of the
    row that adds the item not looked at; a variant's row judged by the item's cells; an item added without its
    row's variant, or taking the variant's values as its own; attributes left out, or kept by their full name.
- **The gate's plan of a page (21):**
  - the inputs not checked; a page before the first row, or of any size; a plan anyone's;
  - a batch with no mapping, or applied or cancelled, planned; a page after the last row a page of nothing; a mapping
    the caller did not see;
  - the keys of no mapping; a row known by its name; an items file's item code not looked for; a value set for every
    row no place; an update that takes nothing;
  - a row never done, never a duplicate of an earlier one; a key or an item the business holds not said;
  - the reasons given to anyone; a plan that gives them not logged; a page that begins at its `after`; a page that
    never says more.
- **The command (2):** the page's form not checked before the batch; its event keeps which rows were asked.
- **The database (19):**
  - the page: a key compared with its case; a row a duplicate of itself; a party or a SKU the business holds not
    found; an items file's records looked up on the page only; a duplicate row, or a row whose SKU is held, may add an
    item; the row that adds an item its own variant; its cells the next row's; an item held not found; a row done by
    the next row's key; a page that holds every row after its first;
  - the mark: an applied or cancelled batch marked; a batch with no mapping not told to be mapped first; a page after
    the last row, or before it, marks the batch; a changed mapping marked all the same; the batch not called
    previewed; the event of its preview not kept.
- **The service's step (15):**
  - `ledgerd` gives the preview straight to the gate;
  - a variant of an earlier row's item run as it will be applied; a row's command not run as a dry run;
  - a refused row called invalid, or naming the rule's layer; a variant not saying the row of its item; each outcome
    counted once;
  - the reasons given to anyone; a page before the last asks for the mark; a dry run marks the batch; the mark given
    another mapping; the state before the mark; a replayed mark not said; a dry run answered as a commit; the answer
    without its key.
- **`tql import preview` (12):** one page asked; the next page asked from the row before; the pages share one key; a
  dry run sent as a commit; a changed mapping not seen; the last page's counts kept; every row listed; a page asked
  with `--after` taken as `tql`'s own words; a service without the command asked all the same; the answer of the first
  page; a service's refusal answered as `tql`'s own; a dry run answered as a commit.

**Two earlier scripts were run again,** because this task changed what they break:

| Script | Caught | Why again |
|---|---|---|
| M7 `T6b-import-mapping` | 53 of 53 | The pure part (`targets`, `check`), the gate's reading of a batch (the personal read now logged by one helper), the service's steps; two of its breaks re-pointed to the lines as they are now |
| M7 `T6a-import-upload` | 51 of 51 | The gate's imports and their handlers, and `tql` |

- **After each run:** no file left broken, no service left running, no stray file.
- **Not run again:** the scripts of `tql`'s earlier words (M1 `T7-tql`, M4 `T8-tql`, M4 `T9-apply` and the others
  that break `crates/tql/src/main.rs`). This task added `tql`'s own functions and one line to `run`; no break of those
  scripts is inside a function it changed (checked break by break). The same holds for the catalogue of handlers and
  the registry's version.
- **The anchor check:** 1,041 anchors, each on exactly one line.

## What self-verification found

- **What a command requires is the command's own.** The planner's first form judged an update by what an add
  requires, so a party's empty name cell was a fault; with `update` it must keep the record's name. The pure test
  caught it before the gate was built.
- **The planner held a borrowed function across a wait,** and `ledgerd` would not build: a request's future moves
  between threads. The planner now lives in a block of its own, gone before the next wait.
- **The whole run found two tests this task had not updated:**
  - the list of commands the service serves (now with `import.preview`);
  - CLI-010: `tql import preview --batch x` answered the service's refusal under `tql`'s own request id, so the test
    could not see that the command was reached. A refusal now keeps the service's request id.
- **Writing the breaks found three checks made twice,** each of which would have hidden a break of the other:
  - the page's form (`after`, `limit`) in the command and again in the database: the command keeps it;
  - a batch with no mapping, refused twice in other words: one check, with the words for its state;
  - a commit's key, in the service and again in the gate's mark: the mark keeps it (a page before the last writes
    nothing).
- **Writing the breaks found branches no test reached.** Tests were added after the code and before the break run:
  - a mapping changed since the caller saw it, at the plan; an `after` that is not a number;
  - `update` at the gate: what `party.update` takes, read from the registry;
  - an item whose first SKU the business holds, also on a page that begins later; a new item whose first row is a
    duplicate; the item's code set for every row; a later row that names the item otherwise;
  - a dry run the command refuses (a barcode already used), with its code and its rule;
  - the last page sent again: a replay, with its key.
- **The first break run missed one break,** "a dry run answers as a commit": the test looked at `tql`'s own answer
  when it adds the pages up, which `tql` writes itself, so the service's answer was never seen. The test now asks
  for one page as a dry run and reads the service's own answer. The break was caught by hand, and the whole script
  run again; no evidence of the first run is kept.
- **The break script's first start did nothing:** the file was not executable ("Permission denied"). Made executable
  and run.
- **This task's code repeated four lines the mapping's breaks find by their text.** The lines were made unique (one
  helper logs a personal read of a batch; the plan's registry has a name of its own; the preview's answer to a dry
  run comes last), and two of the mapping's breaks were re-pointed to the lines as they are now. Its script is run
  again.

## Not covered

- **Apply** (part 6d), and what apply does with a row that needs approval.
- **`update` for items.**
- **Two rows of a file with the same barcode:** the second is refused when it is applied.
- **A later row of an item whose name or unit differs from the row that adds it:** the item is as its first row
  says; the difference is not flagged.
- **A variant of an earlier row's item is checked as an item of its own:** a rule or a permission on `variant.add`
  alone is not seen, and when the command of the row that adds the item is refused, its variants are not said to
  fail.
- **A row's source** (the import, the batch and the row) is given to each dry run; a dry run keeps nothing, so it is
  seen when rows are applied (part 6d).
