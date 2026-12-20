# Verification report: M8, T5a: a sale

| | |
|---|---|
| Milestone | M8 |
| Task | T5a: a sale (design `docs/design/m8-shop-track.md`, section 21, corrected in place with the answers to its questions) |
| Cases | SAL-001, SAL-002, SAL-009, SAL-010, SAL-011, and the sale halves of STK-004, STK-014 and STK-019. Section 21.3's tests, and the ones the questions asked for |
| Date | 20 December 2026 |
| Base | `b504c9c` (main, section 21 merged) |
| Verdict | **Done.** Every promise of section 21 has a test that passes, each test was red first, and the break series caught 37 of 39 in its first run; after one test was tightened and one break re-anchored, a second full run caught 39 of 39. One break was dropped and is listed under "Not tested". The four older scripts over code T5a changes all caught again. The whole check passes |

## What it is

A shop sells: one command, `sale.record`, takes the location, the lines (SKU, quantity, unit price, tax code, an
optional discount), an optional order discount, the payments by method, and an optional customer. The kernel works
out every figure: each line's share of the order discount, the tax included in the price (per line or per document,
as the business's setting says, at the rate of the sale's own day), the total, the cost of goods at the average of
the moment. It writes the document, its lines, the quantity entry and the money entry as one event, and refuses a
sale whose payments are not its total.

## What was changed

