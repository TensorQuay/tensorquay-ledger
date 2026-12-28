# Verification report: M8, a known order is found by itself

| | |
|---|---|
| Milestone | M8 |
| Task | A platform's file of orders, however many orders the shop has had |
| Cases | IMP-022 |
| Date | 28 December 2026 |
| Base | ``7450747`` (main) |
| Verdict | **Done.** Red first on main's sources, every break caught, the shop's whole life runs, the whole check passes |

## What was wrong

A shop exports the orders of the last weeks again and again, so most orders of a file are known. As a page is applied, each known one is asked twice: was it shipped since, and was money given
back. The question named the platform's id of the order and **not the platform**, so no index served it: every order of the shop was read for every order of the file, and in a new shop many times over.

With 560 orders in the books and 709 rows in the file, on a busy machine, one page met the ten seconds a statement may take, and **the file could not be applied.** With some thousand orders it never could.

It showed in the fourth week of a made-up online shop, brought in through its platform's files.

## What it does now

The order is found first, by itself, by the platform and its id there, for which there is an index since core migration 0090. What stands on it is then changed by its own key (sales migration 0013, one function restated). Naming the
platform inside the old question was not enough: it joined two tables in one update, and the database began at the other end.

Rows of papers and orders read for one known order of a file, counted by the database itself:

| In the books | Asked | Before | Now |
|---|---|---|---|
| 1,010 orders | was money given back | 1,016 | 7 |
| 1,010 orders | was it shipped | 1,011 | 2 |
| 560 orders, a new shop whose tables the database has no statistics of yet | was money given back | 315,850 | 2,247 |
| the same | was it shipped | 311,085 | 2 |
| 1,000 orders, no statistics yet | was money given back | not counted | 4,007 |
| 1,500 orders, no statistics yet | was money given back | not counted | 7 |

The third and fourth rows are what the made-up shop met: 560 orders read for each of 560, for every order of the file. The test holds the first two, at twenty rows at most, and as much for what is asked of each known order when a page is planned (13).

## Evidence

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/known-orders.red.log` | 1 fail on main's sources |
| Green | `evidence/known-orders.green.log` | 116 pass, none fails |
| Breaks | `evidence/known-orders-breaks-*.red.log` | 3 of 3 caught |
| Older breaks | `evidence/known-orders-older-*.red.log` | those over the function that is restated: 3 of 3 caught |
| A shop's whole life | `evidence/known-orders-walk.green.log` | every step holds |
| The whole check | `evidence/known-orders-workspace.green.log` | `check: all passed`: 2,287 tests pass, none fails, 5 are ignored; 3,448 break anchors, each on one line |

## Not done

- **How long a file of many thousand orders takes** isn't measured. What is read for it grows with the file now, not with the file and the shop, once the database has its statistics, which it makes by itself within minutes of the first rows.
- **Until then, in a shop with up to about a thousand orders,** each known order still reads all of them, up to four times. With 560 orders that is a hundredth of what it was, and it ends by about 1,500, statistics or not.

## Run it again

```
scripts/capped cargo test -p ledgerd --test orders a_known_order_is_found
verification/M8/known-orders-mutations.sh     # exits 1 when every break is caught
```
