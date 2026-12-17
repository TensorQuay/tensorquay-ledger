# Verification report: M8, task 1, second part: the world `shop-small` on the shop commands

| | |
|---|---|
| Milestone | M8 Shop track: version 1 |
| Task | T1 of `docs/design/m8-shop-track.md` ("the shop world first"), second part: `shop-small` on the shop commands, with the key's figures. `shop-tiny` untouched. The planted cases SIM-010 to 015 are the next part |
| Design | Section 3.2 (four profiles), section 5.3 (the money entry), section 7.4 (GST in an inclusive price); decision 0016 for the cost |
| Date | 16 December 2026 |
| Verdict | **Passed at level 0.** 9 tests pass; they fail, all 9, with the profile unhooked; 9 of 9 breaks caught. The world is red through the service until the shop commands land (tasks 2 and 4) |

## What was built

- **`shop-small`** (`crates/ledger-sim/src/world/shop_small.rs`), a new profile beside `shop-tiny` and `office-tiny`:
  - one shop (`LOC-BUGIS`, under `SHOP-BUGIS`); 20 styles in ten sizes, 200 variants; prices S$40.00 to S$120.00, GST
    included; a style's usual cost 45 % of its price;
  - `stock.receive` before the doors open: every style on the first day, four pairs a size; later, any style with fewer
    than 25 pairs left, its sizes brought back to four, at the usual cost give or take 10 %;
  - `sale.record`, 28 to 32 a day: one or two lines of one or two pairs, paid by cash, card or PayNow;
  - each sale's money as section 5.3 gives it: the payment +, Sales −, GST output − (9 % included, line by line,
    half away from zero), cost of goods + and Inventory −, at the answer key's own average (task 1a).
- **Its inputs** are the world's reading of the commands until they exist: `--location`, `--supplier`,
  `--line VARIANT:PAIRS:COST` for a receipt, `--line VARIANT:PAIRS:PRICE:TAX_CODE` and `--pay METHOD:AMOUNT` for a sale.
  Tasks 2 and 4 write the commands to take them.
- `ledger-sim world --profile shop-small` and `tql-file` know it; the usage line names it.

Nothing else changes: `shop-tiny` and `office-tiny` are as they were, and no service code is touched.

## What it must do

| What | Test | Result |
|---|---|---|
| 200 variants; 28 to 32 sales on each of 14 days | `the_shop_has_two_hundred_variants_and_sells_about_thirty_times_a_day` | Passed |
| Only shop commands (no journal); the same seed makes the same world, another seed another | `every_command_is_a_shop_command_and_the_same_seed_makes_the_same_world` | Passed |
| Every style, every size, arrives before the first sale | `every_style_arrives_before_the_doors_open_on_the_first_day` | Passed |
| A style that runs low is delivered again | `a_style_that_runs_low_is_delivered_again` | Passed |
| GST at 9 % included, line by line, worked out by the test from the prices in the inputs; Sales and the payment agree | `every_sale_charges_gst_at_nine_percent_included_line_by_line` | Passed |
| Each way of paying is used | `every_sale_is_paid_in_each_way_somewhere` | Passed |
| Each sale's cost of goods is the key's average, replayed by the test from the inputs; some delivery moves an average | `every_sale_costs_its_goods_at_the_keys_own_average` | Passed |
| At every day's end: Inventory + cost of goods = what was received; each variant's pairs on the shelf; Inventory = stock at average cost | `every_days_end_keeps_what_was_received_on_the_shelf_or_in_cost_of_goods` | Passed |
| A sale reads as a `tql` call | `a_sale_reads_as_a_tql_call` | Passed |

**The tests were written alongside the code, not before it.** To show they can fail, they were run once with the
profile unhooked from `setup_of`: 9 of 9 failed ("there is no world called shop-small"). The breaks below show what
each one guards.

A sale from the program (`ledger-sim world --profile shop-small --seed 7 --days 2`, 83 commands):

```text
00021 2026-12-01T10:03:22+08:00 staff sale.record shop-small-7-00021 [LOC-BUGIS quantity STY-02-39 -20000; BND-CUSTOMERS quantity STY-02-39 +20000; CASH money SGD +22000; SALES money SGD -20183; GST-OUTPUT money SGD -1817; COGS money SGD +9206; INVENTORY money SGD -9206] => recorded
```

Checked by hand: two pairs at S$110.00 are S$220.00; 220.00 × 9 ÷ 109 = 18.165, S$18.17; Sales S$201.83; the style was
received at S$46.03 a pair, so cost of goods is S$92.06.

## The breaks

`verification/M8/T1b-shop-small-mutations.sh` breaks one line at a time; each must fail a test. It now refuses to run
if a file it breaks is not known to git (the slip of task 1a).

| Break | Caught by |
|---|---|
| GST added on top of the price, not included | the GST test |
| GST truncated, not rounded | the GST test |
| A sale costed at the style's usual cost, not the key's average | the cost test; the day's end |
| A delivery's cost never varies | the cost test ("no delivery moved an average") |
| A delivery valued at one pair a size | the cost test; the day's end |
| No style delivered again after the first day | the re-delivery test; the cost test |
| Every sale paid in cash | the ways of paying |
| Fewer sales a day | the sales a day |
| One size of each style not delivered on the first day | the first day |

**9 of 9 caught.** The first version of the re-delivery break stopped every delivery, the first day's too, so it
proved less than its name; it was narrowed to the days after the first before the run above.

## The check

`scripts/check`, run by the pre-commit hook of this task's commit: all passed.
