# Verification report: M8, T5c: refunds and exchanges

| | |
|---|---|
| Milestone | M8 |
| Task | T5c: refunds and exchanges (design `docs/design/m8-shop-track.md`, section 23, corrected in place with the answers to its questions) |
| Cases | SAL-003, SAL-004, SAL-006, SAL-008, STK-003, SGP-003, SIM-011, SIM-012, SIM-013, SIM-019, and section 23.3's tests |
| Date | 20 December 2026 |
| Base | `9213827` (main, section 23 merged) |
| Verdict | **Done.** Every promise of section 23 has a test that passes, and each test was red first. The break series caught 49 of 49. The review found that part of a line lost an exact half cent (R1, below): a test was added (red, then green), the rounding fixed, and the four breaks on those lines run again, all caught. The older scripts over code T5c replaces, re-pointed, caught everything again: T5a 39 of 39, T5b 32 of 32, M8 T2a 16 of 16, M7 T5d 7 of 7. One restore check of T5b's first rerun failed once, and the test is unknown (under "The tests were tested"). The whole check passes |

## What it is

A shop gives goods and money back. `refund.record` names a sale or an invoice, by its number or by its command's key,
and gives back some of its lines, at the figures each line was written with: the tax of the sale's day, the
discount it took, and the cost of the goods. Part of a line rounds cumulatively, so a line given back in steps gives
back exactly what it took. The goods come back to the shelf they left from at the cost the line took, or they stay
out (`restock` is required). The money goes back by any of the business's methods. A refund of an invoice is a credit
note: it settles what is still owed first, and when every line is back the invoice is `credited`. `exchange.record`
is a refund and a new sale in one event, `R-` then `S-`, paid by the signed difference. `refund.reverse` undoes a
refund, or an exchange whole. Staff's refunds over S$150.00 wait for approval, and so do staff's back-dated sales.

## What was changed

- **Migration 0066** (`0066_refunds.sql`):
  - `kernel.document_line` gains `cost_minor` (what the line's goods cost when sold) and `of_line_no` (the line of
    the document a refund's line gives back). `kernel.backfill_line_costs()` fills the cost of older sales and
    invoices from their first money entry's valued lines, in line order, only where the variant and the units match;
    the migration runs it with the lines' unchangeable trigger lifted for the one statement.
  - `write_document_lines` writes both columns. `record_sale` and `record_invoice` are replaced: the document's lines
    are now written after the money entry, taking each line's cost from the entry's valued lines.
  - `kernel.record_refund`: a step 0 locks the named document's row (`refund_of_named`: by number or key; an `R-`,
    a reversed sale or a voided invoice is refused, `refund.of-not-open`) and reads what is left under the lock. Each
    line is matched by SKU or by `line` (`refund.line-differs` for another price or tax code), checked against what
    is left (`refund.over`), and given back at its written figures, cumulatively rounded. Restocked: the quantity
    entry back to the line's location (or the one given) and the restock way at the line's cost. The payments must
    equal what is paid back (`refund.payments`). A credit note credits the receivable under the invoice's party up to
    what is owed first, and moves the invoice by its standing.
  - `kernel.record_exchange`: one payment, signed; the returned and new variants' valuations locked in one call;
    `record_refund` for the returns (always restocked), then `record_sale` for the new lines, linked `exchange_of`;
    the difference must equal the payment (`exchange.payments`). An invoice is refused: an exchange is of a sale.
  - `kernel.reverse_refund`: the refund's whole event reversed by `reverse_entries`, the documents moved to
    `reversed`, a credited invoice moved back. Refused while an exchange's sale has a posted refund of its own
    (`refund.reverse-refunded`).
  - `invoice_owed` counts the receivable part of posted refunds. `reverse_payment` refuses a payment of an invoice
    with a posted refund (`payment.reverse-refunded`), and `void_invoice` refuses such an invoice
    (`invoice.void-refunded`).
