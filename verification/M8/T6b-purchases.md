# Verification report: M8, T6b: purchase history

| | |
|---|---|
| Milestone | M8 |
| Task | T6b: purchase history (design `docs/design/m8-shop-track.md`, section 19.2.6, corrected in place with the answers to its questions; section 13's question 6) |
| Cases | CUS-009, and the tests below |
| Date | 21 December 2026 |
| Base | `71ca5a1` (main, task 5d merged) |
| Verdict | **Done.** Every promise of section 19.2.6, as its questions were answered, has a test that passes, and each test was red first. The break series caught 31 of 31. Ten older breaks over code T6b replaces were re-pointed and caught again. Section 19.2.6 is corrected in place. The whole check passes |

## What it is

A customer's purchase history: what they bought and gave back, read from the documents that name them. The customers
module's view `reporting.purchase` has one row per line of a posted sale, an invoice that is issued, part paid, paid
or credited, a posted refund, and the new sale of an exchange (called `exchange`); a refund's row is signed below
zero, a reversed document is left out, and the party is the survivor of the document's party, so a merged duplicate's
documents are its survivor's. The report subject `purchase` over it is a pack object of the customers pack, with four
measures: `bought_qty`, `returned_qty`, `bought_net` (net of returns, before tax) and `visits` (sales and invoices).
`report.query` asks it as any subject, scoped to the units the caller may see. `customer.get` adds the last 20
documents and the totals. The shop world names customers and merges a duplicate, and its key gives each customer's
figures (CUS-009).

## What was changed

- **Core migration 0068** (`0068_subjects.sql`): a module's report subject is a pack object (section 13, question 6).
  `control.install_subject` writes the subject's row (origin `pack`) after checking that its view is in `reporting`
  and has every column it names, and sets its groupings anew (so an upgrade changes them); a code the core holds is
  refused. `control.retire_subject` takes away the subject with every version of its measures and its groupings,
  unless the business's own measures or saved reports read it. `control.pack_object_use` (0061's) gains the kind
  `subject`, which says which of them read it.
- **The gate**: the installer-only commands `subject.install` and `subject.retire` (`handlers/reports.rs`); the core
  section `subjects` (before `measures`); a pack's measure names its subject as a reference (the core's
  `journal_line`, or a subject of a pack), so it waits for the subject at install. Registry version m8.6
  (`tests/registry_version.rs`); `ledgerd`'s `tests/serve.rs` lists the two commands.
- **The installer's plan** (`plan.rs`): a pack's removal retires a subject by `subject.retire`; an upgrade sets a
  changed subject again, and retires one the manifest no longer has.
- **The customers module's migration 0003** (`0003_purchases.sql`): the view `reporting.purchase`, security barrier,
  scoped as the journal's view is (the session's units, or its own events).
- **The customers pack**: `[[subjects]]` `purchase` (groupings party, month, year, item, SKU, doc_type, document,
  unit, currency; the party's and item's fields through `party_column` and `item_column`) and its four
  `[[measures]]`.
- **The customers module** (`reads.rs`): `customer.get` answers `history` (the last 20 documents of the survivor and
  its duplicates, newest first by day then number: number, day, doc_type, total_minor, tax_minor, lines) and
  `totals` (the four measures as `report.query` answers them: a quantity as text, money and visits as numbers), both
  from the view, in the read's own snapshot. Module version 3 (`tests/registry_version.rs`).
- **The shop world** (`ledger-sim`, `world/shop_small.rs`): the customers P-BEN, P-CHUA and P-ALICE-2 beside P-ALICE;
  about one sale in four names one, chosen from a stream of the seed of its own, so every sale's money and stock are
  as before; P-ALICE-2 is merged into P-ALICE (`party.merge`, before the doors open) from day 5 once it has bought.
  `ledger-sim world --purchases` prints the key's figures per customer under its survivor, worked out from the
  recorded commands.
- **Pins**: 68 core migrations (`ledger-kernel` `tests/schema.rs`, `ledgerd` `tests/migrate.rs`, `tests/modules.rs`).
- **Section 19.2.6** rewritten with the answers (below).
- **Two pack headers rewrapped** (review nit N1 of task 5d): `packs/domain/sales-1.0.toml` and
  `packs/reference/ref-sales-country-1.0.toml`, comment lines past 120 characters; no break is anchored on them.

### What moved in the world

