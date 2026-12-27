# Verification report: M8, Singapore's pack, the registration for GST, and two pages for a shop's first days

| | |
|---|---|
| Milestone | M8 |
| Task | A shop in Singapore starts with its country's pack, says whether it is registered for GST, and follows a page from an empty ledger to its first evening |
| Cases | SGP-001, 003, 005, 007, 010; section 26 of the design, as built in 26.7 |
| Date | 27 December 2026 |
| Base | `39c14e3` (main, a report of one day). What was run on an earlier main says so in the table |
| Verdict | **Done.** Red first, every break caught, the practice shop runs, the whole check passes. No accountant has reviewed the pack |

## What it is

- **`packs/country/sg-1.0.toml`:** GST by date (7, 8, 9 %), the tax codes, the accounts and the rounding. Every rate, code and setting of tax stands under the tax authority's own words, with
  the page and the day it was read. **1.1 adds the registration.**
- **Not registered, a line needs no tax code,** at the counter, on an invoice and in a platform's file. Every other code is refused, with the day the registration begins if one is set.
- **Registered, each line names its code,** and the registration needs its number, which can't be taken away while it holds.
- **GST is rounded once for the document,** the tax authority's subtotal method: its own example, three pens at 1.28, comes to 4.19.
- **A shop registered for years starts today:** the setting may begin on a past day until the first paper with a tax code stands on it or after it. Afterwards the refusal names that paper and the first free day.
- **Nobody said it yet:** all is as before. An upgrade takes GST from no shop that charges it.
- **A pack for tests says that it is one,** and the country's own pack is refused beside it.
- **Two pages:** [A shop's first day](../../docs/SHOP-DAY.md) and [An online shop's first day](../../docs/SHOP-ONLINE.md).

**No accountant has reviewed the pack.** `pack.list` says so until the pack's own file names who did.

## The acceptance

`scripts/end-to-end` runs every command of both pages, 35 each, in their order, each page in a shop of its own that has nothing yet. The sums were made by hand from the pages:

| | A shop's first day | An online shop |
|---|---|---|
| Cash | 200 + 109 + 198 - 99 + 99 = **507.00** | |
| Bank | 3,000 + 218 = **3,218.00** | 1,500 + 173.45 = **1,673.45** |
| Sales | **525.00** | **246.00** |
| The platform still owes | | **64.00** |
| Fees | | **8.55** |
| Goods on the shelf, at cost | | **342.00** |
| GST | **0.00** | **0.00** |

## Evidence

| | What | Result |
|---|---|---|
| Red, the first run: no pack with a setting could be installed | `evidence/sg-pack.red.log` (on `ec945c0`) | fails, exit 101 |
| Red, before the second reading's changes | `evidence/sg-pack-read.red.log` (on `e523b82`) | fails, exit 101 |
| Every test, to its end | `evidence/sg-pack.green.log` | 2,154 passed, 0 failed, 5 ignored |
| The whole check | `evidence/sg-pack-workspace.green.log` | passed: 2,182 tests (some run in more than one build), and apart from them 115 tool checks |
| The practice shop and both pages, `--draft` | `evidence/sg-pack-walk.green.log` | 628 of 628 |
| Breaks | `evidence/sg-pack-breaks.red.log` | 42 caught, 0 missed or not run |
| Older breaks: settings | `evidence/sg-pack-older-T3-sections.red.log` | 5 of 5 |
| Older breaks: the sale | `evidence/sg-pack-older-T5a-sale.red.log` | 10 of 10 |
| Older breaks: the tax lines | `evidence/sg-pack-older-tax-lines.red.log` | 13 of 13 |

Four series of older breaks were run on `e523b82` and not again on this base. Their texts are still found, each on one line:

| | What | Result |
|---|---|---|
| A setting taken back | `evidence/sg-pack-older-setting-unset.red.log` | 16 of 16 |
| Invoices | `evidence/sg-pack-older-T5b-invoices.red.log` | 4 of 4 |
| Payouts | `evidence/sg-pack-older-T5d-payouts.red.log` | 19 of 19 |
| Orders | `evidence/sg-pack-older-T9a-orders.red.log` | 2 of 2 |


## What the first runs found

- **No pack with a setting could be installed:** a name in migration 0097 (then 0095) the database doesn't know. The tests were written before anything could be built, and twelve of them were wrong themselves. The code was
  right in those, and none was made to ask for less.
- **An order on which the platform charged GST for a shop that isn't registered** is left out, and says why. The test had expected a question.
- **A value said for a later day was lost** when it held already, and was then not there when the value of before was taken back. A test of an earlier change found it (`a_value_is_taken_back_from_a_day_on`). For a day to come it is "no change" now only when it was said for that very day.
- **A blank registration number** never comes as far as the database: a second check for it was taken out.

## What the second reading found

The tax authority's eight pages were read in full, and seven shops were tried. The registration held; four things around it did not:

- **The rounding we had as the default is neither of the authority's two methods.** Rounded by the line, three pens on one line are 0.35, and its item-by-item method has 0.36. The default is now the subtotal method.
- **"No tax to claim" was too much said.** GST paid before the registration may be claimed in the first return, under conditions. The ledger still shows it as not claimable, and the manual says so.
- **Our papers don't show the GST number,** and nobody was told. The manual and the page for the first day now say it.
- **The set-up gave a command that was refused:** it left out the day, and didn't say that the value is true or false.

And three smaller ones: who isn't registered could sell under `ZR`, `ES` and `OS`, the number could be taken from a registered business, and a refusal offered it a code that is refused next. The tests for these were written first; seven failed (`sg-pack-read.red`). The first green run after it had three failures, all in older tests that took rounding by the line for granted; they now say what they mean. The whole check then asked what the new date in `pack.begin` means (`every_date_of_a_command_is_known`): it is the day an accountant reviewed the pack, and it is listed as such. All the other tests were then run to the end: one more old one asked that a line without a tax code is invalid input; it is refused now, with the words that name the setting.

## Not done

- **The GST number on receipts and invoices, and the tax invoice:** the next change, before any registered shop begins.
- **GST by the item,** each pen rounded for itself: not built.
- **GST paid before the registration:** not worked out.
- **A refund after the registration ended** carries the tax of its sale and stands on its own day, after the last return. Where it belongs is a question for an accountant.

- **Reviewed by an accountant:** no.
- **The GST return, cash rounding, GST on goods received:** each a change of its own.
- **A registration that begins before papers that stand** can't be set. It is settled with the tax authority, outside the ledger.
- **The pages were run on the draft of the practice shop,** not on a real install: that needs an image built. The same steps are listed for it.
- **Whether the tax authority's pages still say what is quoted** is asked by `verification/M8/sg-pack/quotations.py`, by hand before a release: it needs the network. On 27 December all 55 stood.

## Run it again

```
scripts/capped cargo test -p ledgerd --test singapore --test registered --test orders
scripts/end-to-end --draft
verification/M8/sg-pack-mutations.sh     # exits 1 when every break is caught
```
