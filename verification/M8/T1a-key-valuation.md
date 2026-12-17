# Verification report: M8, task 1, first part: the answer key's average cost

| | |
|---|---|
| Milestone | M8 Shop track: version 1 |
| Task | T1 of `docs/design/m8-shop-track.md` ("the key's figures"), first part: the cost the answer key gives a sale, before any world uses it |
| Design | Section 4.3 and decision 0016 (`docs/decisions/0016-stock-is-valued-at-average-cost.md`) |
| Cases | STK-001, STK-003, STK-005, STK-019 at level 0, in the key; the same cases at level 2 come with tasks 2b and 4 |
| Date | 16 December 2026 |
| Verdict | **Passed.** 11 tests pass, among them 200 seeds of mixed receipts, sales below zero and restocks; 8 of 8 breaks caught, after one test was made stronger (below) |

## What was built

- **`ledger_sim::valuation::Valuation`** (`crates/ledger-sim/src/valuation.rs`): each variant's quantity on hand and
  value, worked out by the simulator without the service's code, as the answer key must be.
- **`receive(variant, quantity, value)`** adds stock. It returns what goes to cost of goods for units it covers that
  were sold below zero.
- **`sell(variant, quantity)`** returns the sale's cost of goods:
  - fewer units than are on hand: the average for one whole unit (value × `ONE` ÷ on hand, rounded half away from
    zero) times the units;
  - the last units on hand: what is left of the value, so value and quantity reach zero together;
  - units beyond what is on hand: the average just before zero; at zero on hand, the last receipt's cost; below zero,
    the cost the missing units were sold at.
- **The next receipt covers missing units first.** For them, the receipt's share less the cost they were sold at goes
  to cost of goods, and the value is left as if they had been received before the sale.
- **`restock(variant, quantity, cost)`** puts a refunded sale's own cost back. It is not a receipt, so the cost at zero
  stays the last receipt's.
- A sale of a variant never received has no cost and is refused; a movement of nothing is refused.

Nothing else changes: no world uses the valuation yet (the next part of task 1 builds `shop-small` on it), and no
service code is touched.

## What it must do

| Case | Test | Result |
|---|---|---|
| STK-001: 10 at S$20.00, 10 at S$26.00, sell 4: average S$23.00, cost S$92.00, S$368.00 left | `stk_001_the_average_of_two_receipts_costs_a_sale` | Passed |
| STK-003: a refund with restock after a dearer receipt puts back S$46.00, its sale's cost | `stk_003_a_refund_with_restock_puts_back_its_sales_cost` | Passed |
| STK-005: 3 units valued S$10.00 sold one by one: S$3.33, S$3.34 (half away from zero), S$3.33; value and quantity zero together | `stk_005_value_and_quantity_reach_zero_together` | Passed |
| STK-019: nothing on hand, last cost S$20.00, sell 2: S$40.00, value −S$40.00; 10 arrive at S$26.00: S$12.00 to cost of goods, value S$208.00, average S$26.00 | `stk_019_below_zero_the_next_receipt_covers_what_was_sold_at_the_last_cost` | Passed |
| A sale that crosses zero costs the rest at the average just before; a receipt too small covers only what it can | `a_sale_that_crosses_zero_costs_the_rest_at_the_average_just_before` | Passed |
| A restock of a back-ordered sale is covered at its own cost: nothing to cost of goods | `a_restock_of_a_back_ordered_sale_is_covered_at_its_own_cost` | Passed |
| A restock is not a receipt for the cost at zero | `a_restock_is_not_a_receipt_for_the_cost_at_zero` | Passed |
| Nothing received ever has no cost | `nothing_received_ever_has_no_cost` | Passed |
| A movement of nothing is refused, with stock on hand | `a_movement_of_nothing_is_refused` | Passed |
| Variants are kept apart | `variants_are_kept_apart` | Passed |
| 200 seeds of 60 mixed movements, then everything covered and sold: value exactly zero, and cost of goods with its corrections equals what was received | `nothing_is_lost_or_made_over_many_movements` | Passed |

## The breaks

`verification/M8/T1a-key-valuation-mutations.sh` breaks one line at a time; each must fail a test.

| Break | Caught by |
|---|---|
| The average truncated, not rounded half away from zero | STK-005 |
| The last units cost the average, not what is left | the 200 seeds |
| A receipt covers nothing sold below zero | STK-019; the sale that crosses zero |
| A receipt covers all its units, not only the missing ones | STK-019; the sale that crosses zero; the 200 seeds |
| At zero on hand, a cost other than the last receipt's | STK-019; the restock that is not a receipt |
| The first receipt's cost kept for good | the restock that is not a receipt |
| A restock puts back half its sale's cost | STK-003; the back-ordered restock; the 200 seeds |
| A sale of nothing taken | a movement of nothing |

**8 of 8 caught.** The first run caught 7: a sale of nothing was refused in the test only because nothing had ever
been received, so the check of the quantity could be broken unseen. The test now asks with stock on hand.

**A slip in running the breaks, and how it was set right.** The script restores the file with `git checkout`, which
needs the file to be known to git. Its first run was made before the new file was staged: each break was applied and
none was restored, and that file was then staged. It was found at once from the next run's "not there exactly once";
the eight lines were put back by hand and the 11 tests passed on them before the run above. The script itself is
unchanged; a new file is staged before it runs.

## The check

`scripts/check`, run by the pre-commit hook of this task's commit: all passed.