The world gains three parties (three `party add` lines in `ledger-sim tql-file`), a `--party` on the sales that name
a customer (80 of seed 7's 278 sales over 9 days), and one command, `party.merge` (seed 7: command 155, 5 December).
Every command after it moves one place, so its key (`shop-small-7-NNNNN`) and its planted case's position in
`ledger-sim world --manifest` move by one; the planted cases, their days and outcomes are the same. The money and
stock of every day end (`--day-ends`, `--moved`) are unchanged. No world file is kept in the repository.

## What it must do

| Promise | Tests |
|---|---|
| the subject is the customers pack's, listed with its measures and groupings | `the_subject_is_listed` |
| a sale's lines, a walk-in sale left out of every party | `a_sale_s_lines`, `a_sale_without_a_party` |
| a refund counted as returned, net taken away | `a_refund_counts_returned` |
| an exchange: one refund row, one exchange row, no visit | `an_exchange_counts_one_refund_and_one_exchange_row` |
| a line's figures after its order-discount share; refunded in two steps nets to zero | `a_discounted_sale_refunded_in_two_steps_nets_to_zero` |
| an invoice counts, its credit note returns, a voided one is nothing | `an_invoice_counts` |
| reversed sales and refunds left out | `reversed_documents_left_out` |
| grouped by the business's month, by item and by a party's field | `grouped_by_month`, `grouped_by_item_and_field` |
| a merged duplicate's documents, and a chain of merges, are the survivor's | `a_merged_duplicate_s_documents`, `a_merge_chain` |
| a redaction keeps the history | `a_redacted_customer_s_history` |
| a manager sees only their shop's rows | `scope_is_the_unit_s`, `customer_get_scoped` |
| `customer.get`'s history (last 20, newest first) and totals, on a duplicate too | `customer_get_history`, `customer_get_on_a_duplicate` |
| no subject without the customers pack; gone with it; kept while a saved report reads it | `without_the_customers_pack`, `a_subject_gone_with_its_pack`, `a_subject_read_by_a_saved_report_stays` |
| `subject.install` is the installer's alone; an upgrade changes a subject | `subject_install_installer_only`, `a_pack_upgrade_changes_a_subject` |
| the world's key, worked out from its commands (CUS-009) | `ledger-sim` `tests/shop_small.rs`: `the_key_s_purchases` |
| CUS-009 through `tql`: the shop world's 9 days, each customer's figures equal to the key's | `sales_service.rs`: `cus_009_purchase_history` |
| the rest unchanged | sales (46), invoices (40), refunds (35), payouts (29), stock (35), customers (40), serve (19), the whole simulator (182) |

## Run it again

```
scripts/verify M8 T6b-purchases green -- scripts/capped cargo test -p ledgerd --test purchases --no-fail-fast
scripts/verify M8 T6b-world green -- scripts/capped cargo test -p ledger-sim --test shop_small --no-fail-fast
scripts/verify M8 T6b-service green -- scripts/capped cargo test -p ledgerd --test sales_service --no-fail-fast
scripts/verify M8 T6b-neighbours green -- scripts/capped cargo test -p ledgerd --test sales --test invoices --test refunds --test payouts --test stock --test customers --test serve --no-fail-fast
scripts/verify M8 T6b-pins green -- scripts/capped cargo test -p ledgerd --test migrate --test modules --no-fail-fast
scripts/verify M8 T6b-schema green -- scripts/capped cargo test -p ledger-kernel --test schema --no-fail-fast
scripts/verify M8 T6b-registry green -- scripts/capped cargo test -p ledger-gate -p ledger-mod-customers --test registry_version --no-fail-fast
scripts/verify M8 T6b-sim green -- scripts/capped cargo test -p ledger-sim --no-fail-fast
verification/M8/T6b-purchases-mutations.sh
scripts/check
```

Every build and run used `CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0` (no debug information or incremental files,
to keep the build small on a full disk). The service tests run the built `tql` and `ledger-sim`: build them first
(`cargo build -p tql -p ledgerd -p ledger-sim`).

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red, purchases | `evidence/T6b-purchases.red.log` | before any code: 20 of 21 fail (the pack has no subject); `without_the_customers_pack` passes, as it must with no subject anywhere |
| Red, world | `evidence/T6b-world.red.log` | `the_key_s_purchases` (no `--purchases`) and the test of the shop's command names (no `party.merge`) fail; 19 pass |
| Red, service | `evidence/T6b-service.red.log` | `cus_009_purchase_history` fails (no `--purchases`); the other 6 pass |
| Green, purchases | `evidence/T6b-purchases.green.log` | 22 of 22 |
| Green, world | `evidence/T6b-world.green.log` | 21 of 21 |
| Green, service | `evidence/T6b-service.green.log` | 7 of 7 |
| Green, the neighbours | `evidence/T6b-neighbours.green.log` | sales 46, invoices 40, refunds 35, payouts 29, stock 35, customers 40, serve 19: all pass |
| Green, the pins | `evidence/T6b-pins.green.log` | 7 of 7 (`migrate`, `modules`: 68 migrations) |
| Green, schema | `evidence/T6b-schema.green.log` | 9 of 9 (68 migrations) |
| Green, registries | `evidence/T6b-registry.green.log` | the gate's (m8.6) 1 of 1, the customers module's (version 3) 3 of 3 |
| Green, the whole simulator | `evidence/T6b-sim.green.log` | 182 of 182 |
| The whole check | `evidence/T6b-workspace.green.log` | `scripts/check`, run with `CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0`: all passed; the test services, format, lint, the fault points, the tests (1534), the modules alone, the crate graph, licences, the guard tests (74), the tool tests (71), break anchors (2074), secrets, the evidence audit |

**The red runs took tries.** The purchases red's first try did not build (a query built with `format!`, which sqlx
does not take); its second had three tests that passed for an empty reason (a redaction compared two nulls, a removal
never saw the subject there, a refund paid 0.00); each was tightened before the third, which is the evidence. The
service red's first try did not build (the world's replay was split at the wrong call when it was made a helper).

