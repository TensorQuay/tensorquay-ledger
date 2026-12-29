# Verification report: M8 task 7a: the GST of goods received

| | |
|---|---|
| Milestone | M8 |
| Task | T7a, change 5: a registered shop that buys stock could not claim its GST, and one that isn't registered had to add it by hand |
| Cases | SGP-006, SGP-011, SGP-012 |
| Date | 29 December 2026 |
| Base | ``1608aa4`` (main) |
| Verdict | PASS |

## What it does

A line of `stock.receive` may name the tax code of what the supplier charged. The cost is typed before tax; the tax comes on top, at the rate of the day the goods came.

- **Claimed** by who is registered on that day, where the code may be claimed: boxes 5 and 7 of the return. The goods cost what they cost.
- **Else it is part of the cost.** What is owed to the supplier has it either way.
- **Rounded once for each code of a delivery,** as an invoice adds it up, and spread over its lines.
- **A receipt that names no code is as it was,** and the return counts it.
- **The papers behind box 5 name the supplier,** to compare with the invoices: the code, and an organisation's name. A person's name only to who may read personal details, and that read is logged.
- **An undoing knows the whole cost.** What was paid for a unit has the unclaimed tax in it; without that, undoing a sale would take the tax out of what the goods are worth.
- **A delivery that settles earlier sales is claimed once:** the settling has no paper.
- **The tax and what is owed tell the cost,** and so do the paper's lines and total now. The answers leave them out for who may not read costs. The reads that show the paper itself (`document.get`, `document.render`,
  the reports by tax, `taxreturn.get`) are the books': no shipped role reads those without reading costs. The net over every command and read, `nobody_without_the_class_is_told_a_cost`, has such receipts in it, and looks for
  their tax and totals.

Core migration 0109, stock's registry version 8.

## Evidence

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/T7a5-goods-gst.red.log` | 14 fail on main's sources |
| Green | `evidence/T7a5-goods-gst.green.log` | 428 pass, none fails |
| Breaks | `evidence/T7a5-goods-gst-breaks-*.red.log` | 26 of 26 caught |
| Older breaks | `evidence/T7a5-goods-gst-older-*.red.log` | narrowed, see below: 19 of 19 caught |
| A shop's whole life | `evidence/T7a5-goods-gst-walk.green.log` | every step holds |
| The whole check | `evidence/T7a5-goods-gst-workspace.green.log` | `check: all passed`: 2,381 tests pass, none fails, 6 are ignored; 3,632 break anchors, each on one line |

**The older breaks were narrowed.** A break is run again when the text it breaks stands on a line this change wrote, or at most four lines from one: 5 of 25 in T4-stock, 6 of 17 in earlier-delivery, 3 of 18 in undone-goods,
2 of 32 in costs-in-answers, 3 of 46 in T7a4-gst-return. Thirteen of them are made in 0109 now, where the functions they break are restated.

## Not done

- **A role of the business's own that reads the journal and not costs** can work a cost out of these reads, as it could from the journal before. OPERATING says so.
- **The supplier's own figure,** where its invoice is a cent off, is put right by hand.
- **The tax invoice's date and number** aren't asked: the day the goods came counts.
- **GST on imports, goods sent back to a supplier,** and paying back what was claimed on a bill unpaid for twelve months.

## Run it again

```
scripts/capped cargo test -p ledgerd --test gst_return
verification/M8/T7a5-goods-gst-mutations.sh     # exits 1 when every break is caught
```
