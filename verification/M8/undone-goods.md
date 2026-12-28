# Verification report: M8: what is left when something undone had been sold from

| | |
|---|---|
| Milestone | M8 |
| Task | goods left after an undoing are worth a cost that was paid |
| Cases | STK-039 |
| Date | 28 December 2026 |
| Base | ``dac06cd`` (main) |
| Verdict | **Done.** Red first on main's sources, every break caught, the shop's whole life runs, the whole check passes |

## What was wrong

A delivery is typed wrong, some of it is sold, the delivery is undone. What was sold had been costed at an average it had a part in, and undoing took back only what the delivery's own lines had moved:

| The shortest day | The books said | Now |
|---|---|---|
| 10 at 26.00; 5 sold; 5 at 10.00; the first undone | nothing on hand, worth -80.00 | 0 and 0.00 |
| 4 at 30.00; 4 sold; 5 at 10.00; the first undone | 1 on hand, worth -70.00 | 1, worth 10.00 |
| 2 at 10.00; 2 sold; 2 at 26.00; 4 sold; the first **sale** undone | nothing on hand, worth -32.00 | 0 and 0.00 |
| 10 at 2,600.00 undone; one sold at nothing on hand | sold at 2,600.00 | no cost yet, or the last delivery's that stands |
| 4 short at 26.00; 10 at 20.00, undone and received again | the difference of 24.00 was lost | settled as the first time |
| 1 at 2,600.00, sold; undone, received again at 26.00; the customer brings it back | 1 on hand, worth 2,600.00 | 1, worth 26.00 |
| 3 at 2,600.00, sold; undone; 1 received at 26.00 | 2 short at 2,600.00 each, and so was the next one sold | at 26.00 |

The next delivery started from there, and nothing put it right. The night's check adds up lines, and the lines agreed.

## What it does now

Once everything is taken back, by any undoing that moved goods, and also after a refund that puts goods on the shelf and a delivery that leaves some short, for those:

- **The last cost** is that of the last delivery that stands. Without one there is none.
- **Nothing on hand is worth nothing.**
- **Goods left, or units short,** are worth between the lowest and the highest cost paid in deliveries that stand. Outside it they are worth the last one's. Half a cent a unit is rounding, and stays.
- **Units short** stand at one cost, the one the next delivery settles them against.
- **The difference goes to the cost of goods,** in an entry of the undoing, without a paper. It stands on the undoing's day, or at the last moment those goods were valued, if that is later: undone as of January, what was sold in February changes nothing in January. What undoes a line stays the exact opposite of that line. The answer says it (`put_right`), the amount for who may read costs.
- **What was settled on a later day** (goods sold before their delivery was entered) goes back on that day, also when the delivery is undone on an earlier one.
- **An undoing isn't undone,** as before, nor what it put right.
- **The night's check** names a value where nothing is, goods worth less than nothing, and units short that aren't booked at their cost. It mends nothing.

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/undone-goods.red.log` | 13 fail on main's sources |
| Green | `evidence/undone-goods.green.log` | 575 pass, none fails |
| Breaks | `evidence/undone-goods-breaks-*.red.log` | 18 of 18 caught |
| Older breaks | `evidence/undone-goods-older-*.red.log` | those aimed anew, as their text moved: 117 of 117 caught |
| A shop's whole life | `evidence/undone-goods-walk.green.log` | every step holds |
| The whole check | `evidence/undone-goods-workspace.green.log` | `check: all passed`: 2,285 tests pass, none fails, 5 are ignored; 3,442 break anchors, each on one line |

## Random days

`random_goods.rs` plays six times 200 commands: deliveries of one to three lines, one cost in eight typed wrong by a hundred, sales, refunds to the shelf, and any of them undone, every second time the last. What is undone at once was never there. After each it asks what must be true of the goods whatever came before. It works out no example.

## An older list

`T5c-refunds-mutations.sh` broke version 1.2 of the sales pack, while its tests read 1.5: four of its breaks changed nothing that is read. It breaks 1.5 now.

## Not done

- **An average can't be taken apart:** within the costs paid, goods left may still be worth somewhat more or less than if the delivery had never been entered. Only a replay of everything since would tell.
- **What is wrong already** stays until something of those goods is undone: receiving one and undoing it is enough. The night's check names it from now on.
- **A refund to the shelf, a delivery that leaves some short, an invoice voided, a payment or a refund undone** put goods right too. Their answers don't say so; the event keeps it.

## Run it again

```
scripts/capped cargo test -p ledgerd --test earlier_delivery --test random_goods
verification/M8/undone-goods-mutations.sh     # exits 1 when every break is caught
```