**Tests changed after the red run:**
1. `report.query` answers money and a number as JSON numbers, a quantity as text: the purchases test reads either,
   the key (`--purchases`) and `the_key_s_purchases` print money and visits as numbers, and `customer.get`'s totals
   are as `report.query`'s.
2. `shop_small.rs`: the replay that checks every command's cost knows `party.merge` (it moves nothing).
3. `purchases.rs`: `a_subject_read_by_a_saved_report_stays` added; in `grouped_by_month` the 1 February sale is at
   07:00 (+08), still 31 January in UTC, so a day taken in UTC shows.
4. `ledgerd` `tests/serve.rs`: the served registry's core commands include `subject.install` and `subject.retire`.
5. Already in the red runs, for the record: `sales_service.rs`'s world replay became the helper `apply_world` (the
   nine-day test calls it as before) and `business_with` takes more packs; `shop_small.rs`'s set of command names
   has `party.merge`.

## The tests were tested

**T6b's own breaks** (`T6b-purchases-mutations.sh`), `evidence/T6b-purchases-mutations.red.log`: **31 of 31
caught**. The tests pass again on the restored code. Each break's anchor is one line, found on exactly one line.

| Break | Tests that fail |
|---|---|
| a refund's row not signed below zero | 5 |
| an exchange's sale not called exchange | 2 |
| a voided invoice counted | 1 (`an_invoice_counts`) |
| a reversed sale or refund counted | 1 (`reversed_documents_left_out`) |
| invoices left out | 1 (`an_invoice_counts`) |
| the party as written, not its survivor | 4 |
| a visit on every line | 12 |
| an exchange counted as a visit | 2 |
| net with its tax | 15 |
| a refund's units counted as bought | 5 |
| a refund's units not counted as returned | 5 |
| every unit seen, whatever the caller's scope | 2 (`scope_is_the_unit_s`, `customer_get_scoped`) |
| the day in UTC, not the business's zone | 1 (`grouped_by_month`) |
| an upgrade adds to the groupings it had (not set anew) | 1 (`a_pack_upgrade_changes_a_subject`) |
| the subject kept when retired | 1 (`a_subject_gone_with_its_pack`) |
| retired though a saved report reads it | 1 (`a_subject_read_by_a_saved_report_stays`) |
| subject.install not the installer's alone | 1 (`subject_install_installer_only`) |
| a measure does not wait for its pack's subject | 22 (the pack does not install) |
| a pack's removal releases its subject (not retired) | 1 (`a_subject_gone_with_its_pack`) |
| an upgrade refuses to change a subject | 1 (`a_pack_upgrade_changes_a_subject`) |
| the history past 20 documents | 1 (`customer_get_history`) |
| the history oldest first | 1 (`customer_get_history`) |
| the history of the party named, not of its survivor | 1 (`customer_get_on_a_duplicate`) |
| no totals | 4 |
| bought_net reads the gross | 12 |
| no grouping by party | 13 |
| the world never merges its duplicate | 3 (`the_key_s_purchases`, `cus_009_purchase_history` among them) |
| the world names no customer | 3 |
| the key counts a duplicate apart from its survivor | 2 (`the_key_s_purchases`, `cus_009_purchase_history`) |
| the key adds a refund instead of taking it away | 2 (`the_key_s_purchases`, `cus_009_purchase_history`) |
| the key counts an exchange as a visit | 2 (`the_key_s_purchases`, `cus_009_purchase_history`) |

