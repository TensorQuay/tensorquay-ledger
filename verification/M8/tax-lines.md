# Verification report: M8, task T7a: what a tax return is made of

| | |
|---|---|
| Milestone | M8 |
| Task | T7a, change 4, the core's part: the report subject `tax_line` (`docs/design/m8-shop-track.md`, section 26.2) |
| Cases | SGP-001's ground; the boxes themselves come with the Singapore pack |
| Date | 26 December 2026 |
| Base | `6a3739e` (main, a shop closes empty). Red, green and breaks were taken on `8e172d6`, one commit before; the whole check on this one |
| Verdict | **Done.** Red first, every break caught, the whole check passes |

## What it is

The journal says how much tax was booked, not on what. A GST return asks for the value of what was sold at each rate, and for the tax on it. The new subject
has one row for each line of a paper that names a tax code: its value before tax, its tax, its code, its side (sold or bought), whether the tax is claimed,
the paper, its day and its shop. Measures: `tax_value`, `tax_amount`, `tax_gross`, `tax_line_count`.

**A return that was handed in does not change afterwards.** An invoice of March that is voided in April stays in March's figures and is taken from April's: what is
undone stands again with its signs turned, on the day it was undone, as the books have it. The design said "invoices not voided", which would have changed
March after it was filed; section 26.2 is corrected.

**A tax code on papers keeps its meaning:** whether its tax is claimed, and whether it is for sales or purchases. Defined anew, it would have moved past months from
box to box. A new treatment gets a new code.

## What it must do

| Promise | Tests (`ledgerd`, `tax_lines`) |
|---|---|
| each line with its code, value and tax | `each_line_has_its_code_its_value_and_its_tax` |
| a filed month stays: voided, undone and refunded later | `a_filed_month_stays` |
| a part given back takes its part, to the cent in the end | `a_part_refund_takes_its_part` |
| a payout's fee is a purchase; a quote and a payment are nothing | `a_fee_is_a_purchase_and_a_quote_is_nothing` |
| a shop's manager reads the shop's lines | `a_shop_s_lines_are_its_own` |
| a code on papers keeps its meaning | `a_code_on_papers_keeps_its_meaning` |
| **for every month the tax of the lines is what the tax accounts moved** | asked at the end of each of them |
| every business has the subject, also one that exists already | `the_model_comes_with_the_business_and_the_service_cannot_write_it` (`ledger-gate`), the migration run |

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/tax-lines.red.log` | without the migration all 6 tests fail |
| Green | `evidence/tax-lines.green.log` | 24 pass: the 6, those of the reports, and those that count the migrations |
| Breaks | `evidence/tax-lines-breaks.red.log` | 17 of 17 caught; the tests pass again after them |
| The whole check | `evidence/tax-lines-workspace.green.log` | `check: all passed`, on main: 1,894 tests pass, none fails, 5 are ignored; 2,786 break anchors, each on one line. The practice shop: 538 of 538 |

**By a second person, by hand:** a quarter worked out on paper came out of the view to the cent (output tax 9.70, a fee's 0.27, a voided invoice as two rows that
are 0 together). That a tax code could be defined anew under filed months was found there too. **The time:** 73,000 sales of two lines each, a busy shop's year, by code in 0.8 s,
one month in 0.6 s.

## Not done

- **The boxes, the return's report and its words** are the Singapore pack's.
- **Goods received carry no tax code yet;** their rows come with the task that gives them one.
- **A journal by hand on a tax account** has no paper, so it is in no row. The return's report will name the difference.
- **Who may see only what they made** sees their own sale and not its undoing by somebody else, as in the journal's reports. Staff ask no reports.
- **One month reads as long as a year,** nearly: every money entry is looked at first.

## Run it again

```
scripts/capped cargo build -p ledgerd -p tql
scripts/capped cargo test -p ledgerd --test tax_lines
verification/M8/tax-lines-mutations.sh     # exits 1 when every break is caught
```
