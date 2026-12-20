# Verification report: M8, T5b: invoices, payments and quotes

| | |
|---|---|
| Milestone | M8 |
| Task | T5b: invoices, payments and quotes (design `docs/design/m8-shop-track.md`, section 22, corrected in place with the answers to its questions) |
| Cases | SAL-007, SAL-013, SGP-003, and section 22.3's tests, with the ones the questions asked for |
| Date | 20 December 2026 |
| Base | `fcc26de` (main, section 22 merged) |
| Verdict | **Done.** Every promise of section 22 has a test that passes, and each test was red first. The break series caught 32 of 33. The one it missed cannot be seen today and was dropped (under "Not tested"). Task 5a's 39 breaks, re-anchored, all caught again, and so did the four older scripts over code T5b changes. The whole check passes |

## What it is

A business invoices a customer, takes the payments as they come, and quotes before either. `invoice.issue` writes
the invoice with what is owed on the receivable account under the customer's name. `payment.record` takes money
against an open invoice and moves it to part paid or paid. `payment.reverse` undoes a payment and moves the invoice
back. `invoice.void` cancels an invoice that has nothing paid, by writing its entries opposite. `quote.create` offers
prices with no entry, and `quote.accept` makes the quote a sale or an invoice, at the quote's prices and the tax of the
day it is accepted. Invoices and quotes may be priced before tax; a sale stays inclusive.

## What was changed

- **Migration 0065** (`0065_invoices.sql`):
  - `kernel.sale_lines`: task 5a's line arithmetic factored out of `record_sale`, with prices before tax as well as
    inclusive (tax = net x rate / 100, the line's total = net + tax; per document, the tax per code on the summed lines,
    spread back). `record_sale` calls it. A sale stays inclusive unless `quote.accept` says otherwise.
  - `kernel.record_invoice`: needs a party, refuses a redacted one (`invoice.party-redacted`) and an invoice of 0.00
    (`invoice.zero`), and writes the same quantity entry as a sale. Its money entry has the receivable line, carrying
    the party, in place of the payments.
  - `kernel.record_payment`: a step 0 before the `P-` counter locks the invoice's row and reads what is owed under the
    lock. It refuses `payment.invoice-not-open` and `payment.over`, writes the `P-` document linked `payment_for`, and
    moves the invoice to `part_paid` or `paid`.
  - `kernel.reverse_entries`: the reversal step factored out of `reverse_event`. `reverse_event` now refuses a
    document that others link to (`event.reverse-linked`) and a type with no move to `reversed`
    (`event.reverse-by-command`).
  - `kernel.reverse_payment` and `kernel.void_invoice`: each writes the entries opposite, then moves the documents.
    The void refuses an invoice with anything paid (`invoice.void-paid`).
  - `kernel.record_quote`: the document and its lines, with no entry.
  - `kernel.sale_lines_agree`: reused for the invoice, with "paid or owed" in its words.