- **Migration 0064** (`0064_sales.sql`):
  - `kernel.document.party_id`: nullable, a foreign key to the party. `make_document` takes `party` (a code) and
    stores its survivor.
  - A setting's code may have three parts (`sales.method.cash`); 0061 allowed two.
  - `kernel.record_sale(s)`: the checks (the location; each line's SKU, quantity, price, discount and tax code; the
    order discount; the payments' methods and amounts; the customer), then, in the lock order: the valuations, the
    number (the numbering's first status), the document's lines, the quantity entry, the money entry (the payments;
    sales and output tax; each line's cost at cost), and the lines' agreement with the money entry. Its answer names
    each line's figures and cost, the payments by account, and how many valuations it locked.
  - Helpers: `sale_spread` (an amount over weights, half up, the remainder on the last, each share within 0 and its
    weight), `sale_lines_agree` (`sale.lines-agree`), whole cents, money words, a setting and its account.
- **The module** (`crates/ledger-mod-sales`), version `2`: migration `0002_sales.sql` with `mod_sales.record` (the
  owner's, security definer, calls the kernel) and `mod_sales.landing` (the location's unit); the command
  `sale.record` with its inputs; the registry digest.
- **Packs:** `sales-1.0` filled in place: the `S-` numbering (posted, reversed by the kernel), five account settings
  with no defaults, `group:sales` for staff and managers, and the rule `sale-discount-limit`. A new reference pack,
  `ref-sales-country-1.0`: the money accounts, the `gst` rate table (8 % in 2023, 9 % from 2024, 0), the tax codes
  `SR`, `ZR`, `ES` and `TX`, and the settings `tax.output_account`, `tax.rounding` (no default) and
  `sales.method.paynow`.
- **Rules read a module command's inputs** (`ledger-control::expressions`, and the gate's catalogue, which hands
  them over as `RuleCommand`s): typed from the input specs, an optional input not given is 0, "" or false, and an
  input named as a core fact keeps the core's meaning. A core command's facts are unchanged.
- **The world** (`ledger-sim`): a sale's and a refund's payments name the method (`cash`, `card`, `paynow`), the
  movements keep the accounts; the replay writes a sale's lines and payments in their long form (`--line`,
  `--payment`).
- **Pins:** the kernel's migration list and version (64), `ledgerd`'s `migrate.rs` and `modules.rs`.
- **Design section 21, corrected in place:** where the code lives, `--payment`, the day the settings are read, the
  state token's reads, `record_sale`'s grant, 21.2.4's facts, and item 9 of 21.6.

## What it must do

Each promise of section 21 and its test (`crates/ledgerd/tests/sales.rs` unless named):

| Promise | Tests |
|---|---|
| a sale: document, lines, quantity and money entries, one event | `sal_001_*`, `sal_002_*`, `the_sale_is_one_event` |
| the order discount spread by value, half up, the remainder on the last | `sal_010_*` (three), `an_order_discount_bigger_than_the_order` |
| tax included, per line or per document by code, at the sale's day's rate | `tax_per_line_inclusive_by_line`, `tax_per_document_inclusive`, `tax_by_document_groups_by_code`, `zero_rated_and_exempt`, `the_rate_on_the_sale_s_date`, `tax_rounding_unset_refuses` |
| the payments equal the total, each method to its own account | `payments_short_or_over`, `two_payments_of_one_method`, `an_unknown_method`, `a_method_with_no_account`, `paid_by_the_country_s_method`, `no_payment_or_no_tax_code` |
| tax codes for sales, lines a sale can take, nothing sold for nothing | `an_unknown_tax_code`, `a_purchase_code_on_a_sale`, `lines_a_sale_cannot_take`, `a_line_given_twice`, `a_zero_sale_is_refused`, `a_free_line_in_a_paid_sale` |
| stock: back-orders, the average of the moment, the location, the reach | `back_orders_off_refuses_beyond_on_hand`, `back_orders_on_sells_below_zero`, `sold_at_the_average_of_the_moment`, `the_location_must_be_one`, `staff_sell_in_their_shop_only` |
| the customer, the numbering, the outside order, the agreement | `a_walk_in_sale_has_no_party`, `a_merged_customer_is_the_survivor`, `an_unknown_customer`, `the_first_status_from_the_numbering`, `the_same_order_twice`, `the_same_key_twice`, `numbers_without_gaps`, `the_lines_must_agree`, `ledger_app_cannot_call_record_sale` |
| two at once | `two_sales_of_the_last_pair`, `a_sale_and_a_receipt_in_opposite_orders` (200 rounds each) |
| staff's large discounts held (SAL-009) | `sal_009_*` (four); `ledger-control`: `a_module_command_s_inputs_are_facts`, `a_missing_optional_input_is_zero_or_empty`, `a_name_clash_keeps_the_core_s_fact`, `a_core_command_s_facts_are_unchanged` |
| `tql` and the world's first day | `sales_service.rs`: `tql_records_a_sale`, `the_world_s_first_day` (every sale posted; the six money accounts and stock on hand at all 200 rows equal the answer key) |
| the world's sales by method, in their long form | `ledger-sim` `shop_small.rs`: `a_sale_reads_as_a_tql_call`, `a_sale_line_and_payment_read_in_their_long_form`, `every_sale_is_paid_in_each_way_somewhere` |

## Run it again

```
scripts/verify M8 T5a-sales green -- scripts/capped cargo test -p ledgerd --test sales --no-fail-fast
scripts/verify M8 T5a-sales-service green -- scripts/capped cargo test -p ledgerd --test sales_service --no-fail-fast
scripts/verify M8 T5a-rule-facts green -- scripts/capped cargo test -p ledger-control --lib expressions::tests
scripts/verify M8 T5a-world green -- scripts/capped cargo test -p ledger-sim --test shop_small --no-fail-fast
scripts/verify M8 T5a-registry green -- scripts/capped cargo test -p ledger-mod-sales --no-fail-fast
verification/M8/T5a-sale-mutations.sh
scripts/check
```

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red, sales | `evidence/T5a-sales.red.log` | before any code: 46 of 46 fail, at the pack install: the setting `sales.method.paynow` refused by `setting_def_code_check` (a code of three parts; question 4) |
| Red, service | `evidence/T5a-sales-service.red.log` | 2 of 2 fail, at the pack install |
| Red, rule facts | `evidence/T5a-rule-facts.red.log` | 2 of 4 fail: a module's inputs are no facts. The other two pass, as they must: they keep what was there (a core command's facts, a core name's meaning) |
| Red, world | `evidence/T5a-world.red.log` | 6 of 19 fail: payments by account, sales in their short form |
| Green, sales | `evidence/T5a-sales.green.log` | 46 of 46 |
| Green, service | `evidence/T5a-sales-service.green.log` | 2 of 2 |
| Green, rule facts | `evidence/T5a-rule-facts.green.log` | 4 of 4 |
| Green, world | `evidence/T5a-world.green.log` | 19 of 19 |
| Green, registry | `evidence/T5a-registry.green.log` | 1 of 1 (the digest of version 2) |
| The whole check | `evidence/T5a-workspace.green.log` | `scripts/check`: all passed; the tests, lint, format, the modules alone, the guard tests (74), the tool tests (68), break anchors (1904), the evidence audit |

Every red was red for the missing code, but the sales tests could get no further than the install: the
three-part setting code is part of 0064, so they show red for that code before anything else.

**The whole check took three runs.** The first failed in `ledgerd`'s `jobs.rs`:
`without_the_setting_the_service_runs_every_kind_that_is_due` (T4's) missed `stock.reorder-night`. The test reads the
runs once the verification is done, and the modules' jobs run after it, so under load the last one comes too late.
It passes alone, and the code it tests is not T5a's; it will be fixed separately. The second run passed all but the
evidence audit, which refused its own capture until it was staged; the third passed everything.

**Tests changed after the red run:**
1. `the_sale_is_one_event` faults the output tax account (in dollars) instead of the sales account, and checks that
   the refusal is the money entry's own (`entry.balances`). Before this, a break that swallowed the money entry's
   failure was still refused, by the kernel's later check that a sale's quantity and valued lines agree, so no test
   saw it.
2. `staff_sell_in_their_shop_only` moves two pairs to Orchard first: the gate checks reach after the command runs,
   and with nothing on hand the refusal was the stock's, not the reach's.

## The tests were tested

**T5a's own breaks** (`T5a-sale-mutations.sh`), in two full runs:
1. `evidence/T5a-sale-mutations.red.log`: **37 of 39 caught**. The two missed were caught alone after their tests
   were tightened (`ONLY=...`): the party (`evidence/T5a-sale-mutations-party.red.log`: `record_sale` had handed
   `make_document` the survivor it found itself, so `make_document`'s own survivor step was not under test; it now
   passes the code as given) and the one event (`evidence/T5a-sale-mutations-one-event.red.log`, above).
2. `evidence/T5a-sale-mutations-2.red.log`, after those changes: **39 of 39 caught**; the tests pass again on the
   restored code. The table is this run's.

| Break | Caught by |
|---|---|
| the order discount all on the first line | `sal_010_an_order_discount_over_three_lines`, `sal_010_nearly_the_whole_order`, `sal_010_the_spread_is_by_value` |
| the spread's remainder on the first line, not the last | `sal_010_an_order_discount_over_three_lines`, `sal_010_nearly_the_whole_order`, `tax_by_document_groups_by_code`, `tax_per_document_inclusive` |
| the spread by count, not by value | `sal_010_nearly_the_whole_order`, `sal_010_the_spread_is_by_value` |
| the spread rounded down, not half up | `sal_010_nearly_the_whole_order`, `tax_by_document_groups_by_code`, `tax_per_document_inclusive` |
| the last line's share left below zero | `sal_010_nearly_the_whole_order` |
| the last line's share left above its value | `sal_010_nearly_the_whole_order` |
| tax worked out exclusive (price x rate / 100) | `a_free_line_in_a_paid_sale`, `sal_001_a_sale_of_two_variants`, `sal_002_the_worked_sale`, `sal_010_an_order_discount_over_three_lines`, `tax_per_line_inclusive_by_line`, `the_rate_on_the_sale_s_date`, `the_world_s_first_day`, `tql_records_a_sale` |
| tax per line where the setting says per document | `tax_by_document_groups_by_code`, `tax_per_document_inclusive` |
| tax per document where the setting says per line | `tax_per_line_inclusive_by_line`, `the_world_s_first_day` |
| the document's tax not spread back to its lines | `tax_by_document_groups_by_code`, `tax_per_document_inclusive` |
| the rate read on the day recorded, not the sale's own day | `the_rate_on_the_sale_s_date` |
| tax.rounding unset taken as per line | `tax_rounding_unset_refuses` |
| the agreement check's body emptied | `the_lines_must_agree` |
| the payments' total not checked | `numbers_without_gaps`, `payments_short_or_over` |
| every payment on the first method's account | `sal_011_part_cash_part_card` |
| an unknown method falls back to cash | `an_unknown_method` |
| the tax code not checked against the business's (an unknown one taken as exempt) | `an_unknown_tax_code` |
| a purchase code taken on a sale | `a_purchase_code_on_a_sale` |
| a sale of 0.00 taken | `a_zero_sale_is_refused` |
| a quantity of zero or below taken | `lines_a_sale_cannot_take` |
| the document's party the duplicate, not the survivor | `a_merged_customer_is_the_survivor` |
| first_status ignored (posted always) | `the_first_status_from_the_numbering` |
| the sale's document in the root unit, not the location's | `back_orders_on_sells_below_zero`, `sal_001_a_sale_of_two_variants`, `staff_sell_in_their_shop_only` |
| the money entry's failure swallowed (two writes, not one event) | `the_sale_is_one_event` |
| setting codes back to two parts | `a_free_line_in_a_paid_sale`, `a_line_given_twice`, `a_merged_customer_is_the_survivor`, `a_method_with_no_account`, `an_order_discount_bigger_than_the_order`, `an_unknown_customer`, `an_unknown_method`, `an_unknown_tax_code`, `a_purchase_code_on_a_sale`, `a_sale_and_a_receipt_in_opposite_orders`, `a_walk_in_sale_has_no_party`, `a_zero_sale_is_refused`, `back_orders_off_refuses_beyond_on_hand`, `back_orders_on_sells_below_zero`, `ledger_app_cannot_call_record_sale`, `lines_a_sale_cannot_take`, `no_payment_or_no_tax_code`, `numbers_without_gaps`, `paid_by_the_country_s_method`, `payments_short_or_over`, `sal_001_a_sale_of_two_variants`, `sal_002_the_worked_sale`, `sal_009_a_discount_over_the_limit_is_held`, `sal_009_an_order_discount_over_the_limit`, `sal_009_at_the_limit_is_not_held`, `sal_009_the_owner_is_not_held`, `sal_010_an_order_discount_over_three_lines`, `sal_010_nearly_the_whole_order`, `sal_010_the_spread_is_by_value`, `sal_011_part_cash_part_card`, `sold_at_the_average_of_the_moment`, `staff_sell_in_their_shop_only`, `tax_by_document_groups_by_code`, `tax_per_document_inclusive`, `tax_per_line_inclusive_by_line`, `tax_rounding_unset_refuses`, `the_first_status_from_the_numbering`, `the_lines_must_agree`, `the_location_must_be_one`, `the_rate_on_the_sale_s_date`, `the_sale_is_one_event`, `the_same_key_twice`, `the_same_order_twice`, `the_world_s_first_day`, `tql_records_a_sale`, `two_payments_of_one_method`, `two_sales_of_the_last_pair`, `zero_rated_and_exempt` |
| the location's back-order flag ignored | `back_orders_off_refuses_beyond_on_hand`, `two_sales_of_the_last_pair` |
| goods sold at the last receipt's cost, not the average | `sold_at_the_average_of_the_moment` |
| the outside order's reference left out | `the_same_order_twice` |
| the sale lands nowhere (the actor's reach not checked) | `staff_sell_in_their_shop_only` |
| kernel.record_sale granted to the service | `ledger_app_cannot_call_record_sale` |
| the discount rule's bound 20 % -> 25 % | `sal_009_a_discount_over_the_limit_is_held` |
| the discount rule holds at the limit (>= for >) | `sal_009_at_the_limit_is_not_held` |
| the discount rule reads the line discount only | `sal_009_an_order_discount_over_the_limit` |
| the discount rule only warns | `sal_009_a_discount_over_the_limit_is_held`, `sal_009_an_order_discount_over_the_limit` |
| a module command's inputs are no facts of its rules | `a_free_line_in_a_paid_sale`, `a_line_given_twice`, `a_merged_customer_is_the_survivor`, `a_method_with_no_account`, `an_order_discount_bigger_than_the_order`, `an_unknown_customer`, `an_unknown_method`, `an_unknown_tax_code`, `a_purchase_code_on_a_sale`, `a_sale_and_a_receipt_in_opposite_orders`, `a_walk_in_sale_has_no_party`, `a_zero_sale_is_refused`, `back_orders_off_refuses_beyond_on_hand`, `back_orders_on_sells_below_zero`, `expressions::tests::a_missing_optional_input_is_zero_or_empty`, `expressions::tests::a_module_command_s_inputs_are_facts`, `ledger_app_cannot_call_record_sale`, `lines_a_sale_cannot_take`, `no_payment_or_no_tax_code`, `numbers_without_gaps`, `paid_by_the_country_s_method`, `payments_short_or_over`, `sal_001_a_sale_of_two_variants`, `sal_002_the_worked_sale`, `sal_009_a_discount_over_the_limit_is_held`, `sal_009_an_order_discount_over_the_limit`, `sal_009_at_the_limit_is_not_held`, `sal_009_the_owner_is_not_held`, `sal_010_an_order_discount_over_three_lines`, `sal_010_nearly_the_whole_order`, `sal_010_the_spread_is_by_value`, `sal_011_part_cash_part_card`, `sold_at_the_average_of_the_moment`, `staff_sell_in_their_shop_only`, `tax_by_document_groups_by_code`, `tax_per_document_inclusive`, `tax_per_line_inclusive_by_line`, `tax_rounding_unset_refuses`, `the_first_status_from_the_numbering`, `the_lines_must_agree`, `the_location_must_be_one`, `the_rate_on_the_sale_s_date`, `the_sale_is_one_event`, `the_same_key_twice`, `the_same_order_twice`, `the_world_s_first_day`, `tql_records_a_sale`, `two_payments_of_one_method`, `two_sales_of_the_last_pair`, `zero_rated_and_exempt` |
| an input named as a core fact takes its place | `expressions::tests::a_name_clash_keeps_the_core_s_fact` |
| the world's sale payment given as --pay | `a_sale_line_and_payment_read_in_their_long_form`, `a_sale_reads_as_a_tql_call`, `the_world_s_first_day` |
| the world's sale line not in its long form | `a_sale_line_and_payment_read_in_their_long_form`, `a_sale_reads_as_a_tql_call`, `the_world_s_first_day` |
| the world pays by account, not by method | `a_refund_puts_back_its_lines_price_and_tax_and_names_its_sale`, `every_sale_charges_gst_included_line_by_line_at_its_days_rate`, `every_sale_is_paid_in_each_way_somewhere`, `sim_012_an_exchange_to_a_dearer_size_charges_the_difference_in_one_command`, `the_world_s_first_day` |

**Not tested:**
1. **The valuations locked after the number:** no event in 5a takes the `S-` counter and a valuation in the opposite
   order (a receipt takes the `GR-` counter), so the wrong order only queues and never deadlocks. Dropped from the
   series; it becomes testable with 5c's exchange, which takes `R-` and `S-` numbers with valuations.
2. **The call to `sale_lines_agree` removed from `record_sale`:** the check guards `record_sale`'s own figures,
   which always agree, so no sale can show it. The break that empties the check's body is caught by the direct
   test (`the_lines_must_agree`).

**The older scripts whose tests or anchors T5a changed**, each run again:

| Script | Evidence | Caught |
|---|---|---|
| M8 T2a documents (`make_document` replaced by 0064) | `evidence/T5a-rerun-M8-T2a-documents.red.log` | 16 of 16 |
| M5 T6 rules (the facts' code) | `evidence/T5a-rerun-M5-T6-rules.red.log` | 12 of 12 |
| M8 T1b shop-small (the world) | `evidence/T5a-rerun-M8-T1b-shop-small.red.log` | 18 of 18 |
| M8 T4 stock, the world's line (the replay) | `evidence/T5a-rerun-M8-T4-stock-replay.red.log` | 1 of 1 |

T2a's break "source without outside reference accepted" pointed at 0055's `make_document`, which 0064 replaces: it
points at 0064's. Break anchors: 1904, each found on exactly one line.

## Found on the way

1. **A setting's code had at most two parts** (0061); `sales.method.<method>` has three. 0064 widens the check.
2. **A payment line takes its own account's currency,** not the sales account's.
3. **No digest holds the world's inputs:** the answer key's digests are of balances, so the method words change none.
4. **The T4 rule still installs:** `stock-needs-approval` (`adjust_by_staff_is_held`, stock 35 of 35).

## Deviations from section 21

All four were agreed in review; the section is corrected in place.
1. **`kernel.record_sale` is not granted to the service:** the module's owner function calls it, as T4's
   `record_stock`, so no sale is written past the gate (`ledger_app_cannot_call_record_sale`).
2. **The settings are read as of the day the sale is recorded,** and the tax rate as of the sale's own day: an
   imported order with an earlier date takes that day's rate and today's accounts.
3. **The state token reads the location's balances only:** the customers boundary is a setting, read in the
   transaction, and what it holds never changes a sale.
4. **Managers have `group:sales` too:** 21.2.4 says a manager is not held, so a manager sells.

## Open

1. **The lock-order break** comes back with 5c's exchange (above).
