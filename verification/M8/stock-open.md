# Verification report: M8: the stock of the first day comes in with its cost, and goods without one are sold

| | |
|---|---|
| Milestone | M8 |
| Task | `stock.open` (design `docs/design/m8-shop-track.md`, section 27.2, point 6; IMP-020), and goods that stand without a cost |
| Cases | The tests below |
| Date | 23 December 2026 |
| Base | `5b04a65` (main, the set-up and the packs fit together) |
| Verdict | **Done.** Each fault was shown first on the sources before the change. Every break was caught: 22 new, 31 older. The whole check passes. What is still open is under "Not done" |

## What was wrong

1. **A shop could not bring in the stock it already owns with its cost.** There was no command for it.
2. **Goods counted onto a shelf before the business valued its stock could not be sold.** The sale was answered "the record could
   not be read or written": the kernel's table takes no money line of 0, and the cost of such goods is 0.
3. **A receipt beside such goods spread its cost over all of them, for good:** ten at 26.00 beside ten without a cost made an
   average of 13.00.
4. **A sale of goods that do have a cost was stopped the same way when their cost rounds to 0:** 0.4 g of what costs a cent a gram.

## What was changed

- **`stock.open`** brings goods in once for each variant at each location, with their cost, on the day given, against the
  opening balance account. Goods that are there without a cost are given theirs by the same command, and nothing moves.
- **`kernel.write_entry` is replaced (migration 0076), with three things for goods worth nothing:** a line that values goods may
  be 0; the other side of such a line is left out; an entry may be that one line. No other money line may be 0. The check of the
  table says the same.
- **A sale without a cost is recorded, and said:** a warning in its answer, a task for the variant seconds later, and a task
  each night that lists what still stands without one. The new read `stock.uncosted` shows them. `stock.open` closes the tasks
  and says how much cost of goods is missing.
- **Refused in words, with the way out:** a receipt beside goods without a cost (`stock.no-cost-yet`); a refund that would bring
  back at nothing what was sold at nothing, among goods that have a cost since (`refund.restock-no-cost`); the reversal of an
  opening that gave goods a cost where they stood (`stock.open-not-reversed`).

## What a business may notice

- A sale that failed for goods without a cost goes through, with a warning.
- A receipt of such goods, which was taken, is refused until they have a cost.
- **An opening dated before sales that stand already.** Tried: ten there on the first day, three sold at no cost, seven opened at
  26.00, dated on the first day. The report of stock on hand is right on every day (10, 7, and 6 after one more sale). The
  value of the stock is 182.00 on the first day, where 260.00 stood there, and cost of goods lacks the same 78.00. The operator
  notes give the journal.

## What it must do

| Promise | Tests (`shop_from_nothing`, where no other file is named) |
|---|---|
| goods come in once, with their cost, on their day; staff open nothing | `opening_stock_comes_in_once_with_its_cost`, `what_opening_stock_refuses` (`stock`) |
| goods that are there get theirs, at every shelf at once | `goods_counted_before_the_packs_get_their_cost` |
| a wrong opening cost can be put right | `a_wrong_opening_cost_is_put_right` |
| goods without a cost are sold, and take none beside them | `goods_without_a_cost_are_sold_and_take_none_beside_them` |
| what moves at no cost can be taken back: a sale, a refund, an invoice, a move, a loss, an exchange, a count; the books and the shelf as before, and `reconcile` finds no difference | `what_moves_at_no_cost_can_be_taken_back` |
| the shop is asked for the cost, once, and told what is missing | `goods_without_a_cost_are_asked_for_and_then_given_one` |
| a cost that rounds to nothing stops no sale | `a_cost_that_rounds_to_nothing_stops_no_sale` |

## Run it again

```
scripts/capped cargo build -p tql -p ledgerd     # the tests run the tql that is built
scripts/capped cargo test -p ledgerd --test stock --test shop_from_nothing
verification/M8/stock-open-mutations.sh          # exits 1 when every break is caught
scripts/check
```

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/stock-open.red.log` | on main's sources, without the two migrations: 8 tests fail; the sale and the receipt each as described above |
| Green | `evidence/stock-open.green.log` | 794 tests: stock, the shop from nothing, sales, refunds, invoices, purchases, exports, jobs, the reach, the modules and their migrations, and every test of the gate, the kernel and both modules |
| Breaks | `evidence/stock-open-mutations.red.log` | 22 of 22 caught; the tests pass again after them |
| Older breaks on `write_entry`, whose text moved | `evidence/stock-open-older-1.red.log`, `stock-open-older-2.red.log`, `stock-open-older-3.red.log` | 13, 11 and 7, in eleven scripts, run alone by `ONLY` and some on fewer tests by `TESTS`, all caught |
| The whole check | `evidence/stock-open-workspace.green.log` | `check: all passed`, on main: 1,648 tests pass, none fails, 1 is ignored; 2,245 break anchors, each on one line |

## Not done

- **A sale of goods that never came in at all,** where a location may go below zero, is refused as before: "has no cost yet: none
  was ever received".
- **A command that corrects a cost** given wrongly, once some of the goods are sold.
- **A sale has no template to draw it by,** so a line of 0 is not seen on paper yet; the accountant's file takes it.
- The known issues lose the line on goods without a cost, and gain one on a profile after a removed pack, whose fix is next.