- **The module** (`crates/ledger-mod-sales`), version `3`:
  - Migration `0003_invoices.sql`: the tables `mod_sales.invoice` (due day, prices before tax or not) and
    `mod_sales.quote` (last day, prices before tax or not); the owner's functions for the six commands; where each
    lands (the location's unit, else the unit of the invoice or payment it names, else the root).
  - The due day is worked out here: given, or the day plus `sales.invoice_terms_days`.
  - The six commands with their inputs; the registry digest.
- **Packs:**
  - `sales-1.0`, filled in place: the numberings `I-`, `P-` and `Q-` with their moves; the link kinds `payment_for`
    and `from_quote`; the settings `sales.receivable_account` and `sales.invoice_terms_days`; the rules
    `invoice-discount-limit` and `quote-discount-limit`.
  - `ref-sales-country-1.0`: the account `RECEIVABLE` and the setting `tax.registration_no`.
  - A new pack, `ref-sales-templates-1.0`: the invoice template, which requires `sales` 1.x.
- **`document.render`** (the gate): a trade document gives `customer` (the party's name on the document's day, a
  personal read, logged), `customer_code`, `customer_uen` (the party's field) and `business_gst_no` (the setting).
- **Pins:** the kernel's migration list and version (65), `ledgerd`'s `migrate.rs` and `modules.rs`.
- **Older break scripts re-pointed** to 0065, where it replaces a function they break (below).
- **Design section 22, corrected in place:** the answers to questions 1 to 7, and 22.2.4's note on the business's
  write lock.

## What it must do

Each promise of section 22 and its test (`crates/ledgerd/tests/invoices.rs` unless named):

| Promise | Tests |
|---|---|
| paid in two, or at once (SAL-007) | `sal_007_paid_in_two`, `sal_007_paid_at_once_skips_part_paid` |
| a paid invoice is not voided (SAL-013); a void writes the invoice opposite, at its own rounding | `sal_013_a_paid_invoice_is_not_voided`, `a_void_reverses_exactly`, `a_void_keeps_its_own_rounding`, `a_void_after_the_payment_is_undone` |
| what a payment may take; two at once | `a_payment_over_what_is_owed`, `a_payment_of_a_paid_invoice`, `payments_that_are_not`, `two_payments_at_once`, `a_payment_and_a_void_at_once` (200 rounds each) |
| a payment undone | `a_payment_reversed` |
| `event.reverse`'s two refusals, a sale unchanged | `event_reverse_of_a_linked_document`, `event_reverse_of_an_invoice`, `event_reverse_of_a_sale_unchanged` |
| prices before tax (SGP-003), per line and per document | `sgp_003_before_tax_by_line_and_by_document`, `prices_include_tax_by_default`, `before_tax_with_an_order_discount`, `before_tax_zero_rated_and_exempt`, `a_sale_stays_inclusive` |
| the party | `an_invoice_needs_a_party`, `an_invoice_to_a_redacted_party`, `a_payment_after_the_party_is_redacted`, `an_invoice_to_a_merged_party` |
| the due day | `due_on_kept_or_none`, `due_on_from_the_terms`, `due_on_before_the_day` |
| stock, reach, the discount rules | `an_invoice_moves_stock_like_a_sale`, `staff_in_their_shop_only`, `the_discount_limit_on_an_invoice_and_a_quote` |
| quotes | `a_quote_writes_no_entry`, `a_quote_accepted_as_a_sale`, `a_quote_accepted_as_an_invoice`, `an_invoice_from_a_quote_needs_a_party`, `a_quote_s_prices_hold_its_tax_moves`, `a_quote_after_valid_until`, `a_quote_accepted_twice`, `quotes_that_are_not`, `a_quote_before_tax_accepted_as_a_sale` |
| the invoice drawn | `an_invoice_drawn_names_its_customer` |
| `record_sale` unchanged | `sales.rs` (46), task 5a's breaks again (below) |
| `tql` (level 2) | `sales_service.rs`: `tql_invoice_and_payment` |

## Run it again

```
scripts/verify M8 T5b-invoices green -- scripts/capped cargo test -p ledgerd --test invoices --no-fail-fast
scripts/verify M8 T5b-invoices-service green -- scripts/capped cargo test -p ledgerd --test sales_service --no-fail-fast
scripts/verify M8 T5b-sales green -- scripts/capped cargo test -p ledgerd --test sales --no-fail-fast
scripts/verify M8 T5b-stock green -- scripts/capped cargo test -p ledgerd --test stock --no-fail-fast
scripts/verify M8 T5b-registry green -- scripts/capped cargo test -p ledger-mod-sales --no-fail-fast
verification/M8/T5b-invoices-mutations.sh
scripts/check
```

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red, invoices | `evidence/T5b-invoices.red.log` | before any code: 38 of 38 fail, at the set-up (the pack's numberings and settings are not there) |
| Red, service | `evidence/T5b-invoices-service.red.log` | `tql_invoice_and_payment` fails: no such command |
| Red, the questions' tests | `evidence/T5b-invoices-answers.red.log` | after the answers, with two tests added (40): 40 of 40 fail |
| Green, invoices | `evidence/T5b-invoices.green.log` | 40 of 40 |
| Green, service | `evidence/T5b-invoices-service.green.log` | 3 of 3 |
| Green, sales (task 5a's, unchanged) | `evidence/T5b-sales.green.log` | 46 of 46 |
| Green, stock (task 4's) | `evidence/T5b-stock.green.log` | 35 of 35 |
| Green, registry | `evidence/T5b-registry.green.log` | 1 of 1 (the digest of version 3) |
| The whole check | `evidence/T5b-workspace.green.log` | `scripts/check`: all passed; the tests, lint, format, the modules alone, the guard tests (74), the tool tests (68), break anchors (1936), the evidence audit |

**The whole check took two runs.** The first failed at lint: a helper in `invoices.rs` that no test called. It was
removed, which changes no test, and the second run passed everything.

Every red was red for the missing code. The invoices tests could get no further than the set-up, since the pack
fills in the numberings the tests start from.

**Tests changed after the red run:**
1. `prices_include_tax_by_default` expected 33 cents of tax; the right figure is 96 (three lines of 3.84 at 9 %, 32
   each, inclusive). The test was wrong, not the code.
2. `a_payment_and_a_void_at_once` receives one more pair when the payment wins, so the void that follows has stock to
   put back.

## The tests were tested

**T5b's own breaks** (`T5b-invoices-mutations.sh`), `evidence/T5b-invoices-mutations.red.log`: **32 of 33 caught**.
The tests pass again on the restored code. The one missed ("what is owed read without the invoice's row lock") was
dropped, not fixed or re-anchored, so the series was not run again: see "Not tested".

| Break | Caught by |
|---|---|
| the over-payment check removed | `a_payment_over_what_is_owed`, `two_payments_at_once` |
| a payment of a paid invoice taken | `a_payment_and_a_void_at_once`, `a_payment_of_a_paid_invoice`, `a_void_reverses_exactly` |
| the invoice not moved when paid | `a_payment_and_a_void_at_once`, `a_payment_of_a_paid_invoice`, `a_payment_reversed`, `sal_007_paid_at_once_skips_part_paid`, `sal_007_paid_in_two`, `sal_013_a_paid_invoice_is_not_voided`, `two_payments_at_once` |
| paid when anything is paid (part paid skipped) | `a_payment_over_what_is_owed`, `a_payment_reversed`, `sal_007_paid_in_two`, `sal_013_a_paid_invoice_is_not_voided`, `tql_invoice_and_payment`, `two_payments_at_once` |
| what is owed counts reversed payments | `a_payment_reversed`, `a_void_after_the_payment_is_undone` |
| the payment_for link not written | `a_payment_and_a_void_at_once`, `a_payment_over_what_is_owed`, `a_payment_reversed`, `a_void_after_the_payment_is_undone`, `event_reverse_of_a_linked_document`, `sal_007_paid_in_two`, `sal_013_a_paid_invoice_is_not_voided`, `tql_invoice_and_payment`, `two_payments_at_once` |
| the invoice not moved back when a payment is reversed | `a_payment_reversed`, `a_void_after_the_payment_is_undone` |
| a void allowed with a payment | `a_payment_and_a_void_at_once`, `sal_013_a_paid_invoice_is_not_voided`, `tql_invoice_and_payment` |
| a void that works the tax out again with today's rounding | `a_payment_and_a_void_at_once`, `a_void_after_the_payment_is_undone`, `a_void_keeps_its_own_rounding`, `a_void_reverses_exactly`, `staff_in_their_shop_only` |
| event.reverse's link check removed | `event_reverse_of_a_linked_document` |
| event.reverse's check of a type with no move to reversed removed | `event_reverse_of_an_invoice` |
| prices before tax worked out as inclusive (per line) | `a_quote_before_tax_accepted_as_a_sale`, `a_quote_s_prices_hold_its_tax_moves`, `before_tax_with_an_order_discount`, `sgp_003_before_tax_by_line_and_by_document` |
| prices before tax worked out as inclusive (per document) | `a_void_keeps_its_own_rounding`, `sgp_003_before_tax_by_line_and_by_document` |
| a line's total before tax kept without its tax | `a_quote_before_tax_accepted_as_a_sale`, `a_quote_s_prices_hold_its_tax_moves`, `a_void_keeps_its_own_rounding`, `before_tax_with_an_order_discount`, `sgp_003_before_tax_by_line_and_by_document` |
| the per-document tax before tax not spread back | `a_void_keeps_its_own_rounding`, `sgp_003_before_tax_by_line_and_by_document` |
| prices_include_tax ignored (always inclusive) | `a_quote_before_tax_accepted_as_a_sale`, `a_quote_s_prices_hold_its_tax_moves`, `a_void_keeps_its_own_rounding`, `before_tax_with_an_order_discount`, `sgp_003_before_tax_by_line_and_by_document` |
| a redacted party taken for a new invoice | `an_invoice_to_a_redacted_party` |
| what is owed written without the party | `an_invoice_to_a_merged_party`, `a_payment_after_the_party_is_redacted`, `a_payment_and_a_void_at_once`, `a_payment_of_a_paid_invoice`, `a_payment_over_what_is_owed`, `a_payment_reversed`, `a_quote_accepted_as_an_invoice`, `a_void_after_the_payment_is_undone`, `a_void_keeps_its_own_rounding`, `event_reverse_of_a_linked_document`, `sal_007_paid_at_once_skips_part_paid`, `sal_007_paid_in_two`, `sal_013_a_paid_invoice_is_not_voided`, `sgp_003_before_tax_by_line_and_by_document`, `staff_in_their_shop_only`, `tql_invoice_and_payment`, `two_payments_at_once` |
| a due day before the invoice's day taken | `due_on_before_the_day` |
| the terms ignored | `due_on_from_the_terms` |
| a quote's last day in the past taken | `quotes_that_are_not` |
| an expired quote accepted | `a_quote_after_valid_until` |
| a quote not moved when accepted (accepted twice) | `a_quote_accepted_as_an_invoice`, `a_quote_accepted_as_a_sale`, `a_quote_accepted_twice`, `a_quote_before_tax_accepted_as_a_sale` |
| the from_quote link left out | `a_quote_accepted_as_an_invoice`, `a_quote_accepted_as_a_sale`, `a_quote_accepted_twice` |
| the quote's prices taken as including tax on acceptance | `a_quote_before_tax_accepted_as_a_sale` |
| the quote's tax taken from its own day | `a_quote_s_prices_hold_its_tax_moves` |
| a payment lands nowhere (its invoice's unit not checked) | `staff_in_their_shop_only` |
| the discount rule only warns on an invoice | `the_discount_limit_on_an_invoice_and_a_quote` |
| the discount rule only warns on a quote | `the_discount_limit_on_an_invoice_and_a_quote` |
| the template's customer left out | `an_invoice_drawn_names_its_customer` |
| the template's customer UEN from no field | `an_invoice_drawn_names_its_customer` |
| the template's GST number from no setting | `an_invoice_drawn_names_its_customer` |

**Not tested:**
1. **What is owed read without the invoice's row lock** (missed in the series, then dropped). The gate takes the
   business's write lock (M6, task 3) before every command that writes, so two payments of one business never
   overlap. `two_payments_at_once` passes either way. The row lock keeps 22.2.4 true if that lock is ever narrowed (per
   unit, per document type), and 22.2.4 now says so.
2. **The quote's prices taken from today:** there is no price list to take them from. A quote's prices are its own
   lines, and `quote.accept` reads them from the quote's document. What can change is the tax, and the breaks "the
   quote's tax taken from its own day" and "the quote's prices taken as including tax" are caught.
3. **The invoice's row locked after the counter** (22.4): the same as item 1. The business's write lock already
   orders every write.
4. **A second receivable line:** `record_payment` finds the receivable as the invoice's one money line with a party.
   The kernel writes only one, so no break can show a second.

**Task 5a's breaks, re-anchored to 0065** (`record_sale`, its arithmetic now in `sale_lines`):
`evidence/T5b-rerun-M8-T5a-sale.red.log`, **39 of 39 caught**. 18 breaks moved to 0065. The four rule breaks' anchors
now carry the line's trailing comment (`# a sale`), since the invoice and quote rules have the same lines.

**The older scripts whose anchors T5b moved** (each function they break is replaced by 0065), each run again:

| Script | Evidence | Caught |
|---|---|---|
| M8 T2b valuation (`reverse_event`'s reversal, now `reverse_entries`) | `evidence/T5b-rerun-M8-T2b-valuation.red.log` | 17 of 17 |
| M2 T6 history (`reverse_event`, 5 breaks) | `evidence/T5b-rerun-M2-T6-history.red.log` | 11 of 11 |
| M2 T9 property (a reversal's lines, reversed twice) | `evidence/T5b-rerun-M2-T9-property.red.log` | 8 of 8 |
| M7 T5d dated postings (the reversal's day) | `evidence/T5b-rerun-M7-T5d-dated-postings.red.log` | 7 of 7 |

Break anchors: 1936, each found on exactly one line.

## Found on the way

1. **`ledger_app` cannot read a party's name or custom values directly:** `document.render` reads them through
   `kernel.party_version_seen` and `kernel.record_custom_seen`, like the other personal reads, and logs the read.
2. **A template pack must require the pack whose document type it draws:** without `requires = sales 1.x` the
   install refuses the invoice template.
3. **The gate checks reach before the rules:** a quote with no location would land in the root unit, and staff would
   be forbidden before the discount rule could hold them (question 6).
4. **Rules with the same lines in one pack** cannot each be broken on their own line, so each rule's lines end with a
   comment naming its command.

## Deviations from section 22

All are corrected in the section in place.
1. **A quote's last day and tax basis live in `mod_sales.quote`** (question 1), beside `mod_sales.invoice`.
2. **A quote priced before tax may be accepted as a sale** (question 2): `quote.accept` passes `prices_include_tax`
   to `record_sale`. `sale.record` has no such input, so a sale at the till stays inclusive.
3. **The template's `due_on` and `prices_include_tax` go to task 7b** (question 3), with a hook in the seam for a
   module to add facts to a render. 5b gives `customer`, `customer_uen` and `business_gst_no`.
4. **The due day is worked out in the module** (question 4), before the kernel's call.
5. **`sale_lines_agree` is reused** (question 5), with the receivable in place of the payments.
6. **`quote.create` takes an optional `location`** (question 6). The quote lands in its unit, or in the root without
   one.
7. **An invoice of 0.00 is refused,** `invoice.zero` (question 7). A quote of 0.00 is taken.
8. **`customer` is a personal read:** `document.render` logs it, and the render's trade query also gives
   `customer_code`.

## Open

1. **The template's `due_on` and `prices_include_tax`:** task 7b, with the seam hook.
