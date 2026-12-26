# Verification report: M8, task T9a: a platform's orders come in by file

| | |
|---|---|
| Milestone | M8 |
| Task | T9a, `docs/design/m8-shop-track.md`, section 27 |
| Cases | IMP-015 to IMP-019, SIM-022, SGP-008 |
| Date | 26 December 2026 |
| Base | `a2b360e` (main, what a shop gives away is judged) |
| Verdict | **Done.** Shown on the sources before the change. Every break was caught, 69 of 69. The whole check passes |

## What it is

A shop that sells on its own website exports its orders as a file: a row for each article, an order's rows under one name. `tql import` takes the file now, kind
`orders`. Each order becomes one sale in one event, with its shipping and the tax the platform states.

- **Nothing is booked twice.** The same file again, or Monday's file and then Monday to Tuesday's: an order the books hold is passed over. Also when the source is typed
  differently that day: it says which one to use.
- **What isn't a sale isn't booked:** unpaid, expired, or cancelled and given back in full before it came in. Each says why.
- **What the file can't prove is refused, whole:** prices without tax, orders in another currency, till sales of two shops in one file.
- **A question is asked once:** an order that doesn't add up, one that changed after it was booked, one of which money was given back that the books don't have.
- **Who applies a file reads what they would be warned of by hand,** order by order and counted: a manager is warned of what a clerk has to ask for, so a file
  somebody else prepared is no way round. It says who brought it in and who mapped it.
- **Less tax than the codes give,** stated by staff or an agent, waits for a person: at a counter no platform told a customer another tax.
- **Cancelled later and given back in full:** the refund of what is left, put back on the shelf if it had not been shipped.
- **A reversed order stays out,** until somebody says `again` and names the one it takes the place of.
- **Nothing of the buyers stays.** The file has each buyer's name, address, phone and e-mail. Once its orders are booked none of it is in any table: a test searches them all.
  While it is there, its cells are shown to who holds the class `personal`, and each look is logged.
- **An id is one order's.** A file whose ids a spreadsheet rounded is refused, and so is one id under two names, in the file or in the books.
- **A file with a fault goes on:** the order with the unknown article stays, the others are booked; put right, the file is applied again and what is done stays done.

## What it must do

37 service tests (`crates/ledgerd/tests/orders.rs`), each named after what it promises, on a file with all 78 columns of the platform's own header line, in its order.

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/T9a-orders.red.log` | on main's sources all 37 tests fail, each for want of the change: there is no such kind of import, and a sale takes no shipping |
| Green | `evidence/T9a-orders.green.log` | 420 pass, 0 fail: the 37, those of the older imports, sales, refunds, invoices, payouts, the till's rules, costs, tax lines and customers, and the units of the crates it changes |
| Breaks | `evidence/T9a-orders-breaks.red.log` | 69 of 69 caught; the tests pass again after them |
| The whole check | `evidence/T9a-orders-workspace.green.log` | `check: all passed`: 1,976 tests pass, none fails, 5 are ignored |

- **Written on paper three days before its first run.** That run found two errors of the compiler, one name with a blank that the mapping refused (`method.Shop Payments`,
  now `method.shop-payments`), and seven older tests that ask of each new input what it is.
- **A second reader found four faults after the first green run,** none of them by a test: what a manager is warned of was thrown away; the buyers' cells were
  shown and not logged, as if nobody's name were in them; ids rounded by a spreadsheet made many orders one; and a part given back was passed over in silence.
  Each has its tests and breaks now. So has a way round "goods that stayed away" that this change itself had opened, for shipping: it is taken out again.
- **The end-to-end practice** runs on Sales 1.5: 540 of 540 checks hold. In its first run one did not: it makes up a line of each command from the fields it can't do without, and a
  refund's line has none any more, as it is named by its article or by its number. The practice was mended, not the ledger.
- **Two gaps were found by the breaks:** that a question is not asked about an order that failed to be booked, and that an order which is done keeps its name.

## Not done

- **No real shop's file was read yet.** The columns and words are from the platform's help pages. A first shop's first file is to be looked at by a person before it is applied.
- **An article without a SKU is a fault.** Finding it by the platform's own id, and asking once for one nobody knows, comes next.
- **The marketplaces' files** (TikTok Shop, Shopee, Lazada) have other columns: each needs its form.
- **One file a shop:** the tills of two shops are two files.
- **An order paid in two ways** is a fault: the file doesn't say how much each was. So is one with a tip, which is no line of it.
- **Two shops in one file** are found by the column `Location` alone, as the platform calls it.
- **The order's name is the column the mapping says:** mapped to a buyer's name by mistake, that name would stay with the order.
- Payouts, refunds and the first day's stock by file are the next change.

## Run it again

```
scripts/capped cargo build -p ledgerd -p tql
scripts/capped cargo test -p ledgerd --test orders
verification/M8/T9a-orders-mutations.sh     # exits 1 when every break is caught
```
