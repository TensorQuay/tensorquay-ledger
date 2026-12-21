# Verification report: M8, T5d: payouts

| | |
|---|---|
| Milestone | M8 |
| Task | T5d: payouts (design `docs/design/m8-shop-track.md`, section 24, corrected in place with the answer to its question) |
| Cases | SAL-012, and section 24.3's tests |
| Date | 21 December 2026 |
| Base | `b403d78` (main, section 24 merged, then the anchor check's fix and task 6a) |
| Verdict | **Done.** Every promise of section 24 has a test that passes, and each test was red first. The break series caught 27 of 27, and the two older breaks re-pointed to the module's 0005 were caught again (T5b 1 of 1, T5c 1 of 1). Section 24's one question (both net checks are refusals) is answered and the section corrected in place. The whole check passes |

## What it is

A platform (a marketplace, a card or wallet provider) keeps the money of the shop's online sales and pays it out
later, less its fees. `payout.record` records one payout from the platform's statement: its rows (charges, refunds,
adjustments, each with its order, amount, fee and net), the day it was paid and what reached the bank. It writes a
`PO-` document in the root unit and one money entry dated the start of `paid_on`: the clearing account the sales'
card payments wait in is credited by the gross, the bank debited by the net, the fees by the fee less the GST
claimed, and the input tax by that GST. The fee's GST is worked out at the rate of `paid_on`, by the fee's tax code on
`paid_on`. The rows are kept and their orders looked up; those not found are listed, never refused. A net that is not
the rows' is refused (SAL-012). A payout id is taken once per source. Managers record payouts; `event.reverse` undoes
one.

## What was changed

- **Migration 0067** (`0067_payouts.sql`): `kernel.record_payout`, in this order:
  1. each row's net, when given, is its amount less its fee, else refused, `payout.line-differs` (the row, the net
     given, the net worked out); amounts in whole cents, naming the row and field.
  2. the payout's net is the rows' net together, else refused, `payout.net-differs` (both and the difference).
     Gross, fee and net all 0.00 is invalid ("moves nothing").
  3. the reference once per source (`payouts`, or `<source>-payouts`; a source over 23 characters is invalid),
     refused `payout.duplicate` with the PO- and its status, before the counter.
  4. the fee's code on `paid_on` (`sales.fee_tax_code`): a purchase code (a sale code is invalid), its rate on
     `paid_on` (`kernel.tax_rate_on`; no rate is invalid), the GST `round(fee × r ÷ (100 + r))` half away from zero.
     A claimable code's GST goes to `tax.input_account`; a blocked one's (`claimable = false`) stays in the fees. No
     code on `paid_on`: no GST, and the answer names the day the setting starts, if it starts later.
  5. the PO- (root unit, total the fee, tax its GST, outside reference the payout id), its one line (`platform fees`,
     quantity 1, the code, rate and GST), and the money entry; a line of 0.00 is left out.
  The accounts are read on the day it is recorded; the currency given must be the clearing account's.
- **The module's migration 0005** (`0005_payouts.sql`): `mod_sales.payout_transaction` (the rows, row level security
  with their document, read-only to the service); `mod_sales.payout`, which refuses a `paid_on` in the future
  (invalid, naming it), calls the kernel, keeps the rows and looks up each order: with a source, a sale or invoice of
  that source by its outside reference, else (and with no source, only) by number; `unmatched` lists those not found.
  `mod_sales.lands` is replaced: a payout lands in the root unit.
- **The sales module** (`lib.rs`): `Call` carries its group; `payout.record` is in the group `payouts`, every other
  command in `sales`. Registry version 5 (`tests/registry_version.rs`: version and digest).
- **The sales pack**: numbering `PO-` (posted, reversed by the kernel); the settings
  `sales.payout_clearing_account`, `sales.payout_account`, `sales.fee_account` (money accounts) and
  `sales.fee_tax_code` (text, settable from a past day); managers granted `group:payouts`.
- **The reference country pack**: the accounts `GST-INPUT`, `FEES`, `PLATFORM-CLEARING`; the purchase code `BL` (GST
  not claimable); the setting `tax.input_account`.
