# Verification report: M8: some weeks of an online shop, by the files its platform writes

| | |
|---|---|
| Milestone | M8 |
| Task | T10a and T10b: the world `shop-online`, and the shop brought in by its files (design, sections 3.7 and 9.2) |
| Cases | SIM-019 to SIM-023 |
| Date | 28 December 2026 |
| Base | ``bdf4346`` (main) |
| Verdict | **Done.** Red first on main's sources, every break caught, the shop's whole life runs, the whole check passes |

## What it is

A made-up platform has its own records: products, orders, refunds, payouts. From them the simulator writes what a shop downloads each week, in the platform's own columns, and works out **what a ledger that read those files must hold.** The key comes from the records, never from a file and never from the ledger.

The test is an owner's morning: each file is uploaded, mapped as proposed, looked at and applied, with `tql`. At each week's end it compares, to the cent and the piece:

- every account: sales, GST, what the platform still owes, the bank, its fees, stock, the cost of goods, what the first goods were worth; and that no other account has money on it;
- every shelf;
- what was sold on each day;
- how many orders were booked, and how many of them have no day of sending, those that were cancelled among them;
- which orders are refused the first time, as their goods are still on their way back;
- what a person is asked, by its order, and that nothing else is open but for payouts (see "Not done").

**Three shops, six weeks each:** one not registered for GST, one registered, and one that sells on when its shelf is empty. Each week's file of orders overlaps the weeks before, and each file comes twice.

## What happens in it, as it does

Orders not paid, or paid a day later; cancelled before the file was read and after; a discount on a line and on a whole order; a refund with the goods back on the shelf and without; one piece of two sent back; five dollars given back for a late parcel; a parcel sent in part; a total that doesn't add up; a product that is new in the third week; most articles without a number of their own; payouts still on their way.

## What it found in the ledger, before it held

| | |
|---|---|
| An order refused as its goods weren't there yet was refused for ever, also once they had come | mended, `row-tried-again.md` |
| Each known order of a file read every order of the shop: in the fourth week the file could not be applied any more | mended, `known-orders.md` |
| An order cancelled before any file had it is never booked, but its charge and its refund stand in a payout. A person is asked to bring in its file, which changes nothing: the two come to nothing | open, see "Not done" |
| The platform lists the newest order first. What one buyer sent back and the next one bought is refused in the first pass, as the refund stands in another file | the same files once more, and it is booked. The key says which orders wait; the test holds that no other does, and none after the second time |

## Evidence

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/online-world.red.log` | 3 fail on main's sources |
| Green | `evidence/online-world.green.log` | 206 pass, none fails |
| Breaks | `evidence/online-world-breaks-*.red.log` | 13 of 13 caught |
| A shop's whole life | `evidence/online-world-walk.green.log` | every step holds |
| The whole check | `evidence/online-world-workspace.green.log` | `check: all passed`: 2,294 tests pass, none fails, 5 are ignored; 3,462 break anchors, each on one line |

## Not done

- **A payout with an order that was cancelled before any file had it** leaves a question nobody can answer. The world leaves the questions about payouts out until that is mended.
- **It is our platform, not a real one.** The columns are as their makers describe them. That a real shop's files are read is known when one is.
- **The order of the files matters to the average cost,** as in any ledger that books what it is told when it is told. The key books in the ledger's order.
- **No report counts the orders not shipped.** The books keep the day of each; the platform itself shows what waits.
- **One place, one currency, no stock counts;** goods bought are entered by hand.
- **The goods bought have no day of their own:** they are entered as of today, after the sales. What a delivery of an earlier day does to the cost is tested elsewhere (`cost-on-its-day.md`), not here.
- **Three rules are copied from the ledger into the key:** the newest order first, the second time, and the code made for an article without a number. Were one of them wrong in the ledger, this world would agree with it.
- **A refund of a part of an order that had a discount on the whole** isn't planted: its share is the shop's to say.

## Run it again

```
cargo build -p tql -p ledger-sim && scripts/capped cargo test -p ledger-sim --test platform
scripts/capped cargo test -p ledgerd --test online_world
ledger-sim export --out <folder> --seed 1 [--products 60 --weeks 8 --orders 20 --taxed --oversells]    # the files, to look at
verification/M8/online-world-mutations.sh     # exits 1 when every break is caught
```
