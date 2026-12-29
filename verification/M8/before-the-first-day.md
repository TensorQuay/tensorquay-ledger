# Verification report: M8, a shop that has sold before its first day

| | |
|---|---|
| Milestone | M8 |
| Task | An online shop that has sold for a year begins on a Monday |
| Cases | IMP-026 to IMP-029 |
| Date | 29 December 2026 |
| Base | ``33280b3`` (main) |
| Verdict | **Done.** Red first on main's sources, every break caught, the shop's whole life runs, the whole check passes |

## What was wrong

Every real online shop has sold before its first day in the books, and its platform still owes it for last week. Nothing asked for that figure. The first payout held last week's orders, took them from an account where nobody had put them, and told the owner to bring in their file. Who did that had last week's sales booked, on days before the shelf was opened, and their goods taken off a shelf that was counted without them.

## The day, by hand

First day Monday 14 December. The bank has 1,500.00. The platform's page says it owes 840.00: ten orders at 86.50, each less a fee of 2.50. Twenty pairs at 20.00 are counted. Three new orders at 109.00 with a fee of 3.00. On Tuesday 30.00 of an old order is given back. Wednesday's payout is 840.00 - 30.00 + 318.00 = 1,128.00.

| Wednesday evening | before | now | once the 30.00 is posted |
|---|---:|---:|---:|
| Bank | 2,628.00 | 2,628.00 | 2,628.00 |
| What the platform owes, if last week's orders file is not brought in | -835.00 | 30.00 | **0.00** |
| Fees, tax in them | 34.00 | 9.00 | 9.00 |
| Pairs on the shelf, if it is | 7 | 17 | 17 |

## What it does now

- **The set-up takes what the platform owes** with the first day's money. It could before; the guide says so now, and where the figure stands.
- **An order paid on a day before its shelf was opened isn't booked by a file,** and the reason says why. A shop that had sold before it opened a forgotten article has no first day on that account. A sale by hand goes by none of this.
- **A payout's row from before the first day** comes out of what the platform owed. That figure had the fees taken off, so the row is booked at its net and its fee is no cost of now; the row is kept as the platform gave it. It asks nobody, unless what the platform owed isn't in the books: then the task asks for it, with the sum.
- **What is given back since of such an order** is asked about, with the two accounts to post it between, also when the order is given back whole.
- **A payout paid before the first day is skipped:** the bank's opening figure has it.
- **Asking for the first day costs nothing on an ordinary day.** One opening answers it, whichever is found. Only a file with older days in it has all openings read. Tried by SQL in a made-up shop of 20,000 articles opened and 200,000 sales: 36 rows and 1 to 3 ms on an ordinary day; 130,000 rows and 37 ms for a day before the first; 1.1 s for a second shelf opened after all those sales, for a day before its opening.

No platform's name is in the rule: it goes by the day of the shelf's opening and the day of each row (`happened_at`, a new input of `payout.record`). Sales migration 0016, registry version 10.

**No agent says such a day.** A row dated before the first day takes its fee out of the costs and asks nobody. The packs let only managers and the owner record a payout; a test asks both agents now. An owner who gives an agent that right gives it this day too.

## Evidence

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/before-the-first-day.red.log` | 8 fail on main's sources |
| Green | `evidence/before-the-first-day.green.log` | 338 pass, none fails |
| Breaks | `evidence/before-the-first-day-breaks-*.red.log` | 21 of 21 caught |
| Older breaks | `evidence/before-the-first-day-older-*.red.log` | those over the three functions that are restated: 13 of 13 caught |
| A shop's whole life | `evidence/before-the-first-day-walk.green.log` | every step holds |
| The whole check | `evidence/before-the-first-day-workspace.green.log` | `check: all passed`: 2,424 tests pass, none fails, 6 are ignored; 3,765 break anchors, each on one line |

## Not done

- **An order placed before the first day and paid after it** is a sale of the day it was paid. The platform's file had left its goods out already, so the shelf is one too low until the next count.
- **The preview still asks which article an old order's line is,** though the order won't be booked. Nobody needs to answer.
- **A second platform that joins later:** its orders go by their own shelf, but its payouts by the first shelf of the books. So its old rows are asked about, and booked with their fees.
- **A refund of an old order in a business registered for GST:** the task names two accounts, not the tax in the refund.
- **A file without the day of each row,** or with one in another form: its rows are asked about, as before.

## Run it again

```
scripts/capped cargo test -p ledgerd --test platform_files --test products
verification/M8/before-the-first-day-mutations.sh     # exits 1 when every break is caught
```
