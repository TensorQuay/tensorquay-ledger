# Verification report: M8, T8b-3: grouping by a variant's field

| | |
|---|---|
| Milestone | M8 |
| Task | T8b-3: grouping by a variant's field and by the item's code; the pack's words count items (design `docs/design/m8-shop-track.md`, section 25.2.1) |
| Cases | RPT-020 (by real size and item), FSH-006 (the words), and the tests below |
| Date | 21 December 2026 |
| Base | `a60debe` (main, the design of 8b-3 and 8b-4 merged) |
| Verdict | **Done.** Every promise of section 25.2.1 has a test that passes; each test was red first but two added after the code, whose breaks fail them. The break series caught 16 of 16. The 27 older breaks over code 0069 replaces were re-pointed, and their 8 scripts, run whole, caught every break again (155 of 155). Section 25 is corrected in place. The whole check passes |

## What it is

A report groups by a variant's field, `variant.size`, as it already groups by an item's or a party's field
(`item.season`), and by the code of a line's item, `item_code`. An exchange of sizes is then −1 / +1 by size and 0 for
the item (RPT-020), on the shop's real sizes and styles. A subject names the column of its rows' variant
(`variant_column`); the core's journal has `variant_id`, and a module's subject may name one through `subject.install`.
The words of a pack's removal count what holds a field's values: "it holds values in 3 items", "in 2 parties", no
longer "records" (FSH-006).

## What was changed

