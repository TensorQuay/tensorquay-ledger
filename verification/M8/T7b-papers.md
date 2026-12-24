# Verification report: M8: an invoice, a receipt and a refund for every shop

| | |
|---|---|
| Milestone | M8 |
| Task | 7b, first part: the papers a shop gives its customer, in any country (design `m8-shop-track.md`, section 28) |
| Cases | the tests below (`crates/ledgerd/tests/papers.rs`, `crates/ledger-services/src/exports/printed.rs`, `crates/ledger-gate/tests/modules.rs`) |
| Date | 24 December 2026 |
| Base | `febcd21` (main, a list of what waits for you) |
| Verdict | **Done.** Red first on main's sources, every break caught, the whole check passes |

## What was wrong

1. **A sale had no receipt, and a refund no paper.** Without a country's pack, a sale, an invoice and a refund printed as the
   bookkeeper's voucher: accounts, debits and credits.
2. **No line said what was sold.** A paper by a template left the description empty: a sale takes none, and nothing looked up the item.
3. **An invoice didn't say when it is due,** nor which money its total is in, nor who sells.
4. **The figures couldn't be added up:** a discount on the whole order was printed nowhere, so 1 x 100.00 with 10.00 off the order said 90.00.
5. **A voided invoice printed as a good one.**

## What was changed (Sales pack 1.2, Sales module's migration 0007; no core migration, no command or read changes)

- **Three plain papers in the Sales pack:** invoice, receipt, refund. They come last: a country's own that holds is taken first. They never say
  "tax invoice" and give no registration number.
- **What was sold, in words:** the item's name on the document's day, then its size and colour. Only fields that everybody may read go
  on a paper, whoever prints it.
- **Whoever holds the paper can add it up:** a line is its quantity x its price, less a discount said under it; the lines make the
  subtotal; that less the order's discount is the total. With prices before tax the lines are before it, and the tax is added below.
  A refund's line is what was given back, its share of the order's discount said at the line. The books don't change.
- **A receipt says how it was paid,** a line for each payment. An exchange's doesn't: it was paid with goods too.
- "Tax included" is there only where some was charged, and under the total, as it isn't part of the sum. The total says its currency.
- **When an invoice is due** comes from the Sales module, by a new part of the seam, as does how a sale was paid: a module may print
  fields of its own documents, under its own name only.
- **A refund names what it gives back,** with its day, for whoever may see the refund.
- **VOID or REVERSED with the day** on one that no longer stands.
- **The page reads as an invoice:** seller, title, customer, a ruled table with amounts under each other and their thousands apart, each page
  with its heads, and the totals always with the last line. The text form comes from the same parts, its amounts without commas.
- The agent's skill says "approved" only when `approval get` says so.

## What it must do

| Promise | Tests |
|---|---|
| the three papers without a country's pack, and no word of tax where none is charged | `a_shop_without_a_country_pack` |
| each line in the words of its day; a field not public stays off | `every_line_says_what_it_is` |
| the country's template first; its pack removed, the plain one again | `the_country_comes_first` |
| the day due: given, by the terms, or none | `due_on_is_printed` |
| each paper is added up from its own words, by a function that knows nothing of the books | every paper of `papers.rs`; `the_figures_of_a_paper_add_up`, `every_refund_of_a_discounted_order_adds_up`; in `templates.rs` `a_paper_adds_up_before_tax`, `a_paper_adds_up_with_the_tax_in_the_price`, `a_refund_says_its_share_at_the_line` |
| how it was paid | `a_receipt_says_how_it_was_paid` |
| void on text and page | `a_voided_invoice_says_so`, `a_voided_invoice_says_so_on_its_page` |
| what a refund gives back, also for a reader who no longer finds the sale | `a_refund_names_what_it_gives_back` |
| the page: order, edges, heads, nothing cut, neither the totals nor the closing words alone, for 25 to 65 lines | `the_page_reads_as_an_invoice`, `long_names_and_forty_lines`, `a_long_sku_leaves_the_description_its_room`, `thousands_stand_apart_on_the_page_only` |
| a character no font has refuses the paper, naming its script | `a_name_the_fonts_cannot_show_refuses_the_paper` |
| a module prints under its own name only | `a_module_prints_under_its_own_name` |

## Not done

- **Tax invoices and credit notes for a GST-registered business in Singapore:** the country's pack, the task's second part.
- **A variant's size and colour are today's.** The item's name is that day's; a colour corrected later prints corrected on old papers.
- **A reader without the right to personal data** gets an invoice without the customer's name, and isn't told so.
- **A quote, a payment and a payout** still print as a voucher.
- **Amounts with two decimals only,** as the sales take them.
- **A name in Tamil on a new install:** the paper is refused, asking for a font, as the install copies none for Tamil. With Noto Sans Tamil in
  the fonts folder it prints. In KNOWN-ISSUES.

## How they look

`papers_to_look_at` draws them on the fonts an install takes (`-- --ignored`, with `LEDGER_PAPERS_TO` and `LEDGER_PAPERS_FONTS` set; Noto Sans
Tamil among the fonts): a receipt of one line, one with a discount at a line and one on the order, an invoice of forty lines with long names, a voided
one, and one each with Chinese and Tamil names. They were looked at one by one: nothing cut, nothing over another text, the heads on the second page, the totals with the last lines.

The first pages looked at had each line with its share of the order's discount taken off, "1 x 39.90 = 39.44". The books keep it so, a
customer reads a mistake. The papers were changed for it before any of the runs below.

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/T7b-papers.red.log` | on main's sources, with the Sales pack as it was: 9 tests fail |
| Green | `evidence/T7b-papers.green.log` | 1,396 tests: every test of the gate, the controls, the services, the service and `tql` |
| Breaks | `evidence/T7b-papers-breaks.red.log` | 37 of 37 caught |
| Older breaks | `evidence/T7b-papers-older-1.red.log` to `-8.red.log` | 48 of 48 caught: of six older series those that aim at the functions or the pack this change touches; the voucher's series (`-older-2`) ran whole, all 31, as its script takes no `ONLY` |
| The whole check | `evidence/T7b-papers-workspace.green.log` | `check: all passed`, on main: 1,789 tests pass, none fails, 5 are ignored; 2,548 break anchors, each on one line |

## Run it again

```
scripts/capped cargo build -p tql -p ledgerd     # the tests run the programs that are built
scripts/capped cargo test -p ledger-services --lib printed
scripts/capped cargo test -p ledgerd --test papers
verification/M8/T7b-papers-mutations.sh          # exits 1 when every break is caught
scripts/check
```
