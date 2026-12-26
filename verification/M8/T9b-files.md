# Verification report: M8, task T9b: a platform's payouts, refunds and first stock come in by file

| | |
|---|---|
| Milestone | M8 |
| Task | T9b, `docs/design/m8-shop-track.md`, section 30 |
| Cases | SAL-012 by file, IMP-020, SIM-019, SIM-021 |
| Date | 26 December 2026 |
| Base | `9572f9e` (main, a platform's orders by file) |
| Verdict | **Done.** Shown on the sources before the change. Every break was caught, 55 of 55. The whole check passes |

## What it is

Beside its orders (T9a) a web shop has three more files. `tql import` takes them:

- **Payouts** (`payout_transactions`): each transfer of the platform to the bank, with its sales, its refunds and its fees. A payout seen twice is taken once; with other figures it is a
  fault. Rows whose order the books don't have are named, and one task for each payout asks for them until the orders come.
- **Refunds** (`refunds`), in Ledger's own documented form: the platform exports no file that says which goods came back.
- **The first day's stock** (`stock_levels` and `stock_costs`): what lies on the shelf, and what it cost. Units whose cost isn't known yet are put in without one, and get it when the
  second file comes.

**What was given back is asked about once.** The orders file says how much, the payout says when, neither says which goods. One question for a sale, fed by both files,
closes by itself when the books have what the platform says.

## What it must do

28 service tests (`crates/ledgerd/tests/platform_files.rs`), each named after what it promises.

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/T9b-files.red.log` | on main's sources all 24 tests of the time fail, each for want of the change: there are no such kinds of import. Four more came after the first breaks and a second reader |
| Green | `evidence/T9b-files.green.log` | 358 pass, 0 fail: the 28, those of the orders, payouts, refunds, sales, stock, imports and costs, and the units of the crates it changes |
| Breaks | `evidence/T9b-files-breaks.red.log` | 55 of 55 caught; the tests pass again after them. In the first series three went unnoticed: a question that was closed, one about a missing cost, and a later file that has the cost. The code was right; the tests ask it now |
| The whole check | `evidence/T9b-files-workspace.green.log` | `check: all passed`: 2,007 tests pass, none fails, 5 are ignored |

- **Written on paper three days before its first run,** in which all of its tests passed.
- **A reader then found what no test asked:** stock could be opened "on its way" between two shops, where nothing ever takes it in; a second inventory file was refused five hundred
  times with the advice to give a cost; a list made by hand was refused for a column nobody has; and a manager read the figures of another shop's order. Each has its test and break now.

- **A second reader of the refunds and payouts found three ways to book or lose money without a word,** none of them by a test: another refund under an id that was taken was passed over as a
  duplicate; a refund recorded by hand was booked again by the list, and a payout by hand again by the file. Each has its test and its breaks now.
- **The end-to-end practice:** 540 of 540 checks hold.

## Not done

- **No real shop's file was read yet.** Columns and words are from the platform's help pages. How a day is written in a payouts file is not shown there: only `2026-01-10` is read, any
  other way is a fault.
- **The GST column of a payouts file is not read,** and the preview says so: the fee's GST is worked out from its tax code.
- **A platform that corrects a refund downwards** leaves the sale's question open until the owner closes it: the highest figure it ever said counts.
- **Forty refunds in one file are one press for a manager.** Each line says what it would be warned of by hand; no rule stops a manager, as at the counter.
- **Two exports pasted into one file** double every row of a payout; only the net beside your bank shows it.
- **Money the books gave back through the platform and the platform never did** is asked by nobody.
- **A payout undone by `event reverse`** brings its sales' questions up to date with the next file or refund, not at once.

## Run it again

```
scripts/capped cargo build -p ledgerd -p tql
scripts/capped cargo test -p ledgerd --test platform_files --test orders
verification/M8/T9b-files-mutations.sh     # exits 1 when every break is caught
```
