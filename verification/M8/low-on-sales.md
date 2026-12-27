# Verification report: M8: a shop runs low by what it sells

| | |
|---|---|
| Milestone | M8 |
| Task | what a second reader of the feed's change found (section 18.2.8 of the design: the job reads sales from the feed) |
| Cases | STK-020 (`crates/ledgerd/tests/refunds.rs`) |
| Date | 27 December 2026 |
| Base | `ec945c0` (main) |
| Verdict | **Done.** Red first, every break caught, the practice shop runs, the whole check passes |

## What was wrong

1. **An article sold below its minimum got its task at three in the morning.** The job that watches for low stock read deliveries, moves, losses and counts, and no sale, invoice, refund or exchange. A note in
   its code said that they would be added; nobody did, and no test sold anything to see it.
2. **One event with two things to do could stop the job for good.** An action's key was its place among those still to do. After a crash between the first and the second, the second had the first one's key:
   a conflict, at every round, and nothing after that event was read.

## What it does now

- **Everything that moves goods at a place is read:** also an invoice and its voiding, an accepted quote, a refund undone, an opening, an undoing, a journal, a hold that is posted and a calculation.
- **The end-to-end run looks through all its events** for a command that moved goods at a place and isn't read. A new one can't be forgotten in silence. In its first run it found two that neither the author nor the second reader had: a calculation's posting and its recheck.
- **An action's key names what it is about:** the article and the place, or the task it closes. The same for goods sold without a cost, and for the nightly look at every article.

## Red, green, breaks

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/low-on-sales.red.log` | both tests fail on main's sources: no task after a sale; and the second article never told of |
| Green | `evidence/low-on-sales.green.log` | 144 pass, none fails: these two, the refunds', the stock's, the files' and the closed shops' |
| Breaks | `evidence/low-on-sales-breaks.red.log` | 8 of 8 caught |
| The practice shop | `scripts/end-to-end --draft` | 552 of 552; the check over all commands was red first, naming two |
| The whole check | `evidence/feed-reads-on-workspace.green.log` | once over this change and `feed-reads-on`, which are one commit |

## Not done

- **The key of goods sold without a cost** has no break of its own: it is made by the same line.
- Each sale costs the job one more read, about a hundredth of a second in a shop of 20,000 articles.

## Run it again

```
cargo test -p ledgerd --test refunds stk_020
verification/M8/low-on-sales-mutations.sh     # exits 1 when every break is caught
```
