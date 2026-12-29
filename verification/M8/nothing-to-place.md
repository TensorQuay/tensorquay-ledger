# Verification report: M8, payout rows that come to nothing ask nobody

| | |
|---|---|
| Milestone | M8 |
| Task | An order cancelled before any file had it, in a platform's payouts |
| Cases | IMP-025 |
| Date | 29 December 2026 |
| Base | ``2b4d1ad`` (main) |
| Verdict | **Done.** Red first on main's sources, every break caught, the shop's whole life runs, the whole check passes |

## What was wrong

A buyer thinks better of it the same evening. The platform charges the order and gives the money back before the shop's file of orders is read, so the books never have it, and rightly: nothing was sold. But both rows stand in the platform's payout. The payout asked a person to bring in the order's file, and that changed nothing. **Nobody could answer the question,** and a shop of a hundred orders a week gets one with nearly every payout.

The made-up online shop has such orders each week. Its test looked only for the questions it expected; since it compares every open question, it found this one in the second week of all three shops. What stays is right: the charge of an order whose total doesn't add up is asked about in its payout too, until the order is booked. The key names it.

## What it does now

- **Rows of an order the books don't have, which come to nothing together, ask nobody:** a charge and a refund of the same amount, by the same platform, over all its payouts.
- **The charge in one payout and the refund in the next:** the first asks until the second is there, and then no more.
- **A cent of difference is asked about,** and so is an adjustment. Another platform's order of the same name is another order.
- **The preview announces no question that doesn't come.** Its note names the order all the same, and so does the payout's answer, under `unmatched`. The fee the platform kept is booked as ever.

Sales migration 0015: one new function, three restated with these lines alone.

## Evidence

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/nothing-to-place.red.log` | 5 fail on main's sources |
| Green | `evidence/nothing-to-place.green.log` | 138 pass, none fails |
| Breaks | `evidence/nothing-to-place-breaks-*.red.log` | 6 of 6 caught |
| Older breaks | `evidence/nothing-to-place-older-*.red.log` | those over the three functions that are restated: 9 of 9 caught |
| A shop's whole life | `evidence/nothing-to-place-walk.green.log` | every step holds |
| The whole check | `evidence/nothing-to-place-workspace.green.log` | `check: all passed`: 2,417 tests pass, none fails, 6 are ignored; 3,744 break anchors, each on one line |

## Not done

- **An order that was sent and given back whole,** as it came back, was lost or stayed with the buyer, and whose file was never brought in, comes to nothing in the payouts too. Nothing in a payout tells it from one that was cancelled in time, and there the file would change something: the goods. The preview's note and the payout's answer name both; OPERATING says to bring in the orders first.
- **A payout that is reversed and not recorded again:** if the refund stood in it, the charge is alone again, and nobody is asked a second time.
- **Questions that stand open already** stay until a later payout touches them, or somebody closes them.

## Run it again

```
scripts/capped cargo test -p ledgerd --test platform_files
scripts/capped cargo test -p ledgerd --test online_world
verification/M8/nothing-to-place-mutations.sh     # exits 1 when every break is caught
```