- **The module** (`crates/ledger-mod-sales`), version `4`:
  - Migration `0004_refunds.sql`: `mod_sales.refund`, `exchange` and `unrefund`; `mod_sales.record` passes
    `effective_at`, refused when in the future (`mod_sales.not_future`); `mod_sales.lands` also places a refund or an
    exchange in the unit of the document it names.
  - The commands `refund.record`, `exchange.record` and `refund.reverse`; `sale.record` takes `effective_at`; the
    registry digest.
- **The pack** `sales-1.0`, filled in place: the numbering `R-` with its move to `reversed`; the invoice's moves to
  and from `credited`; the link kinds `refund_of` (refund to sale or invoice) and `exchange_of` (sale to sale); the
  rules `refund-limit` and `sale-back-dated`.
- **The rules' facts** (`ledger-control`): a core fact `today`, the business's day, beside `date`.
- **The world** (`ledger-sim`): `shop-small` changes the GST rate in the country pack's table `gst`
  (`band:standard`), no longer in a table of its own; the replay writes the long forms of the refund's and the
  exchange's lines, returns and payments, and gives `sale.record`, `refund.record` and `exchange.record` the world's
  time unless the command has its own.
- **Pins:** the kernel's migration list and version (66), `ledgerd`'s `migrate.rs` and `modules.rs`.
- **Older break scripts re-pointed** to 0066 and the module's 0004, where they replace a function those scripts
  break (below).
- **Design section 23, corrected in place:** the answers to the three questions, and what was found while building.

## What it must do

Each promise of section 23 and its test (`crates/ledgerd/tests/refunds.rs` unless named):

| Promise | Tests |
|---|---|
| a line given back, restocked, at the sale's cost (SAL-003, STK-003) | `sal_003_one_line_refunded_restocked`, `stk_003_the_sale_s_cost_comes_back` |
| restock or not (SIM-019), and where | `a_refund_without_restock`, `restock_to_the_sale_s_location`, `a_refund_names_its_lines_and_restock` |
| the line's written figures, never worked out again | `the_tax_given_back_is_the_sale_s`, `a_refund_keeps_the_rounding_of_its_sale`, `a_discounted_line_refunded` |
| part of a line rounds cumulatively, an exact half up | `part_of_a_line_rounds_cumulatively`, `part_of_a_line_rounds_a_half_up` |
| the line found and checked | `a_refund_line_that_differs`, `two_lines_of_one_sku_need_line` |
| what is left (SAL-006), per line, under the row lock | `sal_006_more_than_is_left`, `left_is_per_line`, `two_refunds_of_the_last_units_at_once` (200 rounds) |
| the payments | `the_payments_of_a_refund` |
| what a refund may name; where it lands | `a_refund_named_by_its_sale_s_key`, `a_refund_of_what_is_not_open`, `event_reverse_of_a_refund_or_its_sale`, `a_refund_lands_in_the_sale_s_unit` |
| one event | `a_refund_is_one_event` |
| undone | `a_refund_reversed`, `a_credit_note_reversed`, `an_exchange_reversed_whole` |
| credit notes (SGP-003) | `a_credit_note_first_settles_what_is_owed`, `a_refunded_invoice_is_not_voided_nor_its_payment_reversed`, `sgp_003_credit_notes_by_their_invoice_s_rounding` |
| exchanges (SIM-012, SAL-004, SAL-008) | `sim_012_an_exchange_to_a_dearer_size`, `an_exchange_paying_back_or_at_the_same_price`, `sal_004_a_fault_between_the_two_documents`, `an_exchange_s_returns_count_as_refunded`, `sal_008_exchanges_and_a_sale_at_once` (200 rounds) |
| the rules (SIM-013, SIM-011) | `sim_013_a_refund_over_the_limit`, `sim_011_a_back_dated_sale` |
| the line's cost backfilled, with its check | `the_line_cost_backfilled` |
| `today` a fact of every rule | `ledger-control`: `expressions::tests::today_is_a_fact_beside_date` |
| the world: the pack's rate table, the long forms, the time | `ledger-sim` `shop_small.rs`: `sim_015_a_change_of_the_gst_rate_takes_effect_on_its_date` (changed), `refunds_and_exchanges_read_in_their_long_form_with_their_time` |
| `tql` and the world's days 1-9 through the service (level 2) | `sales_service.rs`: `tql_refund_and_exchange`, `the_world_s_first_nine_days` |
| sales and invoices unchanged | `sales.rs` (46), `invoices.rs` (40), tasks 5a's and 5b's breaks again (below) |

