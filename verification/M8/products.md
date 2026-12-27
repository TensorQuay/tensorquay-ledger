# Verification report: M8, a platform's products by file, and a shop without SKUs

| | |
|---|---|
| Milestone | M8 |
| Task | A small online shop that never gave its goods a SKU brings in its products, its stock, its orders and its payouts from the platform's own files |
| Cases | Section 32.2 of the design |
| Date | 26 December 2026 |
| Base | `5b0ad2f` (main, what goods cost is not moved unasked) |
| Verdict | **Done.** The sums of the shop without SKUs are the hand-made ones to the cent. Every break was caught, 43 of 43. The whole check passed: 2,066 tests of the ledger, 5 ignored, and 197 checks of the tools |

## What it is

**The orders asked for no SKU, the articles did.** A shop had to type its goods into a file of our shape, and the first day's stock was found by SKU alone. Now each
product of the platform's file becomes one item, each size a variant with a code Ledger makes of its name. The later files find it by what the platform calls it.

## The acceptance

`the_page_s_shop_to_the_cent` runs the four files of `examples/online-shop`, in which no article has a SKU. The sums were worked out by hand before the code, twice.

| | |
|---|---|
| Bank | 173.45 |
| The platform still owes | 64.00 |
| Fees | 8.55 |
| Sales | 246.00 |
| Goods on the shelf, at cost | 342.00 |
| Shirts S, M, L; bags | 5, 6, 3; 10 |

## Evidence

- **No red run of its own.** The tests were written with the code, before either was built, so no log shows them failing without it. The breaks stand in for it:
  each takes one promise away, and a test has to notice.
- **Green** (`evidence/products.green.log`): the 21 tests, and 131 around them: the orders, the other files, the packs' words, the migrations, the gate's contract and doors, the two modules' own.
- **What the first runs found in the code:** a product that got sizes later was refused; a person's "it is still this one" was not heard; a module's kind of
  import got no columns when its command was the core's.
- **What a second reader found,** before anything was committed: a line with a new SKU was sold as the old article of the same title; sizes renamed on the platform became new goods, and the
  shelf's file opened their stock a second time. Both are asked about now (`a_new_sku_of_an_old_title_is_asked_about`, `sizes_renamed_are_no_new_goods`).
- **The whole check** (`evidence/products-workspace.green.log`): all passed.
- **The practice shop** (`scripts/end-to-end --draft`): 540 of 540 checks hold. It has no product file in it: it shows that nothing else broke.
- **Breaks** (`evidence/products-breaks.red.log`): 43 of 43 caught. In the last whole series 40 were; two went unnoticed and one had made the SQL itself invalid, which proves nothing. Two tests
  were made sharper, two breaks were put right, and those three were run again (`evidence/products-breaks-again.red.log`): all caught. In the first series two went unnoticed: names not written with the article were written by the import itself when
  its page was recorded. An article that waits for a person's yes gets no such second chance, so a test asks for the article's own event now.

## Not done

- **Not proven until a real shop's file is read.** The files here were written after the platform's own description of them.
- **Whether the platform's quantity has sold and unsent goods taken off** isn't known. If it hasn't, open orders are counted twice on the first day.
- **What isn't shipped** (a course, a file to download) comes in, but its order is refused for want of a cost.
- The rest stands in section 32.3 of the design.

## Run it again

```
scripts/capped cargo test -p ledgerd --test products
verification/M8/products-mutations.sh     # exits 1 when every break is caught
```
