# Verification report: M8, what was in stock before a day

| | |
|---|---|
| Milestone | M8 |
| Task | "Stock on hand" in a shop with years of entries |
| Cases | RPT-024 to RPT-029 |
| Date | 30 December 2026 |
| Base | ``cfb0ac6`` (main) |
| Verdict | **Done.** Red first on main's sources, every break caught, the shop's whole life runs, the whole check passes |

## What was wrong

"Stock on hand" added up every entry since the shop's first day. In the run of two years it went over the time limit of ten seconds at about day 360. On the finished two years, with the indexes of core migration 0113, it took five to eight seconds, and it grew with every sale.

## What it does now

**The balance, less every line dated after that day.** By hand: ten pairs came on the 1st, three went on the 5th, two are booked ahead for next month, so the balance is nine. In stock today: 9 - 2 = 7. On the 3rd: 9 + 3 - 2 = 10.

- **Any question with "what was there before the period" gains,** in every version of the stock pack: the pack is unchanged.
- **For a day nearer to the first entry than to the last** it adds up from the beginning: that is the shorter way.
- **What stood before the day is summed up in the database** by account and article (core migration 0114, one function); only the period's own lines are read one by one.
- **It stays with the lines where a balance can't tell:** by document, by a dimension or a line's own field; a count, or only what came in; an account of no place, by unit or for who sees one shop; who sees only their own entries.
- **A figure that may be wrong says so.** When the last nightly comparison of balances and entries found a difference or didn't end, the answer says it in one line (`doubt`), the page above its figures, and for a CSV the reply beside the file.

Tried by SQL on the copy of the two-year shop: 20,000 articles, 749,000 entries, 3.65 million lines. The report's statement as the program sends it, with the rights of the service. The machine was busy, so the times are rough.

| Asked for | before | now |
|---|---:|---:|
| today | 7.8 s | 0.16 s |
| the last 90 days, as saved | 8.0 s | 1.8 s |
| six months back | 5.5 s | 1.0 s |
| a year back | 3.9 s | 1.4 s |
| seventeen months back | 2.3 s | 0.8 s |
| the second month | 0.8 s | 0.6 s |

Each of the six gave the same rows both ways. By the program itself, the saved report took 5.3 s before, on a quieter machine; it hasn't been timed since.

**The database no longer compiles a statement before it runs it** (`jit`), for all our programs: of eleven of the service's bigger questions on that copy the database compiled five, and those took the same time with it and without, within what the machine swayed; the longest, ten seconds, was 5 % faster with it.

**For every reader the answers are the same.** On a practice shop with three units, 13,068 questions of both ways were compared: 121 readers (all, each shop, two shops, none, each with and without their own entries), nine first days, with entries dated ahead. No row differed.

## Evidence

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/stock-on-hand.red.log` | 6 fail on main's sources |
| Green | `evidence/stock-on-hand.green.log` | 451 pass, none fails |
| Breaks | `evidence/stock-on-hand-breaks-*.red.log` | 34 of 34 caught |
| A shop's whole life | `evidence/stock-on-hand-walk.green.log` | every step holds |
| The whole check | `evidence/stock-on-hand-workspace.green.log` | `check: all passed`: 2,439 tests pass, none fails, 6 are ignored; 3,833 break anchors, each on one line |

## Not done

- **A day in the middle of the past still reads about half of the goods' lines,** and a long period all of its own. For a shop too big for that, sums kept at each month's end would help.
- **That today reads no old entry is counted in a test;** the times of the older days have none.
- **A night without a comparison is not said in the report,** as nothing was found or failed: `tql status` says it was missed.
- **The doubt is about the whole business,** not about the articles that differ, nor the reader's own shop: the tasks name those.
- **It is said by the day asked for,** also to a reader whose every figure was read line by line, as who sees one shop and asks for the customers' account: then it warns of nothing.
- **Whoever measures by hand with `psql`** sees other times than the program, unless they say `set jit = off` first.

## Run it again

```
scripts/capped cargo test -p ledger-control -p ledger-gate --test measure_windows
scripts/capped cargo test -p ledger-services --lib
scripts/capped cargo test -p ledger-kernel --test test_databases
scripts/capped cargo test -p ledgerd --test till_guard --test fashion
verification/M8/stock-on-hand-mutations.sh
```
