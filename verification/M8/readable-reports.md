# Verification report: M8: a report an owner can read

| | |
|---|---|
| Milestone | M8 |
| Task | the reports as a person reads them, on the page, in the file and in the answer |
| Date | 27 December 2026 |
| Base | `bd25d08` (main) |
| Verdict | **Done.** Red first on main's sources, every break caught, the shop's whole life runs, the whole check passes |

## What was wrong

- **"Stock on hand" listed what is no place:** the boundaries of customers, suppliers and the opening stock stood there with 0, in a new shop before the shelf.
- **Its heads were a program's names:** `account`, `item`, `on_hand_end`; its rows were codes without a name or a size; and it had no sum.
- **The other reports read the same:** `variant.size`, `0.6667`, `1452.0000`, `2000-01-01`.

## What it does now (registry m8.20, core migration 0094)

- **Only what counts stands there.** A line on which nothing of what is asked moved is left out, on the page and in the answer; a sum of 0 alone leaves none out. A day on which two went out and
  two came back has its line, and so has what sold out in the last 90 days: it says what to order.
- **Names beside the codes,** an article with its colour and size: "Linen shirt, white, M SHIRT-M". Each only for who may read the list it comes from.
- **Heads in words,** of the packs, of a business's own measures (`label`, `unit`) or of the report itself (`heads`); numbers without empty decimals, a share as
  percent, a period as days a person says.
- **The sum under the rows,** exact, one for each currency. Of sums, counts, and formulas of plus and minus alone; a share, an average or a highest has none. In the answer
  as `sums`; not in the CSV file, where whoever adds up a column would count everything twice.
- **The days as they are counted:** to the last day that was asked, with what is booked for a day to come. So "December 2026, not over yet", never "to the 25th"; "All days up to" the day that was
  asked; "All days" where a report has no last day.
- **A name refuses no page:** a line break in it is a blank, a wide one is cut with "...", one with a letter no font has is left out. The code beside it is always whole.
- **A head over codes says so,** "Place (code)", on the page and in the file, where the reader may not read the list the names come from.
- **A share has four places** unless it is given others, and a unit goes with the meaning of its measure. What is in stock keeps the goods' own places: three times half a metre is a metre and a half.
- **Sell-through counts the stock a shop began with** (fashion-retail 1.1): what there was is what was sold and what is left.

## What a business has of its own under a pack's code

Stock 1.4 is the first version to change a report, and an upgrade put away whatever stood under its code, without a word. Looked at, kind by kind:

| Kind | An upgrade, before | Now |
|---|---|---|
| Report | put the business's own away; a pack that was removed took it too | it stays; the upgrade names it under `kept`, with the command that takes the pack's |
| Measure | stopped, but half-way, when others of the pack were made already | stops before the first step, and says what to do |
| Setting | the value the business gave stays; the pack has the label and the default only | the same |
| Account, unit, role, location | kept and said, since M8 | the same |
| A permission the business changed on a role | the pack's stands in its place when a version changes it; none of these versions does | the same: said here, not changed |

New versions of the packs: Stock 1.4, Customers 1.2, Fashion retail 1.1. A program that reads the file by its heads needs the new ones; the answer's names stay.

## Red, green, breaks

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/readable-reports.red.log` | 19 fail on main's sources |
| Green | `evidence/readable-reports.green.log` | 268 pass, none fails |
| Breaks | `evidence/readable-reports-breaks-*.red.log` | 45 of 45 caught |
| Older breaks | `evidence/readable-reports-older-*.red.log` | the report page's list of M7: 34 of 34 caught |
| A shop's whole life | `evidence/readable-reports-walk.green.log` | `scripts/end-to-end --draft`: every step holds |
| The whole check | `evidence/readable-reports-workspace.green.log` | `check: all passed`: 2,121 tests pass, none fails, 5 are ignored; 3,194 break anchors, each on one line |

The four reports were looked at as pages, of a practice shop with some weeks' work and an article in three sizes.

## Not done

- **Days of leave count as goods.** A business that keeps its staff's leave here reads them in the sell-through and in the stock. A change of its own.
- **What an article's colour and size are** stands in the order of their names, not of the shop's choice.
- **A permission** a business changed itself is still replaced by a pack that brings a new one for the same role: see the table above.
- **A sum of articles of different kinds** is a number of pieces, nothing more.

## Run it again

```
scripts/capped cargo test -p ledgerd --test fashion --test stock
verification/M8/readable-reports-mutations.sh     # exits 1 when every break is caught
```