## Run it again

```
scripts/verify M8 T5c-refunds green -- scripts/capped cargo test -p ledgerd --test refunds --no-fail-fast
scripts/verify M8 T5c-service green -- scripts/capped cargo test -p ledgerd --test sales_service --no-fail-fast
scripts/verify M8 T5c-today-fact green -- scripts/capped cargo test -p ledger-control --lib expressions::tests --no-fail-fast
scripts/verify M8 T5c-world green -- scripts/capped cargo test -p ledger-sim --test shop_small --no-fail-fast
scripts/verify M8 T5c-sim green -- scripts/capped cargo test -p ledger-sim --no-fail-fast
scripts/verify M8 T5c-sales green -- scripts/capped cargo test -p ledgerd --test sales --no-fail-fast
scripts/verify M8 T5c-invoices green -- scripts/capped cargo test -p ledgerd --test invoices --no-fail-fast
scripts/verify M8 T5c-stock green -- scripts/capped cargo test -p ledgerd --test stock --no-fail-fast
scripts/verify M8 T5c-registry green -- scripts/capped cargo test -p ledger-mod-sales --no-fail-fast
verification/M8/T5c-refunds-mutations.sh
scripts/check
```

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red, refunds | `evidence/T5c-refunds.red.log` | before any code: 34 of 34 fail |
| Red, the exact half (R1) | `evidence/T5c-half-up.red.log` | `part_of_a_line_rounds_a_half_up` fails: one unit of 14 gives back tax 0.00, not 0.01 |
| Red, the `today` fact | `evidence/T5c-today-fact.red.log` | `today_is_a_fact_beside_date` fails; the other 4 pass |
| Red, the world | `evidence/T5c-world.red.log` | `sim_015_…` (the pack's table) and `refunds_and_exchanges_read_in_their_long_form_with_their_time` fail; 18 pass |
| Red, service | `evidence/T5c-service.red.log` | with the task's code set aside: `tql_refund_and_exchange` (no such command), `the_world_s_first_nine_days` and `the_world_s_first_day` fail (see below) |
| Green, the exact half (R1) | `evidence/T5c-half-up.green.log` | 1 of 1, after the fix |
| Green, refunds | `evidence/T5c-refunds.green.log` | 35 of 35 (34 and the R1 test) |
| Green, service | `evidence/T5c-service.green.log` | 5 of 5, the world's first nine days among them |
| Green, the `today` fact | `evidence/T5c-today-fact.green.log` | 5 of 5 |
| Green, the world | `evidence/T5c-world.green.log` | 20 of 20 |
| Green, the whole simulator | `evidence/T5c-sim.green.log` | every `ledger-sim` test (181), SIM-015 and every older world test among them |
| Green, sales (task 5a's) | `evidence/T5c-sales.green.log` | 46 of 46 |
| Green, invoices (task 5b's) | `evidence/T5c-invoices.green.log` | 40 of 40 |
| Green, stock (task 4's) | `evidence/T5c-stock.green.log` | 35 of 35 |
| Green, registry | `evidence/T5c-registry.green.log` | 1 of 1 (the digest of version 4) |
| The whole check | `evidence/T5c-workspace.green.log` | `scripts/check`, run with `CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0` (no debug information or incremental files, to keep the build small on a full disk): all passed; the test services, format, lint, the fault points, the tests, the modules alone, the crate graph, licences, the guard tests (74), the tool tests (68), break anchors (1986), secrets, the evidence audit |

**The whole check after the review's fix took two runs.** The first failed at format: the new test was not yet
formatted. `cargo fmt` wrapped its lines, which changes nothing it does, and the second run passed everything.

**The service tests were written after the code,** so their red run was taken with the task's code set aside (the
migrations removed, the changed sources back as on the base) and put back after. `the_world_s_first_day`, which this
task did not change, failed in that run too. The test runs the built `ledger-sim` program, which
`cargo test -p ledgerd` does not rebuild, so the program still had the new replay: it wrote `--effective-at` for a
sale to a `sale.record` without that input. On the task's code it passes.

**Tests changed after the red run:**
1. `refunds.rs`: the refund helper leaves `payments` out when there are none (the gate refuses an empty list); a
   credit note that settles only what is owed has none.
2. `refunds.rs`: `the_line_cost_backfilled` changes the units of S-000001's line only, not of every sale's line 1.
3. The concurrent tests bind their keys before `tokio::join!` (a temporary dropped too early did not build).
4. Formatting (`cargo fmt`) after the series: lines wrapped in seven files, no change to what any test does.
5. After the review: `part_of_a_line_rounds_a_half_up` added (R1); no test changed.

## The tests were tested

**T5c's own breaks** (`T5c-refunds-mutations.sh`), `evidence/T5c-refunds-mutations.red.log`: **49 of 49 caught**.
The tests pass again on the restored code. After the series, `cargo fmt` wrapped the line one break was anchored on
(the replay's own-time check); it was re-anchored on the wrapped line, with the same break, and run alone:
`evidence/T5c-refunds-mutations-own-time.red.log`, caught by the same two tests.

**After the review's fix (R1)** the three breaks anchored on the rounding lines were re-anchored on the new lines,
the same breaks, and one break was added that brings the fault back (the tax divided before it multiplies). Run
alone: `evidence/T5c-refunds-mutations-r1.red.log` (the two "part of a line" breaks and the new one, 3 of 3) and
`evidence/T5c-refunds-mutations-r1-rate.red.log` ("the refund's tax worked out again at today's rate", 1 of 1).
The script now holds 50 breaks. The table gives each break's tests from its latest run.

| Break | Caught by |
|---|---|
| what is left not checked | `an_exchange_s_returns_count_as_refunded`, `left_is_per_line`, `sal_006_more_than_is_left`, `two_refunds_of_the_last_units_at_once` |
| part of a line's total rounded on its own (not cumulatively) | `part_of_a_line_rounds_cumulatively` |
| part of a line's tax rounded on its own (the last unit's remainder not taken) | `part_of_a_line_rounds_a_half_up`, `part_of_a_line_rounds_cumulatively` |
| part of a line's tax divided before it multiplies (an exact half lost; R1) | `part_of_a_line_rounds_a_half_up` |
| the refund's tax worked out again at today's rate | `a_discounted_line_refunded`, `a_refund_keeps_the_rounding_of_its_sale`, `part_of_a_line_rounds_a_half_up`, `part_of_a_line_rounds_cumulatively`, `sgp_003_credit_notes_by_their_invoice_s_rounding`, `the_tax_given_back_is_the_sale_s`, `the_world_s_first_nine_days` |
| what posted refunds gave back counts reversed ones | `a_refund_reversed` |
| what is left of a document counts reversed refunds | `a_refund_reversed` |
| the restock at today's average, not the line's cost | `a_refund_reversed`, `stk_003_the_sale_s_cost_comes_back`, `the_world_s_first_nine_days` |
| the restock written as a receipt (its last cost moved) | `stk_003_the_sale_s_cost_comes_back` |
| restock ignored: the goods always go back | `a_refund_without_restock` |
| restocked at the business's shop, not where the goods left | `restock_to_the_sale_s_location` |
| the location given for a restock ignored | `restock_to_the_sale_s_location` |
| the restock's cost of goods left in cost of goods | `a_credit_note_first_settles_what_is_owed`, `a_credit_note_reversed`, `a_discounted_line_refunded`, `an_exchange_paying_back_or_at_the_same_price`, `an_exchange_reversed_whole`, `an_exchange_s_returns_count_as_refunded`, `a_refunded_invoice_is_not_voided_nor_its_payment_reversed`, `a_refund_is_one_event`, `a_refund_lands_in_the_sale_s_unit`, `a_refund_line_that_differs`, `a_refund_named_by_its_sale_s_key`, `a_refund_of_what_is_not_open`, `a_refund_reversed`, `event_reverse_of_a_refund_or_its_sale`, `part_of_a_line_rounds_cumulatively`, `restock_to_the_sale_s_location`, `sal_003_one_line_refunded_restocked`, `sal_004_a_fault_between_the_two_documents`, `sal_008_exchanges_and_a_sale_at_once`, `sgp_003_credit_notes_by_their_invoice_s_rounding`, `sim_012_an_exchange_to_a_dearer_size`, `sim_013_a_refund_over_the_limit`, `stk_003_the_sale_s_cost_comes_back`, `the_payments_of_a_refund`, `the_world_s_first_nine_days`, `tql_refund_and_exchange`, `two_lines_of_one_sku_need_line` |
| the refund's payments not checked | `a_credit_note_first_settles_what_is_owed`, `the_payments_of_a_refund` |
| a refund line's price not checked | `a_refund_line_that_differs` |
| a refund line's tax code not checked | `a_refund_line_that_differs` |
| a SKU on two lines taken without its line | `two_lines_of_one_sku_need_line` |
| the refund_of link left out | `a_credit_note_first_settles_what_is_owed`, `a_credit_note_reversed`, `an_exchange_reversed_whole`, `an_exchange_s_returns_count_as_refunded`, `a_refunded_invoice_is_not_voided_nor_its_payment_reversed`, `a_refund_named_by_its_sale_s_key`, `a_refund_reversed`, `event_reverse_of_a_refund_or_its_sale`, `part_of_a_line_rounds_cumulatively`, `sal_003_one_line_refunded_restocked`, `sal_006_more_than_is_left`, `sim_012_an_exchange_to_a_dearer_size`, `tql_refund_and_exchange`, `two_refunds_of_the_last_units_at_once` |
| a refund of a reversed sale taken | `a_refund_of_what_is_not_open` |
| a refund of a refund taken as a sale's | `a_refund_of_what_is_not_open` |
| the refund in the root unit, not its document's | `a_refund_lands_in_the_sale_s_unit` |
| a refund lands nowhere (its document's unit not checked) | `a_refund_lands_in_the_sale_s_unit` |
| a line without its cost refunded anyway | `the_line_cost_backfilled` |
| a sale's lines keep no cost | `a_discounted_line_refunded`, `an_exchange_paying_back_or_at_the_same_price`, `an_exchange_reversed_whole`, `an_exchange_s_returns_count_as_refunded`, `a_refund_is_one_event`, `a_refund_keeps_the_rounding_of_its_sale`, `a_refund_lands_in_the_sale_s_unit`, `a_refund_line_that_differs`, `a_refund_named_by_its_sale_s_key`, `a_refund_of_what_is_not_open`, `a_refund_reversed`, `a_refund_without_restock`, `event_reverse_of_a_refund_or_its_sale`, `left_is_per_line`, `part_of_a_line_rounds_cumulatively`, `restock_to_the_sale_s_location`, `sal_003_one_line_refunded_restocked`, `sal_004_a_fault_between_the_two_documents`, `sal_006_more_than_is_left`, `sal_008_exchanges_and_a_sale_at_once`, `sim_012_an_exchange_to_a_dearer_size`, `sim_013_a_refund_over_the_limit`, `stk_003_the_sale_s_cost_comes_back`, `the_line_cost_backfilled`, `the_payments_of_a_refund`, `the_tax_given_back_is_the_sale_s`, `the_world_s_first_nine_days`, `tql_refund_and_exchange`, `two_lines_of_one_sku_need_line`, `two_refunds_of_the_last_units_at_once` |
| the backfill skips its check of variant and units | `the_line_cost_backfilled` |
| a credit note pays back first, not what is owed | `a_credit_note_first_settles_what_is_owed`, `a_credit_note_reversed`, `a_refunded_invoice_is_not_voided_nor_its_payment_reversed`, `sgp_003_credit_notes_by_their_invoice_s_rounding` |
| what is owed ignores credit notes | `a_credit_note_first_settles_what_is_owed`, `a_credit_note_reversed` |
| an invoice never credited | `a_credit_note_first_settles_what_is_owed`, `sgp_003_credit_notes_by_their_invoice_s_rounding` |
| a refunded invoice voided | `a_refunded_invoice_is_not_voided_nor_its_payment_reversed` |
| a payment of a refunded invoice reversed | `a_refunded_invoice_is_not_voided_nor_its_payment_reversed` |
| a credited invoice not moved back when its refund is undone | `a_credit_note_reversed` |
| the exchange takes its S- number before its R- | `an_exchange_paying_back_or_at_the_same_price`, `an_exchange_reversed_whole`, `an_exchange_s_returns_count_as_refunded`, `sal_004_a_fault_between_the_two_documents`, `sal_008_exchanges_and_a_sale_at_once`, `sim_012_an_exchange_to_a_dearer_size`, `the_world_s_first_nine_days`, `tql_refund_and_exchange` |
| the exchange's difference not checked | `an_exchange_paying_back_or_at_the_same_price` |
| the exchange's payment sign ignored | `an_exchange_paying_back_or_at_the_same_price`, `tql_refund_and_exchange` |
| the exchange_of link left out | `sim_012_an_exchange_to_a_dearer_size` |
| a fault in the exchange's sale leaves its refund written | `sal_004_a_fault_between_the_two_documents` |
| refund.reverse leaves the exchange's sale posted | `an_exchange_reversed_whole` |
| refund.reverse over the exchange's sale's own refund | `an_exchange_reversed_whole` |
| a sale in the future taken | `sim_011_a_back_dated_sale` |
| sale.record's time not passed to the kernel | `sim_011_a_back_dated_sale`, `the_world_s_first_nine_days` |
| the refund limit only warns | `sim_013_a_refund_over_the_limit`, `the_world_s_first_nine_days` |
| the refund limit holds at 150.00 | `sim_013_a_refund_over_the_limit` |
| a back-dated sale only warns | `sim_011_a_back_dated_sale`, `the_world_s_first_nine_days` |
| today's sale held as back-dated | `sim_011_a_back_dated_sale` |
| today is the command's date, not the business's | `expressions::tests::today_is_a_fact_beside_date`, `sim_011_a_back_dated_sale`, `the_world_s_first_nine_days` |
| the world's sales, refunds and exchanges not dated | `refunds_and_exchanges_read_in_their_long_form_with_their_time`, `the_world_s_first_nine_days` |
| the back-dated sale's own time doubled by the world's | `refunds_and_exchanges_read_in_their_long_form_with_their_time`, `the_world_s_first_nine_days` |
| a refund's line not in its long form | `refunds_and_exchanges_read_in_their_long_form_with_their_time`, `the_world_s_first_nine_days` |
| an exchange's return not in its long form | `refunds_and_exchanges_read_in_their_long_form_with_their_time`, `the_world_s_first_nine_days` |
| the world changes a rate table of its own | `sim_015_a_change_of_the_gst_rate_takes_effect_on_its_date`, `the_world_s_first_nine_days` |

**Not tested:**
1. **The valuations of an exchange's returned and new variants locked in two calls,** and **the document's row
   locked after the valuations or the counter** (23.2.3, 4.4). The gate takes the business's write lock (M6, task 3)
   before every command that writes, so no two refunds or exchanges of one business overlap, and no test can see
   either order (as tasks 5a and 5b found). `lock_valuations` still refuses a variant that sorts before one already
   held in the event. `two_refunds_of_the_last_units_at_once` and `sal_008_exchanges_and_a_sale_at_once` pass either
   way.
2. **`refund.reverse` costing the restock again:** the reversal is `kernel.reverse_entries`, unchanged since task 5b
   and broken by its own script.

**The older scripts whose anchors T5c moved** (0066 replaces `write_document_lines`, `record_sale`,
`record_invoice`, `invoice_owed`, `reverse_payment` and `void_invoice`; the module's 0004 replaces `mod_sales.record`
and `mod_sales.lands`), each run again:

| Script | Re-pointed | Evidence | Caught |
|---|---|---|---|
| M8 T5a sale | 7 breaks to 0066 (`record_sale`), 1 to the module's 0004 (`mod_sales.record`) | `evidence/T5c-rerun-M8-T5a-sale-2.red.log` | 39 of 39 |
| M8 T5b invoices | 6 breaks to 0066, 1 to the module's 0004 (`mod_sales.lands`) | `evidence/T5c-rerun-M8-T5b-invoices-2.red.log` | 32 of 32 |
| M8 T2a documents | 4 breaks to 0066 (`write_document_lines`) | `evidence/T5c-rerun-M8-T2a-documents.red.log` | 16 of 16 |
| M7 T5d dated postings | 1 break: the replay's dated-commands line, now two lines | `evidence/T5c-rerun-M7-T5d-dated-postings.red.log` | 7 of 7 |

**Two first runs were not clean, and are kept:**
1. **T5a, first run** (`evidence/T5c-rerun-M8-T5a-sale.red.log`): 37 caught, 2 not run. Both are breaks in two
   places whose second text 0066 and 0004 had changed (a variable renamed; `mod_sales.record`'s line now carries
   `effective_at`). `scripts/check-break-anchors` checks only a break's first text, so it did not see them. Both were
   re-pointed, every second text of the five scripts above was checked to be found exactly once, and the second run
   caught 39 of 39.
2. **T5b, first run** (`evidence/T5c-rerun-M8-T5b-invoices.red.log`): every break caught (32, the same tests failing
   for each as in T5b's own run), but **the final check on the restored code failed once** ("NOT RESTORED"). The
   files were clean. The script does not print which test failed, so **which test it was is unknown.** Right after,
   `invoices.rs` passed 40 of 40 and `sales_service.rs` 5 of 5. The second run caught 32 of 32 and its restored check
   passed. Both suites were then run three more times each (`evidence/T5c-flake-1-invoices.green.log`,
   `evidence/T5c-flake-2-invoices.green.log`, `evidence/T5c-flake-3-invoices.green.log`,
   `evidence/T5c-flake-1-service.green.log`, `evidence/T5c-flake-2-service.green.log`,
   `evidence/T5c-flake-3-service.green.log`): **40 of 40 and 5 of 5 every time**, so the flaky test was not
   caught. Both suites' clock reads use the Singapore day; the concurrent tests (200 rounds) are the likeliest
   suspects, unproven.

Break anchors: 1986, each found on exactly one line.

## Found on the way

0. **Found in review (R1): part of a line lost an exact half cent.** `record_refund` worked out
   `frac := (r + q) ÷ Q` first and then `round(F × frac)`. The division is cut short at 20 places, so an exact half
   could land just below it: 14 × 0.06 (tax 0.07), one unit back, gave tax round(7 × 0.0714…) = 0.00, where
   round(7 × 1 ÷ 14) = round(0.5) = 0.01. The last unit put the line right, but the refund in between was a cent
   off. Now every figure (total, tax, cost, discount, the order discount's share) multiplies first:
   `round(F × (r + q) ÷ Q)`. The answer key needs no change: the world refunds whole lines only (a line of one
   pair), so it never takes part of a line.
1. **The gate refuses an empty record list,** so an optional list input (a refund's `payments`) is left out, never
   sent empty.
2. **`scripts/check-break-anchors` checks only a break's first text:** a break in two places can be "not run" while
   the check passes. Worth a fix in the tool (not done here).
3. **The service tests run the built `ledger-sim` program,** which `cargo test -p ledgerd` does not rebuild: a red
   run with code set aside must rebuild it, or the world is the new one.
4. **The world's rate table was its own** (`gst_rate`), so a world run through the service never saw the rate it
   changed; it now changes the country pack's `gst`.

## Deviations from section 23

All are corrected in the section in place.
1. **An exchange's `payments` is a list of exactly one** (question 2), not a single record.
2. **`today` is a core fact of every rule** (question 3), not a module's `days_back`; the rule is `date < today`.
3. **`refund.record` and `exchange.record` take `effective_at`**, and the world gives sales, refunds and exchanges its
   time (question 1); `shop-small` uses the country pack's `gst` table.
4. **A refund's line records the line it gives back** (`of_line_no`), and a sale's or invoice's lines are written
   after the money entry, to keep their cost.
5. **An exchange is of a sale only;** an invoice is refused (invalid).

## Open

1. `scripts/check-break-anchors` and second texts (found on the way, 2).
2. The one failed restore check of T5b's first rerun: the test is unknown.