- **Pins**: 67 core migrations (`ledger-kernel` `tests/schema.rs`, `ledgerd` `tests/migrate.rs`, `tests/modules.rs`).
- **Older break scripts re-pointed**: T5b's and T5c's "lands nowhere" breaks now break `mod_sales.lands` in 0005.

## What it must do

| Promise | Tests |
|---|---|
| 24.2.3's figures: the entry, the fee line, the PO-, the rows, the root unit, dated paid_on | `the_payout_s_entries` |
| SAL-012: a net that differs is refused, nothing written, no number taken | `sal_012_a_net_that_differs` |
| a row's net checked, or worked out | `a_row_whose_net_differs`, `a_row_without_its_net` |
| a payout id once per source, refused with its PO- and status | `a_payout_twice`, `a_payout_named_by_its_source`, `two_payouts_at_once` (200 rounds) |
| the fee's GST at paid_on's rate and code | `the_fee_s_gst_at_the_rate_of_paid_on`, `no_fee_code_on_paid_on`, `a_fee_code_set_from_today` |
| a blocked code; codes that are not | `a_blocked_fee_code`, `fee_codes_that_are_not` |
| a negative fee | `a_negative_fee` |
| orders looked up, never required | `an_order_not_found`, `orders_without_a_source` |
| the entry's shape: below zero, money taken back, no fee, nothing | `the_clearing_account_below_zero`, `a_payout_that_takes_money_back`, `a_payout_without_a_fee`, `a_payout_of_nothing`, `a_payout_with_no_transactions` |
| the inputs: the day, the currency, whole cents, the source | `paid_on_in_the_future`, `another_currency`, `more_than_two_places`, `a_source_too_long` |
| the settings | `settings_unset`, `the_accounts_on_the_day_recorded` |
| undone | `a_payout_reversed` |
| who may | `staff_may_not_record_a_payout` |
| one transaction | `a_fault_after_the_kernel_s_part` |
| `tql` (level 2) | `sales_service.rs`: `tql_payout` |
| the rest unchanged | sales (46), invoices (40), refunds (35), stock (35), customers (40), the whole simulator (181) |

## Run it again

```
scripts/verify M8 T5d-payouts green -- scripts/capped cargo test -p ledgerd --test payouts --no-fail-fast
scripts/verify M8 T5d-service green -- scripts/capped cargo test -p ledgerd --test sales_service --no-fail-fast
scripts/verify M8 T5d-sales green -- scripts/capped cargo test -p ledgerd --test sales --no-fail-fast
scripts/verify M8 T5d-invoices green -- scripts/capped cargo test -p ledgerd --test invoices --no-fail-fast
scripts/verify M8 T5d-refunds green -- scripts/capped cargo test -p ledgerd --test refunds --no-fail-fast
scripts/verify M8 T5d-stock green -- scripts/capped cargo test -p ledgerd --test stock --no-fail-fast
scripts/verify M8 T5d-customers green -- scripts/capped cargo test -p ledgerd --test customers --no-fail-fast
scripts/verify M8 T5d-pins green -- scripts/capped cargo test -p ledgerd --test migrate --test modules --no-fail-fast
scripts/verify M8 T5d-registry green -- scripts/capped cargo test -p ledger-mod-sales --no-fail-fast
scripts/verify M8 T5d-schema green -- scripts/capped cargo test -p ledger-kernel --test schema --no-fail-fast
scripts/verify M8 T5d-sim green -- scripts/capped cargo test -p ledger-sim --no-fail-fast
verification/M8/T5d-payouts-mutations.sh
scripts/check
```

