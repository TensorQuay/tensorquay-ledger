# Verification report: M8: which limit counts, shop by shop

| | |
|---|---|
| Milestone | M8 |
| Task | a limit is asked where a command lands, and always the same one |
| Date | 28 December 2026 |
| Base | ``05fa64d`` (main) |
| Verdict | **Done.** Red first on main's sources, every break caught, the shop's whole life runs, the whole check passes |

## What was wrong

- **Limits never asked which shop a command was for.** Somebody who manages one shop, without a limit, and serves in another, with 20 refunds a day, refunded in both without a limit.
- **With several limits the first row counted,** in the order the database happened to give. A role with 2 a day on a command and 20 a day on its group had the one or the other.
- **A permission that only proposes,** without a limit, freed the group beside it from its own.

## What it does now (core migration 0100: one new function, nothing restated)

- **Within a role** what is said of a command goes before what is said of its group, and that before everything, as far as each reaches.
- **Between the roles of one person permissions add up,** each in its own shops. An amount of the one and a day's number of the other don't add up to a right that nobody gave.
- **Every shop a command lands in** needs a permission of its own that lets it through: a refund in one shop of what another sold asks both.
- **A day's number** counts what was done in the shops where the permission reaches, and what lands in no shop. One role granted in two shops, by one grant or two, has one number for both.
- **The refusal says whose limit it is,** by the role and the shop: "at SHOP-ORCHARD: over the limit of max as staff".
- **A limit given without `--scope`** would give the command in every shop: where the role has its group in its own shops only, the answer warns, with the right line.
- **What only proposes** frees nothing that runs.
- **Who decides a held command** is asked by the shops it lands in.
- **An upgrade** no longer says that a group brings back a command somebody only gave a lower limit: that limit holds. And setting such a limit beside its group warns only where the group reaches further.

Looked at before: no pack gives a role both a command with a limit and that command's group, so nobody loses anything the packs give.

## Red, green, breaks

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/limits-by-shop.red.log` | 7 fail on main's sources |
| Green | `evidence/limits-by-shop.green.log` | 2,471 pass, none fails |
| Breaks | `evidence/limits-by-shop-breaks-*.red.log` | 15 of 15 caught |
| Older breaks | `evidence/limits-by-shop-older-*.red.log` | those aimed anew, as their text moved: 25 of 25 caught |
| A shop's whole life | `evidence/limits-by-shop-walk.green.log` | every step holds. Somebody capped at S$100.00 a sale in one shop gets the managers' role in the other, and a sale of S$118.00 in the first is refused all the same |
| The whole check | `evidence/limits-by-shop-workspace.green.log` | `check: all passed`: 2,231 tests pass, none fails, 5 are ignored; 3,350 break anchors, each on one line |

## Not done

- **A command over its limit in the shop it lands in runs before it is refused,** and is undone: where the command itself has a refusal, such as not enough goods, that one is said first.
- **Goods moved straight from one shop to another,** without the transit location, count towards a day's number at both.
- **A refund at another shop, with the goods not put back,** is asked in both shops but counted at the sale's alone.
- **An amount that lands in two shops** counts whole at each.
- **Inputs, and proposing only,** still add up: a command's own don't go before its group's.
- **The new count's own day** isn't tested by itself: an event of yesterday can't be made in a test.

## Run it again

```
scripts/capped cargo test -p ledger-control --lib
scripts/capped cargo test -p ledger-gate --test limits
scripts/capped cargo test -p ledgerd --test limits_by_shop
verification/M8/limits-by-shop-mutations.sh     # exits 1 when every break is caught
```
