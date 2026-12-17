# Verification report: M8, task 1, third part: the planted cases of `shop-small` (SIM-010 to 015)

| | |
|---|---|
| Milestone | M8 Shop track: version 1 |
| Task | T1 of `docs/design/m8-shop-track.md`, third part: "the planted cases as expected outcomes (red until their packages land)", and the refunds, the exchange and the count they need |
| Design | Section 3.5 (cases SIM); phase 1's design, section 8, for the limits (refunds by staff: a small limit, else approval; a count posted by the owner needs none) |
| Cases | SIM-010 to SIM-015 at level 0, in the world and its key. At level 2 they pass when the shop commands land (tasks 2 to 5) |
| Date | 16 December 2026 |
| Verdict | **Passed at level 0.** 17 tests pass (9 before, 8 new or widened); with the planted cases and refunds switched off, 10 fail; 18 of 18 breaks caught, after one break that changes nothing in this world was replaced |

## What was built

In `crates/ledger-sim/src/world/shop_small.rs`, on the world of the second part:

- **Refunds** (`refund.record`): from the second day, one a day, a one-pair line of an earlier day's sale, put back on
  the shelf at the cost its sale took (`--of`, `--line`, `--restock true`, `--pay`).
- **The six planted cases**, each on the first day it can happen from its own, and each listed in the manifest:

| Case | Planted | Outcome the key gives |
|---|---|---|
| SIM-011 | Yesterday's sale entered today (`--effective-at` the day before), from day 2 | Held, `sale-back-dated`; nothing changes |
| SIM-010 | The last pair of a variant sold at two tills at the same moment, from day 3 | The first recorded; the second refused, `account.no-negative` |
| SIM-012 | A size 43 of an earlier sale exchanged for the 44, S$5.00 dearer (`exchange.record --of --return --line --pay`), from day 4 | Recorded, one command: the old pair back at its sale's cost, the new one out at the average, the difference paid |
| SIM-015 | The owner sets SR to 10 % from day 8 (`raterow.set`), on day 5; a made-up rate, to test the date | Recorded; sales before day 8 at 9 %, from it at 10 % |
| SIM-013 | A whole earlier sale over S$150.00 refunded by staff, from day 6 | Held, `refund-limit`; nothing changes |
| SIM-014 | A count (`stockcount.open`, `.record`, `.post`) that finds one pair fewer than the books, posted by the owner, from day 7 | Recorded: the pair to stock losses at the average of the moment |

- **References to earlier commands.** A refund and an exchange name their sale (`of`), a count's lines and post name
  the count (`count`), by place in the script (`@<index>`), which the world turns into that command's key as it does
  for a hold (M6, task 7). `crates/ledger-sim/src/world.rs` now does this for all three inputs.
- **The sizes 44 and 45 cost S$5.00 more**, so that an exchange to the next size up is dearer.
- **The GST table** `gst_rate` (SR 9 % from the first day) is in the world's setup; the rule codes, the table and the
  staff's limit are the world's reading until the packages land.

## What it must do

| What | Test | Result |
|---|---|---|
| The six cases are planted on seeds 1 to 6, with the outcomes above, and listed in the manifest | `the_six_planted_cases_are_in_the_manifest_with_their_outcomes` | Passed |
| SIM-010: the two sales at the same moment, one pair of the same variant | `sim_010_the_last_pair_sold_twice_at_the_same_moment` | Passed |
| SIM-011: dated before its own day; held | `sim_011_a_back_dated_sale_is_held_with_its_date` | Passed |
| SIM-012: same style, larger size, dearer; the difference paid; old pair in, new pair out; GST the new less the old | `sim_012_an_exchange_to_a_dearer_size_charges_the_difference_in_one_command` | Passed |
| SIM-013: over S$150.00, the whole sale, held | `sim_013_a_refund_over_the_limit_is_held` | Passed |
| SIM-014: opened, recorded and posted under one count; one pair out to `BND-ADJUST`, at the average (the walk) | `sim_014_a_count_that_finds_a_pair_missing_posts_it_at_the_average` | Passed |
| SIM-015: announced ahead; 10 % from day 8; sales on both sides; no change in a world too short to reach it | `sim_015_a_change_of_the_gst_rate_takes_effect_on_its_date` | Passed |
| A refund names its sale, puts back its lines' price and their GST, and the pair on the shelf | `a_refund_puts_back_its_lines_price_and_tax_and_names_its_sale` | Passed |
| Every sale's GST at its own day's rate, read from the world's own `raterow.set` (seeds 7 and 8) | `every_sale_charges_gst_included_line_by_line_at_its_days_rate` | Passed |
| Every recorded command's cost of goods (sales, refunds, the exchange, the count) is the test's own average (seeds 7 to 9) | `every_recorded_command_costs_its_goods_at_the_keys_own_average` | Passed |
| At every day's end, Inventory + cost of goods + stock losses = what was received; pairs and value as the test's walk; held and refused commands change nothing | `every_days_end_keeps_what_was_received_on_the_shelf_or_in_cost_of_goods` | Passed |

