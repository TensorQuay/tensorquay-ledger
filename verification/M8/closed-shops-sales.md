# Verification report: M8: what a closed shop has sold

| | |
|---|---|
| Milestone | M8 |
| Task | The customers of a closed shop come back after it closed: every refund, exchange and payment of its papers was refused |
| Case | ORG-015 |
| Date | 29 December 2026 |
| Base | ``77cdbea`` (main) |
| Verdict | PASS |

## What it does

- **Any shop refunds or exchanges what a closed shop sold,** by the number on the receipt and with its own location. The refund is that shop's paper, under its people's rights and limits, whether the goods come back or not. The answer names the closed shop (`closed_unit`).
- **Without a location it is the whole business's paper,** so the owner's: goods that don't come back, or shipping alone.
- **What the till guard holds, it holds here too,** and the manager who decides is of the shop that refunds: over 150.00 in all, and over 20.00 for goods that don't come back.
- **An invoice of a closed shop is paid to whoever takes payments for the unit above it.** One nobody will pay is refunded, not voided, as a void would put its goods into the closed shop.
- **`unit.open` opens a unit that was closed by mistake,** and says since when it was closed. Not under a unit that is closed itself.
- **Every command that takes a location is asked where that is:** a test goes through all of them, at another shop's and at the business's own. It holds before this change too.
- **A shop that is open is as it was:** its sales are found by nobody else, and are answered like a number that doesn't exist.

Core migration 0112, the sales module's 0014, registry version m8.26.

## Evidence

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/closed-shops-sales.red.log` | 7 fail on main's sources |
| Green | `evidence/closed-shops-sales.green.log` | 471 pass, none fails |
| Breaks | `evidence/closed-shops-sales-breaks-*.red.log` | 20 of 20 caught |
| Older breaks | `evidence/closed-shops-sales-older-*.red.log` | narrowed, see below: 44 of 44 caught |
| A shop's whole life | `evidence/closed-shops-sales-walk.green.log` | every step holds |
| The whole check | `evidence/closed-shops-sales-workspace.green.log` | `check: all passed`: 2,409 tests pass, none fails, 6 are ignored; 3,713 break anchors, each on one line |

**The older breaks were narrowed.** A break is run again when the text it breaks stands on a line this change wrote, or at most four lines from one: 8 of 32 in T5b-invoices, 29 of 50 in T5c-refunds, 1 of 27 in T5d-payouts, 2 of 69 in T9a-orders, 1 of 14 in closed-shops, 2 of 11 in fix-reach, 1 of 18 in undone-goods.

## Not done

- **Who tries numbers learns that a closed shop's sale exists,** and its articles and prices, not its customer and not its cost. Each try is a command under their name.
- **Up to 20.00 is given back without the goods and nobody is asked,** as in an open shop. There the manager of the shop that sold sees it; of a closed one only the shop that paid does. The answer names the closed shop.
- **The refund lowers the sales of the shop that refunds,** and no report sets a closed shop's refunds apart.
- **A payment stands in the unit above,** not in the drawer of the shop where it was handed over.
- **A platform's file that gives back an order of a closed shop** names no location, so it is refused, with the way on.

## Run it again

```
scripts/capped cargo test -p ledgerd --test reach -- closed_shop every_command_with_a_location
scripts/capped cargo test -p ledger-gate --test structure org_015
verification/M8/closed-shops-sales-mutations.sh     # exits 1 when every break is caught
```
