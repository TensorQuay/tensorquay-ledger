# Verification report: M8: a module's consumer reads on while there is more

| | |
|---|---|
| Milestone | M8 |
| Task | what a busy shop showed, before its world is built (task 10a) |
| Cases | MOD-007 (`crates/ledger-gate/tests/modules.rs`) |
| Date | 27 December 2026 |
| Base | `ec945c0` (main); red and breaks ran on `bd25d08`, whose file of this change is the same |
| Verdict | **Done.** Red first, every break caught, measured in a busy shop, the whole check passes over it and `low-on-sales`, which are one commit |

## What was wrong

The consumers that open the tasks for low stock and for goods without a cost read one page of 100 events at each round of the worker, every 15 seconds. In a shop of 20,000 articles that sold 64 times
a second they stood 61,000 events behind. No shop's own day comes near (576,000 events), but an import of 10,000 orders does: the last article in it that has no cost would have been told of 25 minutes later. (A sale opens no task for low stock at once, only the nightly check does: found by the second reader of this change, and mended next.)

## What it does now

After a full page the consumer takes the next at once, for ten seconds at most; then the other jobs have their turn, and it goes on at the next round. Its place is kept after each page, so a crash repeats
one page at most, and each action has its key: none is done twice.

## Red, green, breaks

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/feed-reads-on.red.log` | the consumer stops after 100 of 130 events; the older tests of the feed pass |
| Green | `evidence/feed-reads-on.green.log` | 107 pass, none fails: the feed's, the modules', the stock's, the refunds' and the operations' |
| Breaks | `evidence/feed-reads-on-breaks.red.log` | 6 of 6 caught |
| The whole check | `evidence/feed-reads-on-workspace.green.log` | `check: all passed`: 2,126 tests pass, none fails, 5 are ignored; 3,208 break anchors, each on one line |

## The measurement

A practice shop of the release build, one connection, 2 processors, a database that doesn't wait for the disk: 20,000 articles, 100,000 sales, 64 a second from the first to the last; half under 15 ms, 99 in 100 under
20 ms. A shop's database waits for the disk at each sale, so its figure is another one.
With this change, 20,000 sales in the same shop: the consumers 12 to 677 events behind while it sold, and level 10 seconds after the last sale.

## Not done

- **How far behind a consumer is** stands nowhere for an owner to see: `ledgerd status` tells of jobs that failed or never ran.
- **A turn is looked at after each page only:** one slow page has no limit of its own, as before.
- The feed's page is read with all its events' words, also of commands the consumer doesn't act on.

## Run it again

```
cargo test -p ledger-gate --test modules feed
verification/M8/feed-reads-on-mutations.sh     # exits 1 when every break is caught
```
