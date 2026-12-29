# Verification report: M8: where a shop's owner got stuck on the guides

| | |
|---|---|
| Milestone | M8 |
| Task | The guides for a shop's first days, read as its owner reads them |
| Date | 29 December 2026 |
| Base | ``7551d5b`` (main) |
| Verdict | PASS |

## What was wrong, and what the guides say now

- **Money that moves without a sale was on no page:** the evening's cash taken to the bank, the card company's money, the supplier paid. SHOP-DAY has the three commands. One of its sales is paid by card, and its refund goes back to the card.
- **An online shop registered for GST didn't get back the GST in its platform's fees,** and nothing told it: SHOP-ONLINE names the setting, and the code for goods sent abroad.
- **The key on Mei's own machine did nothing,** as the plain install answers on its own machine only: the page says so, and where https is set up.
- **"Every answer is JSON":** at a terminal it is a table. README and SHOP-DAY say so.
- **The code of a line, `SR`, and PayNow** are named.

Words, three commands and one test. No program changed.

## Evidence

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/shop-guides.red.log` | 1 fail on main's sources: README's words alone, as this run keeps the pages under `docs/` |
| Green | `evidence/shop-guides.green.log` | 36 pass, none fails |
| Breaks | `evidence/shop-guides-breaks-*.red.log` | 7 of 7 caught |
| A shop's whole life | `evidence/shop-guides-walk.green.log` | every step holds: all 38 commands of SHOP-DAY, and its money against sums made by hand |
| The whole check | `evidence/shop-guides-workspace.green.log` | `check: all passed`: 2,382 tests pass, none fails, 6 are ignored; 3,639 break anchors, each on one line |

## Not done

- **Rent and wages** have no account in Singapore's pack: `tql account add` first.

## Run it again

```
scripts/capped cargo test -p ledgerd --test papers the_guides
verification/M8/shop-guides-mutations.sh     # exits 1 when every break is caught
```
