# Verification report: M8 task 7a: the tax invoice of goods received

| | |
|---|---|
| Milestone | M8 |
| Task | T7a, change 6: GST on goods was claimed on the day they came, and it belongs to the day on the supplier's tax invoice |
| Case | SGP-013 |
| Date | 29 December 2026 |
| Base | ``f48bece`` (main) |
| Verdict | PASS |

## What it does

The tax authority: "You should claim input tax in the accounting period corresponding to the date shown on the tax invoice or import permit" (IRAS, "Claim Input Tax in the Correct Accounting Period", last updated 24 June 2026).

- **`stock.receive` takes the invoice's number and day,** both or neither. **`stock.invoice` says them later,** or puts them right: the last one holds. No money moves.
- **The return goes by the invoice's day.** The rate stays that of the day the goods came.
- **An undoing** counts on its own day, or on the invoice's where that is later: a claim never goes back before it came.
- **A receipt without an invoice's day counts on the day the goods came, as before,** and the return names it under "Look at this before you file", with the command.
- **Warned of, never refused:** the same number of the same supplier, or of one merged into it, on another receipt; a tax that moves to another month, which a return filed already may have; an invoice of before the registration, whose tax no return has.
- **Who files reads of a tax that moved, too,** not only who typed the invoice: the return names a receipt whose tax counted on a day outside it until the invoice was said, when that day's month was over, with its number and that day.
- **`taxreturn.get --box 5`** shows the invoice's number and day beside the supplier.
- **A receipt of a shop out of reach** isn't found, as with every other paper.

- **Under the audit chain:** the day decides in which return a tax stands, so whoever changes, puts in or takes out a row of the table directly is found by `tql audit verify` and by the nightly check, at its event. An event that wrote no tax invoice
  keeps the digest it had: a shop of before stays as sound as it was.

Core migration 0111, the stock module's 0015, stock's registry version 9.

## Evidence

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/T7a6-tax-invoice.red.log` | 11 fail on main's sources |
| Green | `evidence/T7a6-tax-invoice.green.log` | 488 pass, none fails |
| Breaks | `evidence/T7a6-tax-invoice-breaks-*.red.log` | 35 of 35 caught |
| Older breaks | `evidence/T7a6-tax-invoice-older-*.red.log` | narrowed, see below: 37 of 37 caught |
| A shop's whole life | `evidence/T7a6-tax-invoice-walk.green.log` | every step holds |
| The whole check | `evidence/T7a6-tax-invoice-workspace.green.log` | `check: all passed`: 2,401 tests pass, none fails, 6 are ignored; 3,693 break anchors, each on one line |

**The older breaks were narrowed.** A break is run again when the text it breaks stands on a line this change wrote, or at most four lines from one: 17 of 49 in chain-whole, 13 of 17 in tax-lines, 5 of 46 in T7a4-gst-return, 1 of 42 in sg-pack, 1 of 22 in
stock-open. The view and the two functions of the chain they break are restated in 0111.

## Not done

- **Several invoices for one receipt,** and import permits.
- **A rate that changed between the goods and their invoice:** the rate is that of the day the goods came.
- **A platform's fee** counts on the day of its payout.
- **What was filed isn't known,** so a tax that moves is named whether or not its return was filed.
- **An invoice of another month is worked out for each question:** a test holds it to 20 rows read, with ten thousand of them in the books. The time wasn't measured. Each event asks the chain one short question more.

## Run it again

```
scripts/capped cargo test -p ledgerd --test gst_return --test chain_whole
verification/M8/T7a6-tax-invoice-mutations.sh     # exits 1 when every break is caught
```
