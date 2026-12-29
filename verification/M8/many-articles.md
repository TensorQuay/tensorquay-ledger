# Verification report: M8, a shop with many articles and years of papers

| | |
|---|---|
| Milestone | M8 |
| Task | Two years of a shop with 20,000 articles |
| Cases | STK-044 to STK-047, IMP-030, SAL-014, SAL-015 |
| Date | 30 December 2026 |
| Base | ``d82bc55`` (main) |
| Verdict | **Done.** Red first on main's sources, every break caught, the shop's whole life runs, the whole check passes |

## What was wrong

The run of two years stopped on its first day: a shop with 20,000 articles couldn't receive a hundred new ones, and its nightly comparison went over the limit of ten seconds. Both looked for each article among all the others. So every function that reads articles, lines, balances or outside codes was called on that shop, and what it read was counted.

As the shop grew older, a second kind showed: a command that looks for its own two entries, or for one paper, and reads all there are to find them. So one command of each kind was run on a shop with 26,000 papers, by the real program, and what each statement read was taken from the database's own plans.

## What it does now

Tried by SQL on a copy of that shop, with 200,000 made-up sales, 842,000 lines and a platform's 50,000 codes laid beside. The machine was in use, so the times are rough; the rows aren't.

| Asked | When | before | now |
|---|---|---:|---:|
| The comparison of balances and lines | each night | 27 s | 1.3 s |
| What stands without a cost, of its own articles | after every sale | 8.2 s | 0.2 ms |
| The whole list of it | each night | 8.2 s | 0.01 s |
| Whether a hundred new articles moved before | each delivery with new articles | 5.1 s | 0.02 s |
| An order file of 5,000 lines | each page of it | 12.9 s | 0.5 s |
| 500 rows of a product file of 20,000 | each page of it | 8.8 s | 0.9 s |
| Where 1,000 articles have come in | a page of the first day's stock | 3.2 s | 0.02 s |
| The list of 2,000 items with their variants | when asked | 1.1 s | 0.3 s |

And with 26,000 papers and 53,000 entries, the whole command as its caller waits for it:

| Asked | before | now | What it read |
|---|---:|---:|---|
| `customer.get` | 520 ms | 5 ms (its statement) | every paper of the shop |
| `refund.record` | 79 ms | 29 ms | every paper three times, every entry four times |
| `refund.reverse` | 71 ms | 17 ms | every entry, every paper |
| `event.reverse` of a sale | 75 ms | 22 ms | every entry, every event |
| `stock.adjust`, `stockcount.post` | 59, 73 ms | 20, 18 ms | every entry |
| `invoice.void` | 69 ms | 18 ms | every entry |
| `document.get` | 18 ms | 8 ms | every entry, every event |
| The look for holds that are due | 3 ms | none | every entry, each time |

All of these grew with the shop's age.

- **Ten indexes** (core migration 0113): the lines of an account and an article, in place of the account's alone; the lines by which an article came in; the outside codes of a record; the variants of an item; a paper by its number in any letters; a customer's papers, and who was merged into them; a paper's entries; the holds; the night's checkpoints.
- **The event's own id is asked once** and not for each row, in four functions; `event.reverse` looks for its event by the key only, as it always took it. The entry that an undoing has just written is looked for by its key, not by the key's text: that read every entry of the shop. Undoing a sale among 749,000 entries took 105 ms and takes 23, with the same answer.
- **Two functions say how many rows they give,** a handful, so that the papers of a sale are looked up and not searched for.
- **A customer's record** asks for their papers first.
- **The comparison is laid together by one grouping,** all of it: balances, lines, what is promised, and what goods are worth.
- **What stands without a cost** the same way; after a sale only the sale's own articles are looked at. It is asked for each sale, by a job that reads the events in turn. In the run of two years, where the shop wrote about fifty events a second, that job stood 19,400 events behind on day 580; with this it worked off more than 56,000 in five minutes and ended with none left. And the receive guard goes from the article to its lines (stock migration 0017); the delivery it is asked about doesn't count as a movement before it, as its event isn't written yet.
- **What an article was bought for** is asked at a delivery, a refund and an undoing. Of an article sold 20,000 times and delivered 39 times, that read 20,180 lines and now reads 41, with the same answer.
- **Two functions that read a file** (sales migration 0017) lay their lists together by a key. The database no longer compiles them first: that took longer than running them.

**The answers are the same.** Old and new functions were run on one copy with trouble of every kind put in: 14,001 differences of the nightly comparison, 5,000 articles without a cost, 549 articles for the guard, 4,886 lines of an order file and six pages of a product file, all equal.

## Evidence

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/many-articles.red.log` | 6 fail on main's sources |
| Green | `evidence/many-articles.green.log` | 374 pass, none fails |
| Breaks | `evidence/many-articles-breaks-*.red.log` | 33 of 33 caught |
| Older breaks | `evidence/many-articles-older-*.red.log` | those over the functions that are restated: 30 of 30 caught |
| A shop's whole life | `evidence/many-articles-walk.green.log` | every step holds |
| The whole check | `evidence/many-articles-workspace.green.log` | `check: all passed`: 2,431 tests pass, none fails, 6 are ignored; 3,799 break anchors, each on one line |

## Not done

- **The nightly comparison and what stands without a cost** compare lists that no count of rows sees, so each has a test by the clock with a wide margin.
- **The index of merged customers** has no test: a test shop has few of them.
- **Erasing a person** reads every event and paper, 0.3 s here: it must look everywhere.
- **Two joins of the file functions and the compiling have no test of their own:** they cost time, not rows, and a test by the clock would fail on a busy machine. That their answers are right is tested.
- **The comparison still reads every line of the shop:** 1.3 s for 842,000. It grows with the years, not with the articles.
- **What is running low** is asked after each movement of stock for every reorder point: 0.5 s with 20,000 of them.
- **Each page of a product file reads the whole file:** 0.9 s for 20,000 rows, forty times.
- **The reports** weren't part of this.

## Run it again

```
scripts/capped cargo test -p ledger-kernel --test valuation
scripts/capped cargo test -p ledgerd --test receive_guard --test platform_files --test till_guard
verification/M8/many-articles-mutations.sh
```