Every build and run used `CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0` (no debug information or incremental files,
to keep the build small on a full disk).

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red, payouts | `evidence/T5d-payouts.red.log` | before any code: 29 of 29 fail (the shop's set-up: no `PLATFORM-CLEARING`) |
| Red, service | `evidence/T5d-service.red.log` | with the task's code set aside: `tql_payout` fails (no setting `sales.payout_clearing_account`); the other 5 pass |
| Green, payouts | `evidence/T5d-payouts.green.log` | 29 of 29 |
| Green, service | `evidence/T5d-service.green.log` | 6 of 6 |
| Green, sales (task 5a's) | `evidence/T5d-sales.green.log` | 46 of 46 |
| Green, invoices (task 5b's) | `evidence/T5d-invoices.green.log` | 40 of 40 |
| Green, refunds (task 5c's) | `evidence/T5d-refunds.green.log` | 35 of 35 |
| Green, stock (task 4's) | `evidence/T5d-stock.green.log` | 35 of 35 |
| Green, customers (task 6a's) | `evidence/T5d-customers.green.log` | 40 of 40 |
| Green, the pins | `evidence/T5d-pins.green.log` | 7 of 7 (`migrate`, `modules`: 67 migrations) |
| Green, registry | `evidence/T5d-registry.green.log` | 1 of 1 (the digest of version 5) |
| Green, schema | `evidence/T5d-schema.green.log` | 9 of 9 (67 migrations) |
| Green, the whole simulator | `evidence/T5d-sim.green.log` | 181 of 181 (the country pack grew) |
| The whole check | `evidence/T5d-workspace.green.log` | `scripts/check`, run with `CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0` (no debug information or incremental files, to keep the build small on a full disk): all passed; the test services, format, lint, the fault points, the tests (1510), the modules alone, the crate graph, licences, the guard tests (74), the tool tests (71), break anchors (2043), secrets, the evidence audit |

**The whole check took two runs.** The first failed one test, `mod_004_no_core_function_names_a_module_schema`: a
comment in `kernel.record_payout`'s body named the module's function. The comment was reworded (no break is
anchored on it), `module_seam` passed 15 of 15 alone, and the second run passed everything; the evidence is the
second run.

**The service red run was taken with the task's code set aside** (the two migrations removed, the changed sources
and packs back as on the base, then put back and checked equal to what was staged). Its first two tries are not
evidence: the lean build had no `tql`, then no `ledger-sim` program, so every test, then the two world tests, failed
for that. Both programs were built and the run taken again; the evidence is the third run.

**Tests changed after the red run:**
1. `payouts.rs`: `payout.net-differs` and `payout.line-differs` are asserted as refusals (exit 2), not invalid input,
   with the same facts (the question below), and the helper for invalid input with a rule removed.
2. Formatting (`cargo fmt`) after the series: lines wrapped in `payouts.rs` and `sales_service.rs`, no change to what
   any test does; no break is anchored in either.

## The tests were tested

**T5d's own breaks** (`T5d-payouts-mutations.sh`), `evidence/T5d-payouts-mutations.red.log`: **27 of 27 caught**.
The tests pass again on the restored code. Break anchors: 28, each found on exactly one line (two pack lines carry a
trailing comment, `# a payout` and `# payouts`, so their break has a line of its own).

| Break | Caught by |
|---|---|
| the payout's net check removed (SAL-012) | `sal_012_a_net_that_differs` |
| the rows' net check removed | `a_row_whose_net_differs` |
| a row's net kept as given (not worked out) when absent | 25 tests, `a_blocked_fee_code`, `a_fault_after_the_kernel_s_part`, `a_fee_code_set_from_today` among them |
| the fee's GST at the rate of the day recorded, not paid_on's | `fee_codes_that_are_not`, `the_fee_s_gst_at_the_rate_of_paid_on` |
| the fee's GST rounded down | `a_blocked_fee_code`, `a_negative_fee`, `no_fee_code_on_paid_on`, `the_fee_s_gst_at_the_rate_of_paid_on`, `the_payout_s_entries`, `tql_payout` |
| GST claimed on a blocked code | `a_blocked_fee_code`, `settings_unset` |
| a sale code taken for the fee | `fee_codes_that_are_not` |
| the fee's code read as of the day recorded | `a_fee_code_set_from_today`, `fee_codes_that_are_not`, `no_fee_code_on_paid_on` |
| the answer does not name the day the fee's code starts | `a_fee_code_set_from_today`, `no_fee_code_on_paid_on` |
| the answer does not name the fee's code used | `a_blocked_fee_code`, `no_fee_code_on_paid_on`, `the_payout_s_entries` |
| the clearing account credited by the net | 23 tests, `a_blocked_fee_code`, `a_fault_after_the_kernel_s_part`, `a_fee_code_set_from_today` among them |
| the input-tax line kept at 0.00 (not left out) | `a_blocked_fee_code`, `a_payout_that_takes_money_back`, `a_payout_without_a_fee`, `settings_unset` |
| the entry dated now, not the start of paid_on | `paid_on_in_the_future`, `the_payout_s_entries` |
| the duplicate check removed | `a_payout_twice`, `two_payouts_at_once` |
| the fee line's GST not on the document line | 22 tests, `a_blocked_fee_code`, `a_fault_after_the_kernel_s_part`, `a_negative_fee` among them |
| the PO-'s total the gross, not the fee | 25 tests, `a_blocked_fee_code`, `a_fault_after_the_kernel_s_part`, `a_fee_code_set_from_today` among them |
| the reference kept under payouts whatever the source | `a_payout_named_by_its_source` |
| the source's length not checked | `a_source_too_long` |
| another currency taken | `another_currency` |
| paid_on in the future taken | `paid_on_in_the_future` |
| the rows not written | `a_fault_after_the_kernel_s_part`, `an_order_not_found`, `a_payout_reversed`, `a_row_without_its_net`, `the_payout_s_entries` |
| an order not found refused instead of listed | 24 tests, `a_blocked_fee_code`, `a_fault_after_the_kernel_s_part`, `a_fee_code_set_from_today` among them |
| orders not matched by number | `an_order_not_found`, `orders_without_a_source` |
| orders without a source matched by outside reference | `orders_without_a_source` |
| the payout lands nowhere | `staff_may_not_record_a_payout` |
| staff granted payouts (and not managers) | `staff_may_not_record_a_payout` |
| a payout has no move to reversed | 35 tests, `a_blocked_fee_code`, `a_fault_after_the_kernel_s_part`, `a_fee_code_set_from_today` among them |

A break that many tests catch makes the shared set-up or a common step fail: a row's net as given writes a null
(every row without its net), the clearing account credited by the net leaves the entry unbalanced, the fee line or
the PO-'s total off makes `document.lines-add-up` refuse, an order not found refused hits every payout with an order
the shop never sold (`7777`, `9999`, and `1001` without a source), and a payout with no move to reversed fails at the
pack's install.

**Not tested:** the rows written in a transaction of their own (24.4): plpgsql has no autonomous transactions, and
rows written before the kernel's part are rolled back by any refusal with the rest (`a_fault_after_the_kernel_s_part`
shows the rows and the kernel's part go together). Nor the duplicate check after the counter: the gate takes the
business's write lock before every command that writes (M6, task 3), so no two payouts overlap and no test can see
the order (as tasks 5a to 5c found); `two_payouts_at_once` shows no number is lost.

**The older scripts over code T5d replaces.** `mod_sales.lands` is replaced in the module's 0005, so the two breaks
that break it were re-pointed there and run alone (`ONLY="lands nowhere"`); the rest of those scripts break code T5d
does not touch.

| Script | Re-pointed | Evidence | Caught |
|---|---|---|---|
| M8 T5b invoices | "a payment lands nowhere" to the module's 0005 | `evidence/T5d-rerun-M8-T5b-lands.red.log` | 1 of 1 (`staff_in_their_shop_only`) |
| M8 T5c refunds | "a refund lands nowhere" to the module's 0005 | `evidence/T5d-rerun-M8-T5c-lands.red.log` | 1 of 1 (`a_refund_lands_in_the_sale_s_unit`) |

## Found on the way

1. **Invalid input can't carry a rule.** The gate gives `LG004` (invalid) its message only, no rule or facts, so
   section 24's "invalid, exit 4, naming the rule and the difference" could not be built as written. Asked: both
   checks are refusals, as 23's `refund.payments`, and the section is corrected in place.
2. **There is no business currency column.** "The business's currency" is the clearing account's.
3. **The answer's field names** for the fee's code, which section 24 leaves open: `fee_tax_code` (the code used, or
   null) and `fee_tax_code_from` (the day the setting starts, only when it starts after `paid_on`).

## Deviations from section 24

All are corrected in the section in place.
1. **`payout.net-differs` and `payout.line-differs` are refusals** (exit 2), not invalid input (24.2.1, the 24.3
   table).

## Open

None.
