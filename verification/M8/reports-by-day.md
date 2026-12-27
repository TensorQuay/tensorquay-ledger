# Verification report: M8: a report of one day costs what that day costs

| | |
|---|---|
| Milestone | M8 |
| Task | what the busy shop showed (task 10a, `ledger-sim run-world`) |
| Cases | RPT-023 (`tests/reports.rs` of ledger-control and ledger-gate, `src/exports.rs`, `crates/ledgerd/tests/purchases.rs`) |
| Date | 27 December 2026 |
| Base | `d3b93ad` (main) |
| Verdict | **Done.** Red first, every break caught, measured on 130 days of a busy shop, the practice shop runs, the whole check passes |

## What was wrong

**A report of one day read every entry since the beginning.** A row's day is its moment in the business's time zone, worked out for each row, and no index has it. In a shop of 500 sales a day the money of one day took 0.3 seconds after ten days and **5.4 after 130**, with 70,000 sales. At about 250 days it would have passed the ten seconds a statement may take, and the report would have failed. A shop of thirty sales a day would have met it after some years.

## What it does now

- **The question sets a bound on the moments beside its days,** two days wider at each end, more than any two time zones lie apart. The days still decide; the bound spares the reading.
- **An index on the moment** for entries, and one for documents (a customer's purchases).
- **Everywhere the same bound:** the journal, the tax lines of a GST return and a customer's purchases; the page's second question, whether anything stands before its first day; and the accountant's file of a month.
- A view says that it gives the moment by having the column, asked of the view itself each time. Nothing is kept beside it that could be out of date.

**The form of the bound matters.** The views are security barriers: a condition goes below one only if its operator is known to leak nothing. `timestamptz >= timestamptz` is; `timestamptz >= date` is not, and the first try with it read everything as before.

## Measured

The same database, 141,548 entries and 713,000 lines, one reader, the view as it is shipped:

| Question | Before | Now |
|---|---|---|
| The money of one day | 5.4 s | 0.04 s |
| The goods of one day, by article | 0.7 s | 0.03 s |
| The money of each day of a month | 5.4 s | 0.26 s |

The two years of the busy shop (`run-world`) run with this change; its report says how it went.

## Red, green, breaks

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/reports-by-day.red.log` | the builder's test, two of the gate's three and the modules' fail on main's sources; that a day's edges are right already held there, and must go on |
| Green | `evidence/reports-by-day.green.log` | 177 pass, none fails: the reports', the fields', the saved ones', the purchases', the tax lines', the pages' |
| Breaks | `evidence/reports-by-day-breaks.red.log` | 9 of 9 caught. In the first series two of seven were not: a test looked for the index by its name and not for what it was searched by, and nothing asked whether the gate's own question carries the bound. The page's second question and the accountant's file were a second reader's finds |
| Older breaks | `evidence/reports-by-day-older.red.log` | the 47 of eight lists whose text stands in a new place (`reports-by-day-older.sh`): 47 of 47 caught |
| The whole check | `evidence/reports-by-day-workspace.green.log` | `check: all passed`: 2,142 tests pass, none fails, 5 are ignored; 3,233 break anchors, each on one line |

## Not done

- **What has no first day still reads everything:** "Stock on hand", what each account holds as of a day, and **sell-through and weeks of cover**, which count what was there before. 1.7 seconds at this size, so a shop as busy as this one would meet the ten seconds after about two years. It needs sums that are kept, which is a change of its own.
- One customer's purchases are looked for among all papers of the shop.
- An index is one more thing to write at each entry: about 30 bytes, and one look at a tree that grows at its end; what it costs a sale is measured with the two years

Making the two indexes at an upgrade took 0.05 and 0.03 seconds on 141,548 entries and 70,774 papers; writing waits that long.

## Run it again

```
cargo test -p ledger-control --test reports rpt_023 && cargo test -p ledger-gate --test reports rpt_023
verification/M8/reports-by-day-mutations.sh     # exits 1 when every break is caught
```
