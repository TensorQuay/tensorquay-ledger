# Verification report: M8: a place's stock in a report is the place's

| | |
|---|---|
| Milestone | M8 |
| Task | which lines of the journal a reader's report counts |
| Cases | RPT-021, RPT-022 (`crates/ledger-gate/tests/reports.rs`, `crates/ledgerd/tests/stock.rs`) |
| Date | 25 December 2026 |
| Base | `b8f7e85` (main, who the set-up puts at the till), with the quick breaks on it. The evidence below was taken on `c2cd86f`, the whole check on this |
| Verdict | **Done.** Red first on main's sources, every break caught, the whole check passes |

## What was wrong

The view that every report reads gave each line the unit of its whole entry. Goods moved from one shop to another are one entry, of the shop that sent
them; goods opened for two shops in one command are one entry of the unit above both. In a practice shop, 10 pairs opened at Bugis and 6 at Tampines, 2
sold at Bugis, 3 moved to Tampines:

| | On the shelf, and in `balance list` | Report, the manager of Bugis | Report, the manager of Tampines | Report, the owner |
|---|---|---|---|---|
| Bugis | 5 | **-5** | not theirs | 5 |
| Tampines | 9 | **3, which is not theirs to see** | **nothing** | 9 |

And stock **by unit** was wrong for the owner too: 16 above the shops, -2 at Bugis, nothing at Tampines.

## What was changed (core migration 0085: the journal's view)

- **A line of a place** (a location: an account that belongs to a unit) **is that unit's,** for who sees it and in a report by unit. So a report of stock says what
  `balance list` says, whoever asks.
- **Every other line stays its entry's:** money and the boundaries belong to the whole business. No entry of money can lie over two shops: a line in another
  unit than its document is refused.
- Who sees only what they made themselves sees all of that, as before: both ends of what they moved.
- The view finds a session's lines in two halves, each by what decides it: money and the boundaries by the entry, goods by the place. Its columns are the same.

**What a manager sees** of an entry above their shop: their own place's line. Not the other shop's, not the boundary's, and not the value: INVENTORY of an opening
shared by two shops stays above both. Asked by document, a report shows them that document's number; `document get` still refuses it.

Reports aren't kept, so nothing had to be mended in a shop's books. OPERATING.md says under "Upgrading" whose figures were wrong.

## What it must do

| Promise | Tests |
|---|---|
| a report says what `balance list` says, for the owner, the manager of two shops and the manager of one; by unit, each place in its own | `a_place_s_line_is_the_place_s` |
| the same through the shop's own commands: opened for two, moved at once, on its way | `a_shop_s_manager_reads_the_stock_that_is_there` |
| who sees only their own sees both ends of what they moved | the first test's end |
| money, holds, another business, one unit's sessions as they were | the first test's end, `rpt_001_...`, `rpt_005_...` (green on main too: they guard, and show no fault) |
| in a shop's whole life, one manager's shelf against sums by hand | the end-to-end run, four checks more |

**Read by somebody who had not made it** (a practice shop's month with this view, every reader's report beside `balance list`, after a hold, a
refund at the other shop, a move taken back, a unit that moves, a shop that closes): nobody sees a line that isn't theirs, and nobody misses one
that is. Two things to know:

- **A role scoped `own`** reads in a report what it moved itself, at both ends, and nothing in `balance list`: "LOC-TAMPINES 1" is then what they sent
  there, not what stands there. It was so before. No role we ship is scoped `own`.
- **A manager can learn the number of another unit's paper,** by asking a report by document: of a paper with a line of their goods.

## How long a report takes

200,000 entries with 400,000 lines written straight to the tables, one in a hundred at shop A; the middle call of four through `tql`, the two views in turn
on the same data, on a machine that had other work.

| Report | Who | On main | Now |
|---|---|---|---|
| Stock by place and item | the owner | 640 ms | 142 ms |
| | the manager of the big shop | 583 ms | 144 ms |
| | the manager of the small one | 64 ms | 85 ms |
| Cash by month | the owner | 262 ms | 277 ms |
| | the manager of the big shop | 272 ms | 252 ms |
| | the manager of the small one | 197 ms | 171 ms |
| Every line, by unit | the owner | 772 ms | 735 ms |
| | the manager of the big shop | 746 ms | 620 ms |
| | the manager of the small one | 51 ms | 117 ms |

The first form of the change, one question over both, was right and too slow: a small shop's stock took 529 ms, as every entry of the business was read for it.

## Not done

- **Other reads go by the entry as before:** `entry list` (money only), `document get` and the events have rules of their own; what customers bought is by the
  sale, which has one place.
- **No install was made with this build.** 533 checks in a practice shop, where they ran; 568 on an install, counted and not yet seen.

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/stock-by-place.red.log` | the new tests on main's sources: both fail |
| Green | `evidence/stock-by-place.green.log` | they pass, with every test of the crates |
| The shop | `evidence/stock-by-place-shop.green.log` | the end-to-end run in a practice shop: 533 of 533 |
| Breaks | `evidence/stock-by-place-breaks.red.log` | 9 of 9 caught |
| Older breaks | `evidence/stock-by-place-older-1.red.log`, `evidence/stock-by-place-older-2.red.log`, `evidence/stock-by-place-older-3.red.log` | the ten that break this view, aimed at the new file: all caught again |
| The whole check | `evidence/stock-by-place-workspace.green.log` | `check: all passed`, on main: 1,844 tests pass, none fails, 5 are ignored; 2,675 break anchors, each on one line |

## Run it again

```
cargo test -p ledger-gate --test reports a_place_s_line_is_the_place_s
cargo test -p ledgerd --test stock a_shop_s_manager_reads_the_stock_that_is_there
verification/M8/stock-by-place-mutations.sh        # exits 1 when every break is caught
```
