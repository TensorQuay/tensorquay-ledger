# Verification report: M7, task 8b: the lists and the records files

| | |
|---|---|
| Milestone | M7 Shared services |
| Task | T8b of `docs/design/m7-shared-services.md` ("Task 8 in detail"; "Task 8b: what reading the code settled") |
| Cases | ACC-026, EXD-004 (the parties file), EXD-005 |
| Date | 12 December 2026 |
| Verdict | **Passed.** 3 of 3 cases end to end (ACC-026 through the gate, EXD-004 and EXD-005 through the real service and `tql`); 24 of 24 breaks caught; six earlier break scripts run again, 256 of 256 caught; the workspace from a clean build: 956 passed, 0 failed, 1 ignored; `scripts/check`: all passed (968 tests) |

## What was built

- **Three reads, group `master-data-read`** (registry `m7.17`); they change nothing:
  - `account.list [--kind money|quantity|boundary] [--unit <code>]`: each account the caller can see, by code, with
    its name, kind, currency (money accounts), unit (locations) and `allow_negative`. A location is seen when its unit
    is; a money or boundary account belongs to the whole business and every holder of the group sees it. It reads no
    balance, so an account that holds nothing is listed. `--unit` gives the locations at that unit or under it, within
    sight, and never widens it; a unit the business does not have is refused ("there is no unit NOWHERE").
  - `record.list --type party|item`: each record as it stands now, by code, through the views that give `record.get`
    its values, so a value of a class the caller does not hold is not read at all. A party: code, kind, name, roles,
    phone, email, the business's own fields by name, `merged_into`, `redacted`. An item: code, name, kind, unit, its
    own fields, and its variants (SKU, barcode, attributes, status). `withheld` names each field of a class the caller
    lacks, with its class: the accountant's party list has no name, phone or email, and says so. A read that gives a
    personal value is logged, one line a party (ACC-021); an erased party's is not, as nothing personal is given.
  - `export.records --type party|item|accounts`: the same rows as a file, CSV as in task 8a, with the import's own
    column names, so the import proposes every column and nobody names one by hand. Parties: `code,kind,name,roles,
    phone,email`, then the own fields; the roles joined by `;`. Items: one row a variant, `code,name,kind,unit,sku,
    barcode`, `attribute.<name>` for each attribute, then the own fields. A merged party, an erased party and a closed
    variant are left out, and the answer counts them (`left_out`). A withheld field has no column. Accounts:
    `code,name,kind,currency,unit,allow_negative` (`yes`/`no`); they have no import (the company profile carries them).
