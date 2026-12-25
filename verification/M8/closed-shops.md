# Verification report: M8: a shop closes empty and stays empty

| | |
|---|---|
| Milestone | M8 |
| Task | closing an organisation unit that holds stock |
| Cases | ORG-014 (`crates/ledgerd/tests/closed_shops.rs`), ORG-005 (`crates/ledger-gate/tests/structure.rs`) |
| Date | 26 December 2026 |
| Base | `8e172d6` (main), the same tree as the commit the evidence was taken on |
| Verdict | **Done.** Red first on main's sources, every break caught, the whole check passes |

## What was wrong

`unit close` refused a unit with open papers or open units under it, and did not ask for goods. Tried on a practice shop with main's programs:

- a shop closed with 22 pairs in it: they could not be moved or written off, and no command opens a unit again;
- goods on their way to it could not arrive, there or elsewhere, only be written off;
- it closed while it was being counted;
- goods could still be moved **into** it from another shop, and one of its earlier papers taken back: only the paper's own unit was asked.

## What was changed (core migration 0088, the stock module's 0006)

- **A shop with goods in it doesn't close,** nor one that is below none. The refusal names the first five and says how many more.
- **Nor one with goods on their way to it, an open count, or a hold on one of its locations,** also when the hold is another unit's paper.
- **No goods go into or out of a location of a closed unit,** whoever's paper it is, a reversal too. Asked where the lines are written.
- **Nothing is sent to a closed shop.** What a shop had sent away before it closed still arrives.
- **A closed shop asks for no goods:** its reorder points open no task, and the night's check closes one that stood open.
- **The answer says how many of its invoices are not paid, and how many requests wait there.** It closes all the same.

No lock was added for a posting and a close at the same moment: the service writes one command of a business at a time. A test holds that.

## What it must do

| Promise | Tests |
|---|---|
| goods keep a shop open, more or less than none; the words say what and where | `a_shop_with_goods_in_it_does_not_close` |
| so do a transfer to it, a count and a hold; what it sent does not | `a_shop_with_something_open_does_not_close` |
| nothing goes into a closed shop | `nothing_goes_into_a_closed_shop` |
| emptied and closed, it opens no reorder task | `a_closed_shop_asks_for_no_goods` |
| who closes a shop reads how many of its invoices are not paid and how many requests wait | `a_shop_that_closes_names_its_unpaid_invoices` (`reach.rs`) |
| a move into it and a close at one moment: the close waits and is refused | `goods_and_a_close_at_the_same_moment` |

## Not done

- **What a closed shop has sold can't be refunded,** by it or by another shop, **and its invoices take no payment.** A change of its own, before version 1.
- **A unit closed by mistake, or before this change with goods in it, can't be opened again.** With the same change.
- **No install was made with this build.** 538 checks in a practice shop, where they ran; 573 on an install, counted and not yet seen.

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/closed-shops.red.log` | the tests without the two migrations: the six new ones fail, and ORG-005's with its new step |
| Green | `evidence/closed-shops.green.log` | they pass, with every test of the gate and the service, two shops played by five people among them |
| The shop | `evidence/closed-shops-shop.green.log` | the end-to-end run in a practice shop: 538 of 538 |
| Breaks | `evidence/closed-shops-breaks.red.log` | 14 of 14 caught |
| Older breaks | `evidence/closed-shops-older-1.red.log` | four of the units' own, three of them aimed at the new code: caught again |
| The whole check | `evidence/closed-shops-workspace.green.log` | `check: all passed`, on main: 1,888 tests pass, none fails, 5 are ignored; 2,769 break anchors, each on one line |

## Run it again

```
cargo test -p ledgerd --test closed_shops
verification/M8/closed-shops-mutations.sh        # exits 1 when every break is caught
```