- **Core migration 0069** (`0069_variant_groupings.sql`):
  - `reporting.journal_line` again: 0045's, every column and condition as it was (its scope exactly), with
    `variant_id` and `item_code` (the code of the variant's item) at its end;
  - `control.report_subject.variant_column`; the core's journal has `variant_id`, set for every business that exists
    and shipped for a new one (`control.ship_report_model`, 0045's);
  - the core grouping `item_code` on the journal, for every business that exists and a new one;
  - `control.record_fields_on('variant', day)` (0043's): each variant's attributes that are a live variant field's,
    of a class the session holds; the day changes nothing, as attributes are never updated;
  - `control.install_subject` (0068's) takes `variant_column`, checked against the view as the other columns are;
  - `control.pack_object_use` (0068's): an item's or a party's field holds values "in N items" or "in N parties".
- **The builder** (`ledger-control`, `reports.rs`): `Subject.variant_column`; a field of record type `variant` is
  read; `variant.<field>` is found through the variant column and joined once with a left join, its name a bind; a
  subject without one says "the subject X has no variant to read a field of".
- **The gate**: its report model reads each subject's `variant_column` and the dictionary's variant fields
  (`reports.rs`); `subject.install` takes `variant_column` (`handlers/reports.rs`). Registry version m8.7
  (`tests/registry_version.rs`).
- **Pins**: 69 core migrations (`ledger-kernel` `tests/schema.rs`, `ledgerd` `tests/migrate.rs`, `tests/modules.rs`).
- **Section 25** corrected in place (below) and given its "As built" line.

## What it must do

| Promise | Tests |
|---|---|
| grouped by a variant's field, and filtered by it | `fashion.rs`: `grouped_by_a_variant_field` |
| RPT-020: an exchange 38 → 39 is −1 / +1 by size, 0 by `item_code`, as before by SKU | `rpt_020_an_exchange_by_size_and_item` |
| the journal's view as secure as before: a manager of one shop sees its sizes only | `a_variant_field_grouping_respects_scope` |
| a variant without the attribute grouped under empty, not dropped | `a_variant_without_the_attribute` |
| `item_code` is a grouping, listed with the journal's | `item_code_is_a_grouping` |
| a field of a class not held: refused, naming it and its class; the function gives that session none | `a_variant_field_of_a_class_not_held` |
| a retired variant field is not read | `a_retired_variant_field_is_not_read` |
| a subject without a variant column says so | `no_variant_column_no_variant_grouping` |
| `subject.install` checks the variant column against its view and keeps it; its measure groups by it | `a_subject_s_variant_column_is_checked_and_groups` |
| FSH-006's words: 3 items, 2 parties, 2 variants, 1 variant; the pack's removal refused in them | `the_words_count_the_record_type` |
| the builder: the field's name a bind, one left join on the variant column, the class needed | `ledger-control` `tests/reports.rs`: `variant_field_binds_its_name` |
| the rest unchanged | the gate's reports (10) and measures (5), `ledgerd`'s packs (22) and online seller (8), `ledger-services`' pack plan (17), and the whole check |

## Run it again

```
scripts/verify M8 T8b3-fashion green -- scripts/capped cargo test -p ledgerd --test fashion --no-fail-fast
scripts/verify M8 T8b3-builder green -- scripts/capped cargo test -p ledger-control --test reports --no-fail-fast
scripts/verify M8 T8b3-pins green -- scripts/capped cargo test -p ledgerd -p ledger-kernel --test migrate --test modules --test schema --no-fail-fast
scripts/verify M8 T8b3-registry green -- scripts/capped cargo test -p ledger-gate --test registry_version --no-fail-fast
scripts/verify M8 T8b3-neighbours-gate green -- scripts/capped cargo test -p ledger-gate --test reports --test measures --no-fail-fast
scripts/verify M8 T8b3-neighbours-packs green -- scripts/capped cargo test -p ledgerd --test packs --test pack_online_seller --no-fail-fast
scripts/verify M8 T8b3-neighbours-plan green -- scripts/capped cargo test -p ledger-services --test pack_plan --no-fail-fast
verification/M8/T8b3-variant-groupings-mutations.sh
scripts/verify M8 T8b3-workspace green -- scripts/check
```

Every build and run used `CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0`. The service tests run the built `tql` and
`ledger-sim`: build them first (`cargo build -p tql -p ledger-sim`).

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red, fashion | `evidence/T8b3-fashion.red.log` | before any code: 8 of 8 fail (no grouping `variant.size` or `item_code`; "records" in the words) |
| Red, builder | `evidence/T8b3-builder.red.log` | `variant_field_binds_its_name` fails (a variant field is not read by a report); the other 17 pass |
| Red, pins | `evidence/T8b3-pins.red.log` | the three pins fail (68 migrations, not 69) |
| Green, fashion | `evidence/T8b3-fashion.green.log` | the 10 fashion tests pass |
| Green, builder | `evidence/T8b3-builder.green.log` | the builder's 18 pass, `variant_field_binds_its_name` among them |
| Green, pins | `evidence/T8b3-pins.green.log` | 16 pass: 69 core migrations |
| Green, registry | `evidence/T8b3-registry.green.log` | registry version m8.7, its digest |
| Green, neighbours | `evidence/T8b3-neighbours-gate.green.log`, `evidence/T8b3-neighbours-packs.green.log`, `evidence/T8b3-neighbours-plan.green.log` | the gate's reports (10) and measures (5); `ledgerd`'s packs (22) and online seller (8); `ledger-services`' pack plan (17) |
| The whole check | `evidence/T8b3-workspace.green.log` | `scripts/check`, run with `CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0`: all passed; the test services, format, lint, the fault points, the tests (1545), the modules alone, the crate graph, licences, the guard tests (74), the tool tests (71), break anchors (2090), secrets, the evidence audit |

**The green runs took tries.** The whole check's first try failed at the format: the two tests added after the
code were not formatted (`cargo fmt --all`, layout only); the fashion green was run again on the formatted file. Its
second try failed only the evidence audit, the evidence not yet tracked; the third, with it staged, is the evidence.

**Tests changed after the red run:**
1. `fashion.rs`: `a_subject_s_variant_column_is_checked_and_groups` and `a_retired_variant_field_is_not_read` added
   after the code, when the break series was written and two promises had no test (the variant column kept by
   `subject.install`, and only live variant fields read). Their breaks (`subject.install keeps no variant column`,
   `... does not check the variant column against its view`, `a retired variant field read`) fail them.
2. Tests that pin what 8b-3 changes, as expected: the journal's groupings listed by the gate (`ledger-gate`
   `tests/reports.rs`: `item_code` added; `tests/measures.rs`: 11, not 10), and the words of a field's holders
   (`ledgerd` `tests/packs.rs` twice and `tests/pack_online_seller.rs`: "1 party", not "1 record"; `ledger-services`
   `tests/pack_plan.rs`'s made-up words likewise).

## Breaks

`verification/M8/T8b3-variant-groupings-mutations.sh`, run by `scripts/verify`
(`evidence/T8b3-variant-groupings-mutations.red.log`): 16 of 16.

| Break | Tests that fail |
|---|---|
| a field's name written into the SQL, not bound | 2 (`variant_field_binds_its_name`, `rpt_002_...`) |
| the fields joined with an inner join: a variant without the attribute dropped | 2 (`variant_field_binds_its_name`, `rpt_002_...`) |
| a variant's field joined on the item's column | 7 |
| a subject without a variant column not said so | 2 (`no_variant_column_no_variant_grouping`, `variant_field_binds_its_name`) |
| the model reads no variant column | 6 |
| the model leaves out the variant fields | 7 |
| the journal's view without its scope | 1 (`a_variant_field_grouping_respects_scope`) |
| item_code read from the SKU | 2 (`item_code_is_a_grouping`, `rpt_020_...`) |
| a new business's journal has no variant column | 5 |
| a new business has no grouping item_code | 2 (`item_code_is_a_grouping`, `rpt_020_...`) |
| a variant's fields read without the class check | 1 (`a_variant_field_of_a_class_not_held`) |
| a retired variant field read | 1 (`a_retired_variant_field_is_not_read`) |
| subject.install keeps no variant column | 1 (`a_subject_s_variant_column_is_checked_and_groups`) |
| subject.install does not check the variant column against its view | 1 (`a_subject_s_variant_column_is_checked_and_groups`) |
| "records" again in the words | 1 (`the_words_count_the_record_type`) |
| two parties said as one | 1 (`the_words_count_the_record_type`) |

The tests pass again on the restored code. Each break's anchor is one line, found on exactly one line.

**Not tested:** the journal's variant column and the grouping `item_code` set for a business that existed before
0069: every test makes its business after the migrations, and the statements are those a new business's
`ship_report_model` runs, which are broken. `r.kind = f.record_type` in the count of a field's holders changes nothing
a test can see: a slot is the business's, never shared between record types.

**The older scripts over code 0069 replaces.** 27 breaks in 8 scripts were anchored on functions and a view 0069
replaces (`scripts/check-break-anchors` named them); each was re-pointed to 0069, two with their text changed where
0069 changes the line. The anchor check then finds all 2090 anchors on exactly one line. The older scripts take
no `ONLY` (T6b's does, but its two breaks share no words), so each ran whole.

| Script | Evidence | Caught |
|---|---|---|
| M7 `T4-remove-mutations.sh` | `evidence/T8b3-rerun-M7-T4-remove.red.log` | 15 of 15 |
| M7 `T5-reporting-mutations.sh` | `evidence/T8b3-rerun-M7-T5-reporting.red.log` | 23 of 23 |
| M7 `T5c-fields-mutations.sh` | `evidence/T8b3-rerun-M7-T5c-fields.red.log` | 15 of 15 |
| M7 `T5e-field-measures-mutations.sh` | `evidence/T8b3-rerun-M7-T5e-field-measures.red.log` | 18 of 18 |
| M8 `T3-sections-mutations.sh` | `evidence/T8b3-rerun-M8-T3-sections.red.log` | 25 of 25 |
| M8 `T6b-purchases-mutations.sh` | `evidence/T8b3-rerun-M8-T6b-purchases.red.log` | 31 of 31 |
| M8 `T8b1-pack-business-measures-mutations.sh` | `evidence/T8b3-rerun-M8-T8b1-pack-business-measures.red.log` | 11 of 11 |
| M8 `T8b2-variant-fields-mutations.sh` | `evidence/T8b3-rerun-M8-T8b2-variant-fields.red.log` | 17 of 17 |

Each restored its files; the tests pass again on the code as it is.

## Found on the way

1. **An item field of a class the reader doesn't hold is refused, not "unknown".** Section 25.3 said a variant field
   of such a class would be "an unknown grouping, as an item field's is"; an item field's is refused before anything
   is read, exit 5, naming it and its class (M7, RPT-006). A variant field's is the same; 25.3 is corrected.
2. **The words counted any record holding a slot.** `pack_object_use` counted `kernel.record_custom` rows of any kind
   for a field; it now counts those of the field's own record type (no difference today: a slot is never shared).

## Deviations from section 25.2.1

1. The class row of 25.3, as above (corrected in place).
2. Two tests added to 25.3's table: a retired variant field, and `subject.install`'s variant column.

## Open

None for 8b-3. Task 8b-4 (the exchange settings and the fashion pack) follows on this branch's merge.