The tests read the world as a checker would: prices, pairs, costs and the rate from the commands' inputs, and the
cost of every recorded command from their own walk of the stock with `ledger_sim::valuation`.

**The tests were written after the code, in the same step.** To show they can fail, the planted cases and the
refunds were switched off once: 10 of 17 failed (every new test, the shop's command list, and the GST test, whose
rate comes from the world's own `raterow.set`); the 7 that still passed test the shop without them.

**One assertion was taken out before the commit.** SIM-010's test also compared a day's end with the walk in a way
that could never fail. That it was the last pair is shown by the key, which refuses the second sale as below zero:
the manifest test checks that refusal.

From the program (`ledger-sim world --profile shop-small --seed 7 --days 14`, 501 commands):

```text
# planted cases of shop-small, seed 7, 14 days: 6
PLANT-0001 | command 00063 | 2026-12-02 | a back-dated sale | held: sale-back-dated
PLANT-0002 | command 00098 | 2026-12-03 | the last pair sold twice | refused: account.no-negative
PLANT-0003 | command 00133 | 2026-12-04 | an exchange to a dearer size | recorded
PLANT-0004 | command 00165 | 2026-12-05 | a change of the GST rate | recorded
PLANT-0005 | command 00197 | 2026-12-06 | a refund over the limit | held: refund-limit
PLANT-0006 | command 00236 | 2026-12-07 | a count that finds a pair missing | recorded
```

As `tql` lines (`ledger-sim tql-file`):

```text
exchange record --of shop-small-7-00070 --return STY-13-43:1 --line STY-13-44:1:75.00:SR --pay CARD-CLEARING:5.00 --key shop-small-7-00133
raterow set --table gst_rate --keys tax_code:SR --values rate:10 --valid-from 2026-12-08 --key shop-small-7-00165
stockcount open --location LOC-BUGIS --key shop-small-7-00234
stockcount record --count shop-small-7-00234 --line STY-04-45:1 --key shop-small-7-00235
stockcount post --count shop-small-7-00234 --key shop-small-7-00236
```

Checked by hand: the exchange returns a S$70.00 pair (GST put back 70.00 × 9 ÷ 109 = S$5.78, the key's +578) for one at
S$75.00, so S$5.00 is paid. The held refund is two pairs at S$115.00, S$230.00, over the S$150.00 limit.

## The breaks

`verification/M8/T1b-shop-small-mutations.sh`, extended from the second part's 9 to 18 breaks:

| Break | Caught by |
|---|---|
| The nine of the second part (GST, costs, deliveries, ways of paying, sales a day) | as before, and more tests now |
| A refund puts its pair back at today's average, not its sale's cost | the walk; the day's end; SIM-014's walk |
| SIM-010: the first of the two sales a second earlier | SIM-010 |
| SIM-011: the back-dated sale dated its own day | SIM-011 |
| SIM-012: the larger sizes not dearer | SIM-012 |
| SIM-012: the exchanged pair back at twice its sale's cost | the walk; the day's end; SIM-014's walk |
| SIM-013: a refund under the limit taken for one over it | SIM-013 |
| SIM-014: the count finds two pairs missing | SIM-014; the walk; the day's end |
| SIM-015: the change announced on its own day | SIM-015 |
| SIM-015: the new rate never applied | the GST test; SIM-015 |

**18 of 18 caught.** The first run caught 17. The break it missed put the exchanged pair back at today's average
instead of its sale's cost; in this world that changes nothing, because the exchange comes on day 4, before any style
is delivered again, so today's average is still the cost the sale took. It was replaced by a break that does change
the stock (twice the sale's cost), and the script says why.

## The check

`scripts/check`, run by the pre-commit hook of this task's commit: all passed.
