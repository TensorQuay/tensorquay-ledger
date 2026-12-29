# Verification report: M8: goods on their way

| | |
|---|---|
| Milestone | M8 |
| Task | Goods sent to another shop and never taken in stood on their way for ever, and nobody was told; what went to the wrong shop could not be called back |
| Cases | STK-040 to STK-043 |
| Date | 29 December 2026 |
| Base | ``296a493`` (main) |
| Verdict | PASS |

## What it does

- **After 7 days it is a task of the shop the goods were going to,** which names what is still missing. The night's check opens it, once, and closes it when the goods arrived or were written off. The owner may set another number of days (`stock.transit_days`).
- **Closed by hand while some are missing, it rests** as many days and comes again.
- **More than ten late ones for one shop are one task,** that shop's, as on the first night after an upgrade. It says how many and which is the oldest; `tql stock late` lists them. Another shop's people don't find it.
- **The older tests moved along:** the job reads four things of stock now, not three; and the test that tries every command's example takes a new key now and then, as one key that tries thirty commands it may not use is made to wait.
- **`tql stock move --of SM-000012 --to LOC-BUGIS` takes the goods in there.** Until now the `--to` was dropped without a word, and they came in where they had been sent. The answer names the place they were meant for.
- **Who may:** who sees the transfer, so who sent it or who waits for it, and may take goods in at the place named. Another shop that guesses a number is told that there is no such move.
- **What is said beside the transfer and does nothing is refused:** where it left, the way it came, and the place for goods on their way as where it ends.

The stock module's migration 0016, its registry version 10, version 1.6 of the stock pack.

## Evidence

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/on-their-way.red.log` | 4 fail on main's sources |
| Green | `evidence/on-their-way.green.log` | 429 pass, none fails |
| Breaks | `evidence/on-their-way-breaks-*.red.log` | 25 of 25 caught |
| Older breaks | `evidence/on-their-way-older-*.red.log` | narrowed, see below: 8 of 8 caught |
| A shop's whole life | `evidence/on-their-way-walk.green.log` | every step holds |
| The whole check | `evidence/on-their-way-workspace.green.log` | `check: all passed`: 2,415 tests pass, none fails, 6 are ignored; 3,738 break anchors, each on one line |

**The older breaks were narrowed.** A break is run again when the text it breaks stands on a line this change wrote, or at most four lines from one: 4 of 25 in T4-stock, 3 of 8 in low-on-sales, 1 of 31 in small-door.

## Not done

- **Nobody tells the shop the goods were meant for** that they were taken in elsewhere. It finds the paper under its documents, and its task closes in the night.
- **An arrival isn't undone.** `event.reverse` refuses it and speaks of a command of its own, which there isn't. A plain move sends the goods on; the operator notes say so.
- **A task says what was missing on the night it was opened.** `tql stock late` says what is missing now.

## Run it again

```
scripts/capped cargo test -p ledgerd --test late
verification/M8/on-their-way-mutations.sh     # exits 1 when every break is caught
```