The series ran before `cargo fmt`, which rewrapped three lines of `world/shop_small.rs` and test files; no anchor is
on them, and the anchor check finds all 2074 anchors on exactly one line after it.

**Not tested:** a subject over a view that is not there, or a column the view lacks, and a code the core holds,
refused by `subject.install`: no pack in the repository tries either. The read group: stored, not enforced (the view
scopes the rows, as the journal's does).

**The older scripts over code T6b replaces.** `control.pack_object_use` is replaced in 0068 (0061's, with a subject),
so the eight breaks anchored on it in 0061 were re-pointed to 0068. Two breaks in `plan.rs` found their line changed;
the line was put back as it was and the subject given an arm of its own, so they need no change. The older scripts
take no `ONLY`, so each ran whole (T5e's twice, once for each of its re-checks: the two logs are the same series).

| Script | Re-pointed | Evidence | Caught |
|---|---|---|---|
| M7 T4 remove | 2 breaks of what uses an object, to 0068 | `evidence/T6b-rerun-M7-T4-unused.red.log` | 15 of 15 |
| M7 T4b upgrade | none (the line in `plan.rs` put back) | `evidence/T6b-rerun-M7-T4b-dropped-rule.red.log` | 12 of 12 |
| M7 T5e field measures | 2 breaks to 0068; one in `plan.rs` as T4b's | `evidence/T6b-rerun-M7-T5e-unused.red.log`, `evidence/T6b-rerun-M7-T5e-dropped-measure.red.log` | 18 of 18 |
| M8 T3 sections | 2 breaks to 0068 (a variable of their own) | `evidence/T6b-rerun-M8-T3-unused.red.log` | 25 of 25 |
| M8 T8b1 pack business measures | 1 break to 0068 | `evidence/T6b-rerun-M8-T8b1-removal.red.log` | 11 of 11 |
| M8 T8b2 variant fields | 1 break to 0068; its file added to those it restores | `evidence/T6b-rerun-M8-T8b2-unused.red.log` | 17 of 17 |

T8b2's script broke `pack_object_use` in a file it did not list among those it checks and restores (its `files` named
only the 0058 migration and the dictionary): a break there was left in place after the run. Its file is now listed.

## Found on the way

1. **No subject could be a pack's.** Section 13 decided a module's subject is a pack object but nothing made one:
   no section, no command. T6b builds them (question 1, a).
2. **There is no exchange document.** Task 5c's exchange is a refund and a sale linked `exchange_of`; the subject
   calls that sale `exchange` (question 2).
3. **A document written before a merge names the duplicate.** The view resolves the survivor when read; 0062 keeps
   every duplicate pointing at the last survivor, so one step is the end of a chain.
4. **A pack's measure did not wait for its pack's subject.** The installer's preview tries each step whose needs are
   made; a measure needed only its field, so it was tried before the subject and refused. It now names its subject.
5. **`report.query`'s answer**: money and numbers as JSON numbers, quantities as text (the tests first assumed text).

## Deviations from section 19.2.6

All are corrected in the section in place.
1. Rows of invoices (not voided) as well as sales, refunds and exchanges; reversed documents left out.
2. `doc_type` is `sale`, `invoice`, `refund` or `exchange`; `visits` counts sales and invoices (not exchanges), not
   "sale documents".
3. `bought_net` is net of returns and before tax; a line's figures are after its order-discount share.
4. The subject is a pack object (`subjects`, `subject.install`), the view the module's.
5. `customer.get`'s history and totals are spelled out, and scoped as the subject is; a redaction keeps them.
6. The shop world's customers and merge, and `world --purchases`.

## Open

None.