- **The answer:** `{"file": FileAnswer, "rows": n, "withheld": [...], "left_out": n}`, the file `parties.csv`,
  `items.csv` or `accounts.csv`, made in `ledger-services` from the gate's rows in the caller's session (task 8a's seam).
- **The guard comes off in one place:** the import's `value_of` takes `ledger_api::file::unguarded` of a text, so the
  preview, the mapping's check and the apply all see the value as it was before it was exported. Numbers, codes and
  lists are never guarded.
- **The import proposes `attribute.<name>`** for a column headed so (the word in any case, the name as written), as an
  exported items file is headed.
- **The lists take the files' limit:** more than `LEDGER_EXPORT_MAX_ROWS` records or accounts are refused, naming the
  setting; nothing is cut.
- **`tql export records <party | item | accounts> --file <path>`**: the word is the read's `type`; the file is saved as
  task 8a's `tql export entries` saves its file. `tql account list` and `tql record list --type party` give the rows.
  In `docs/OPERATING.md` ("Records files", and the guard's one-apostrophe price under "Imports").

## What it must do

| Case | Test | Result |
|---|---|---|
| ACC-026: each person sees the accounts within sight: the shop manager the whole business's accounts and RETAIL's locations, the warehouse manager WHOLESALE's; the accountant every account; by kind and by unit; the manager's filter on WHOLESALE gives nothing; `NOWHERE` refused; a person without the group refused | `acc_026_the_accounts_within_sight` | Passed |
| `record.list`, parties: the owner sees names, phones, emails and the personal field, and each party read is logged; the merged and the erased parties listed as such; the accountant sees no name, phone, email or personal field, `withheld` names all four, nothing is logged | `record_list_gives_parties_within_the_caller_s_classes` | Passed |
| `record.list`, items: an item with its variants, by SKU; the accountant's `withheld` names the internal field; a type that is not a record type refused | `record_list_gives_items_with_their_variants` | Passed |
| The limit: one more record or account than `LEDGER_EXPORT_MAX_ROWS` is refused, naming it | `a_list_longer_than_the_limit_is_refused_never_cut` | Passed |
| EXD-004 (the parties file): four parties with a comma, quotes, an apostrophe and `=HYPERLINK("x")` in their names; the file quotes and guards them; imported into a second business with the proposal alone, every row would be done and is done; `record.list` there gives every name exactly as the first business has it, `=HYPERLINK("x")` without the guard | `exd_004_the_parties_file_is_safe_and_reads_back`; units `exd_004_the_import_takes_the_export_s_guard_off`, `exd_004_a_party_or_reason_that_starts_as_a_formula_is_guarded` | Passed |
| EXD-005: the parties, items (12 variants, two attributes) and accounts files from the first business; the second, set up from the first's company profile, imports the parties (4) and the items (12 rows) with the proposal alone; its own files are byte for byte the first's; the accounts file holds `account.list`'s rows and is the same in both | `exd_005_records_round_trip`; units `exd_005_a_parties_file_has_the_import_s_columns`, `exd_005_an_items_file_is_one_row_a_variant`, `exd_005_an_accounts_file_holds_the_read_s_rows`, `exd_005_an_attribute_s_column_is_proposed_by_its_name`, `a_withheld_field_has_no_column`, `a_number_field_is_written_as_a_number` | Passed |

Who may export (EXD-009, the accountant's files end to end), the agent's task and MCP are task 8e.

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo test -p ledger-control -p ledger-services --lib
scripts/capped cargo test -p ledger-gate --test lists
scripts/capped cargo build -p ledgerd -p tql
scripts/capped cargo test -p ledgerd --test records
scripts/capped cargo test -p ledger-gate --test registry_version
CARGO_INCREMENTAL=0 timeout 7200 verification/M7/T8b-records-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T8b-import-units.red.log` | The import's two new tests before the change: the guard's apostrophe kept (`'=HYPERLINK("x")`), and `attribute.size` proposed as nothing |
| `evidence/T8b-import-units.green.log` | After: they pass |
| `evidence/T8b-lists.red.log` | The four gate tests before any code: each read refused, `invalid`, "there is no read record.list" |
| `evidence/T8b-lists.green.log` | After: 4 of 4 pass |
| `evidence/T8b-records-csv.red.log` | `records_csv` a `todo!()`: its five tests fail, "not yet implemented" |
| `evidence/T8b-records-csv.green.log` | After: the exports' 16 tests pass |
| `evidence/T8b-records.red.log` | The two end-to-end tests before any code, after both businesses were set up and fed through `tql`: "there is no command or read \"export records party\"" |
| `evidence/T8b-records.green.log` | After: 2 of 2 pass |
| `evidence/T8b.green.log` | `cargo clean`, then `cargo test --workspace --no-fail-fast`: 956 passed, 0 failed, 1 ignored (the eval runner's real run, as before) |
| `evidence/T8b-records-mutations.red.log` | 24 planted bugs, 24 caught (exit 1 = every break caught) |
| `evidence/T8b-rerun-M7-T6b-import-mapping-mutations.red.log` | That earlier script, run again on this code: 53 of 53 caught |
| `evidence/T8b-rerun-M7-T6c-import-preview-mutations.red.log` | That earlier script, run again on this code: 97 of 97 caught |
| `evidence/T8b-rerun-M7-T6d-import-apply-mutations.red.log` | That earlier script, run again on this code: 43 of 43 caught |
| `evidence/T8b-rerun-M7-T8a-entries-mutations.red.log` | That earlier script, run again on this code: 33 of 33 caught |
| `evidence/T8b-rerun-M4-T8-tql-mutations.red.log` | That earlier script, run again on this code: 18 of 18 caught |
| `evidence/T8b-rerun-M2-T1-parties-mutations.red.log` | That earlier script, run again on this code: 12 of 12 caught |

## The tests were tested

`verification/M7/T8b-records-mutations.sh` plants 24 bugs, one at a time, in the files this task wrote or changed,
and runs the tests named above against each; every one must make at least one test fail. **24 of 24 were caught**
(`evidence/T8b-records-mutations.red.log`).

| Area | Breaks |
|---|---|
| The import (`imports.rs`) | the guard's apostrophe is kept; an attribute's column is not proposed; the word `attribute` is taken in lower case only |
| The file (`exports/mod.rs`) | a merged party is in the file; an erased party is; the roles are joined so the import cannot split them; an attribute's column is dropped; a closed variant is in the file; a number is written as text, guarded |
| `account.list` (`lists.rs`) | the empty accounts are left out; a location is seen outside its unit; the whole business's accounts are hidden; a unit filter widens sight; the kind narrows nothing; the unit narrows nothing; a unit the business does not have is taken |
| `record.list` (`lists.rs`) | a personal field is withheld from nobody; a withheld field is still in the row; `withheld` is empty; the names are read past the view that masks them; a personal read is not logged |
| The limit | a list one longer than the limit is given |
| The seam and `tql` | the records file is sent to the gate; `tql` takes no word for what the file holds |

**Earlier scripts, run again** because their breaks sit within seven lines of this task's changes, or they test the
code this task changed (the import's mapping, preview and apply, task 8a's seam, `tql`'s reads, the gate's parties):
M7 task 6b import mapping 53 of 53, task 6c preview 97 of 97, task 6d apply 43 of 43, task 8a entries 33 of 33, M4 task 8 tql 18 of 18, M2 task 1 parties 12 of 12: 256 of 256 caught. `scripts/check-break-anchors`: 1466 anchors, each found on exactly one line.

## What self-verification found

- **An exported items file did not import without help.** The import's proposal matched a header to a target with
  everything but letters and digits taken out, so `attribute.size` matched nothing, and EXD-005's promise, "nobody
  names a column by hand", failed for every items file. The proposal now takes `attribute.<name>` as that attribute;
  the name keeps its case, as a lowered name would come back changed (`Colour` is not `colour`).
- **The import's preview gives no values**, only each row's outcome, so the design's read-back of EXD-004 "through the
  preview" could not see a name. The test imports the file into a second business and reads the names there with
  `record.list`; the case file says so.
- **An erased party's name reads `[redacted]`**, not nothing (migration 0010). The first code logged a personal read
  for it; nothing personal is given, so it is no longer logged, and the test lists it.
- **A personal field cannot be kept on an item** (the kernel refuses it), so the items test withholds an `internal`
  field from the accountant instead.
- **The lists had no limit.** A list is the file's rows; they now share `LEDGER_EXPORT_MAX_ROWS` and are refused, not
  cut, past it.
- **Defence in depth, tested:** the masking views and the code that drops a withheld field each keep a name from the
  accountant. A break of either alone is caught: read from the table itself, the names are refused (the app's role holds no
  grant on those columns, migration 0017); without the drop, the test's check of every row and of the personal-read
  log fails.

## Not covered

- **The accountant's file end to end** (`withheld` in the file's answer, EXD-009), the agent's task and MCP: task 8e.
  The answer passes the gate's `withheld` on unchanged; only the owner's files are exported end to end here.
- **Accounts have no import:** a second business takes them from the company profile (task 7a); the accounts file is
  for reading, and EXD-005 checks it against `account.list` and against the second business's own.
- **A name that truly starts with an apostrophe and then a formula character** (`'=x`) loses its first apostrophe when
  imported; it must be written with two. In `docs/OPERATING.md`.
- **The file is held whole in memory**, as task 8a's is.
