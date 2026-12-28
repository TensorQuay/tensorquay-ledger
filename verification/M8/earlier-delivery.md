# Verification report: M8: goods that came on an earlier day, and what lies on the shelf

| | |
|---|---|
| Milestone | M8 |
| Task | a delivery and a loss have their own day; staff and their agents read the shelf |
| Cases | STK-030 to STK-037 |
| Date | 28 December 2026 |
| Base | ``98f34c1`` (main) |
| Verdict | **Done.** Red first on main's sources, every break caught, the shop's whole life runs, the whole check passes |

## What was wrong

- **A delivery of 31 January entered on 1 February stood in February.** A sale, a refund, a payment and an opening take a day, a delivery took none, and nothing said so: January's stock and what is owed to the supplier were wrong at the month's end.
- **"Have you a 38?" had no answer.** A clerk could read what runs short, and nothing else of what lies in the shop.

## A delivery's own day (core migration 0102, stock migration 0012, the stock pack 1.5)

- **`stock.receive` and `stock.adjust` take `effective_at`.** The paper, the goods and the money stand on it. Never in the future; a loss on the way not before it was sent.
- **Nothing sold is worked out again:** what was sold in between keeps the cost it was sold at. The answer says how many (`sold_since`), in the shops the reader sees, and what they cost to who may read it.
- **Sold before the delivery was entered, beyond what the books had:** they stand at the cost known then. What they cost more or less is settled by the delivery and stands on its day, not on the day they were sold. The answer says so (`settled`), with how many.
- **A yes to the day is no yes to the cost:** an approval moves the point a cost is measured against only where a rule about the cost held it.
- **By staff it waits** (rule `receipt-back-dated`), an agent's waits for its person. Approved, it stands on its own day.
- **What waited without a day** stands on the day it was asked now, no longer on the day of the yes, as a sale does.
- **The busy shop of the simulator** gives its deliveries their day, so a day's goods in stock and what is owed are compared as well. Its world is version 2.

## The shelf (stock migration 0011)

- **`stock.list`:** each size at each place the reader sees: on hand, promised, free, on its way. By item, SKU, barcode or place, in pages. No cost, for nobody.
- **Another shop in words** ("last one"), for a person who names an article, once the owner turns on `stock.other_shops`. Never a number, never to an agent.

## Red, green, breaks

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/earlier-delivery.red.log` | 16 fail on main's sources |
| Green | `evidence/earlier-delivery.green.log` | 2,420 pass, none fails |
| Breaks | `evidence/earlier-delivery-breaks-*.red.log` | 37 of 37 caught |
| Older breaks | `evidence/earlier-delivery-older-*.red.log` | those aimed anew, as their text moved: 33 of 33 caught |
| A shop's whole life | `evidence/earlier-delivery-walk.green.log` | every step holds. The shelf by size and by place, a clerk's own; a delivery of tomorrow refused, one of yesterday that yesterday's report has |
| The whole check | `evidence/earlier-delivery-workspace.green.log` | `check: all passed`: 2,262 tests pass, none fails, 5 are ignored; 3,407 break anchors, each on one line |

## An older test

`a_clerk_learns_no_cost_by_it` took the time of a request for a cost: at ten past the hour, or at ten o'clock, "10" stands in it. It leaves moments out now.

## Not done

- **No test here shows that what was sold since is told without its cost** to who may not read costs. The answer leaves it out. But with the pack's own roles nobody without that class gets such an answer: their receipt of an earlier day waits.
  A role of the shop's own could. The change after this one, `cost-on-its-day`, has the test and the break.
- **Two more things aren't shown here but there:** that a page of the shelf that is exactly full is the last one, and that an article's number goes before another's barcode that reads the same.
- **That difference** stands on the delivery's day also where they were sold after it: an accountant expects it on the day of the sales. It comes next, as a change of its own.
- **A delivery dated before `stock open`** counts twice: nobody warns.
- **A loss of an earlier day** is checked against what lies there now, not on that day.
- **Undone, a delivery goes back today,** not on its day.
- **Until the stock pack is upgraded** staff enter an earlier day unasked: the program takes the day, the rule comes with the pack.
- **The cost of goods received far from what they cost until now** is measured by the last one entered, not by the day; so is the cost of goods found, and of what is sold below zero.

## Run it again

```
scripts/capped cargo test -p ledgerd --test earlier_delivery --test shelf --test dated_commands
verification/M8/earlier-delivery-mutations.sh     # exits 1 when every break is caught
verification/M8/shelf-mutations.sh
```
