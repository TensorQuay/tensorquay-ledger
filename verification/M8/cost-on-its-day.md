# Verification report: M8: what was sold before its delivery was entered

| | |
|---|---|
| Milestone | M8 |
| Task | what a delivery settles stands on the day the goods were sold |
| Cases | STK-038 |
| Date | 28 December 2026 |
| Base | ``01bcdbc`` (main) |
| Verdict | **Done.** Red first on main's sources, every break caught, the shop's whole life runs, the whole check passes |

## What was wrong

A shop that may sell beyond what its books have sells at the cost known then, and the delivery settles the difference. It did so on its own day. Ten came on 31 January at 20.00 and were entered on 2 February; four had been sold on 1 February at 26.00, below zero:

| | Before | Now |
|---|---|---|
| Goods the delivery adds, 31 January | 224.00 | **200.00** |
| Cost of goods, January | -24.00 | **0.00** |
| Cost of goods, 1 February: the four at 104.00, and | 0.00 | **-24.00** |

The four cost 80.00 either way: only the day was wrong, and so January's result.

## What it does now

- **The delivery's entry has its whole value,** on its day. What was sold on that day or before is settled in it, as until now.
- **What was sold later** is settled on the day it was sold, at that day's last sale of the goods: an entry of the delivery's event. The first that went without are covered first; the next delivery goes on where this one ends.
- **The sum is what it was,** to the cent.
- **What was undone, or given back and put on the shelf,** is not settled: the sale before it is.
- **That entry has no paper:** a paper's money entries are read as one each, so the tax of the delivery would count twice in a GST return. It stands in the delivery's shop, and goes back with it when the delivery is undone.
- **The answer names the day,** or how many days, from which to which.
- **It is a difference, seldom a whole cost:** goods that never came in can't be sold below zero, as they have no cost. Only goods counted onto a shelf before stock had a cost are sold at nothing.

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/cost-on-its-day.red.log` | 6 fail on main's sources |
| Green | `evidence/cost-on-its-day.green.log` | 416 pass, none fails |
| Breaks | `evidence/cost-on-its-day-breaks-*.red.log` | 12 of 12 caught |
| Older breaks | `evidence/cost-on-its-day-older-*.red.log` | those aimed anew, as their text moved: 73 of 73 caught |
| A shop's whole life | `evidence/cost-on-its-day-walk.green.log` | every step holds |
| The whole check | `evidence/cost-on-its-day-workspace.green.log` | `check: all passed`: 2,268 tests pass, none fails, 5 are ignored; 3,423 break anchors, each on one line |

## Three tests the change before this one lacked

`who_reads_no_cost_is_told_how_many_only`: somebody who may receive goods and read no cost enters a delivery of an earlier day. They are told how many were sold since, and not what these cost. Its break stands in `earlier-delivery-mutations.sh`.

And a page of the shelf that just holds all there is says that it is the last. That stands in `stk_034_a_full_shelf_comes_in_pages`, its break in `shelf-mutations.sh`.

And an article is found by its number before another whose barcode reads the same: `stk_030_have_you_a_38` asked for it in small letters, which no barcode has. Its break stands in `shelf-mutations.sh` too.

## Not done

- **A delivery undone** after some of it was sold leaves the goods' value wrong in some cases, as it did before. It comes next, as a change of its own.
- **A sale's own paper** keeps the cost it was sold at, so the margin of one sale doesn't see the difference. The books' cost of goods does.
- **A count that finds fewer than the books,** below zero: its difference goes to the cost of goods, not to stock losses.
- **Goods found, an opening and a refund** settle on their own day.
- **What was entered before this change** stays where it is.

## Run it again

```
scripts/capped cargo test -p ledgerd --test earlier_delivery
verification/M8/cost-on-its-day-mutations.sh     # exits 1 when every break is caught
```
