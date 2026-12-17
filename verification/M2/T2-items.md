# Verification report: M2, task 2: items, variants and outside ids

| | |
|---|---|
| Milestone | M2 Kernel |
| Task | T2 of `docs/design/m2-kernel.md` |
| Date | 28 and 29 November 2026 |
| Verdict | **Verified**, with the limits listed under "Not covered" |

## What was built

- **`migrations/0005_items.sql`.**
  - `item_version`: an item's name and unit move into versions, as a party's name does. Items already recorded get
    version 1, valid from the moment their event was recorded; the column `item.name` is dropped.
  - Variants gain a `barcode` (used once in a business), `attributes` (named texts, such as size) and a `status`, open
    or closed. A trigger on every new entry line refuses a closed variant as invalid input, naming it (KER-032).
  - `kernel.close_variant`: only when nothing of the variant is held outside the boundary accounts (rule
    `variant.close-empty`, with the account and what it holds). What customers hold is the boundary, and does not count.
  - `kernel.add_variant`, and `kernel.add_version` for items (`kernel.add_item_version`).
  - `external_id` and `kernel.map_external_id`: an outside id maps to one record, once (KER-028). The same mapping
    again changes nothing; another record is a conflict.
  - `kernel.conflict`: the kernel's third kind of answer, SQLSTATE `LG006`, which the gate returns as a conflict (exit 6)
    with its rule and facts, as it returns a refusal.
- **The gate:** `item.update`, `variant.add`, `variant.close`, `externalid.map`; `record.get` for items (the version in
  force at a time, with the variants). A new input kind, named texts (`ledger-api`), for attributes; `tql` writes them as
  `size:38;colour:black`.

## What it must do

| Case | Test (in `crates/ledger-gate/tests/items.rs`) | Result |
|---|---|---|
| Item versions | `an_item_has_versions_read_as_of_a_time` (renamed 5 December; as of 2 December the first name; now the second, the unit kept; barcode, attributes and status of each variant; before 1 December not found) | Passed |
| KER-032 | `ker_032_no_entry_may_name_a_closed_variant` (exit 4 naming the variant; the other variant still posts) | Passed |
| Closing needs no stock | `a_variant_that_still_holds_stock_cannot_be_closed` (rule `variant.close-empty`, the account and what it holds) | Passed |
| Variants and barcodes | `a_variant_is_added_to_an_item_and_a_barcode_is_used_once` (and an unknown item is named) | Passed |
| KER-028 | `ker_028_an_outside_id_maps_to_one_record_once` (the same again: no change; another record: exit 6, `mapped_to`; an unknown record: exit 4) | Passed |
| Attributes | `attributes_are_named_texts` (a number, a bad name, a list: each refused, naming the input) | Passed |
| The service role | `the_service_role_cannot_write_the_new_tables` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo test -p ledger-gate --test items
verification/M2/T2-items-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T2-items.red.log` (28 Nov, 14:55 UTC) | The six tests before the code: all fail; there is no `item_version`, and `item.add` does not take the new inputs |
| `evidence/T2-items.green.log` (28 Nov, 15:40 UTC) | Seven pass |
| `evidence/T2-check.green.log` | The whole check: 193 Rust tests, the crate graph (6 crates, 6 edges, all allowed), 43 guardrail tests, 32 tool tests, the secret scan, the evidence audit |

## The tests were tested

| Evidence | What it shows |
|---|---|
| `evidence/T2-items-mutation.red.log` (28 Nov, 15:43 UTC) | Ten breaks, ten caught, each by one or two tests: a closed variant still named; a variant holding stock closed; the boundary's holding blocking a close; a barcode used twice not refused by a rule; an outside id mapped to another record; the same mapping again a conflict; a conflict returned as a refusal; an update losing the unit; the gate not reading a conflict; attributes not checked |

## What self-verification found

- **A break that proved nothing.** The first run "caught" the break of the barcode refusal with 41 failing tests: the
  replacement made the migration invalid SQL, so every test failed for a reason that had nothing to do with barcodes. The
  break now keeps the SQL valid, and fails the one test it is for. A break that fails dozens of tests is now read as a
  broken break, not a good one.
- **One gap.** Nothing checked that attributes are named texts. A test was added first; second run 10 of 10.
- **M1 and task 1 move on again:** migrations (five), tables (fifteen) and commands (nine) in the tests that count them,
  and one test of M1 that wrote an item with SQL no longer names the column that is gone.

## Not covered

- Moving existing items into their first version is not tested against a database that held items before the
  migration: every test database is made fresh. The statement is a plain copy; the first real upgrade will exercise it,
  and the release notes will say to check it.
- A closed variant cannot be reopened yet; nothing asks for it.
- `tql` cannot give attributes inside a `--variant` record (a record is one line of `field=value`); `--json` can.

## Screenshots

| Image | What it shows |
|---|---|
| `evidence/T2-items.red.png`, `evidence/T2-items.green.png` | The tests failing, then passing |
| `evidence/T2-items-mutation.red.png` | The ten breaks, each caught by name |
| `evidence/T2-check.green.png` | The whole check, all passed |
