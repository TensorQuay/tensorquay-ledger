# Verification report: M8: a limit on an amount holds for every command that moves money

| | |
|---|---|
| Milestone | M8 |
| Task | Limits and rules on an amount, on every command of a shop: found by the first end-to-end run |
| Cases | The tests below |
| Date | 23 December 2026 |
| Base | `483e4e9` (main, the way back from a backup) |
| Verdict | **Done.** Each fault was shown first on the sources before the change. Every break was caught: 12 new, 10 older. The whole check passes. What is still open is under "Not done" |

## What was wrong

1. **A role's limit on an amount held for journals only.** On sales, invoices, refunds and payouts it was accepted and did nothing: a
   role limited to 100.00 sold for 118.00.
2. **A journal in another currency passed the limit:** with 100.00 in SGD, a journal of USD 5,000.00 went through.
3. **A rule's bound on an amount had the same hole.** `--fact amount_minor --over 10000` on `sale.record` was accepted, and a sale of
   590.00 was done.
4. **Who approves a held command was not held to their own limit** on such a command.

## What was changed

- **The gate asks what a command moved, once it has run, inside its transaction** (migration 0078): tax and discounts are in the
  figure, and a limit that is passed undoes it all. A dry run, an import's rows and an approved command go the same way.
- **Each command says what it moves:** a sale, an invoice, a quote, a payment and a refund the total of their document; an exchange the
  goods given back; a payout its gross; goods received, opened, lost or counted their cost; a reversal what it writes. A test fails on
  a new command that takes money and doesn't say.
- **Another currency than the limit's is over it,** whatever the amount, for journals too. A figure that can't be read is no figure of 0.
- **A rule's bound on an amount is judged on the same figure.**
- **A held command keeps what it would move,** and who decides on it keeps to their own limit. A request of before the upgrade does not
  say it: somebody without such a limit decides.
- **Where nothing moves, a limit or a bound on an amount is refused,** in a pack too. Else the answer names the commands it holds for.

## What a business may notice

- **Limits and rules on amounts that were set before begin to hold.** The operator notes say how to see them before the upgrade.
- An exchange counts with the goods given back, whatever is paid on top: a limit of 100.00 stops a swap of shoes at 120.00 for others at
  120.00, though no money moves.
- A reversal counts with both sides of what it undoes, so with more than the sale's total.

## What it must do

| Promise | Tests |
|---|---|
| a limit holds for every command of a shop that moves money, with tax and discounts in it | `a_limit_on_an_amount_holds_for_every_command_of_a_shop` (`shop_from_nothing`) |
| a rule's bound holds for a sale | `a_rule_s_bound_on_an_amount_holds_for_a_sale` (`shop_from_nothing`) |
| who approves keeps to their own limit | `an_approver_s_limit_holds_for_a_held_sale` (`shop_from_nothing`) |
| where nothing moves it is refused; else the answer names the commands | `a_limit_on_an_amount_is_refused_where_nothing_moves` (`shop_from_nothing`) |
| no command with money in it stays silent | `every_command_with_money_in_it_says_what_it_moves` (`shop_from_nothing`) |
| another currency is over the limit | `a_limit_in_one_currency_does_not_pass_another` (`limits`), `a_limit_of_money_is_kept_in_its_own_currency` (`ledger-control`) |

## Run it again

```
scripts/capped cargo build -p tql -p ledgerd     # the tests run the tql that is built
scripts/capped cargo test -p ledgerd --test shop_from_nothing
scripts/capped cargo test -p ledger-gate --test limits
verification/M8/limits-shop-mutations.sh         # exits 1 when every break is caught
scripts/check
```

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/limits-shop.red.log` | on main's sources, without the migration: 5 tests fail: `a_limit_in_one_currency_does_not_pass_another`, `a_limit_on_an_amount_holds_for_every_command_of_a_shop`, `a_limit_on_an_amount_is_refused_where_nothing_moves`, `a_rule_s_bound_on_an_amount_holds_for_a_sale`, `an_approver_s_limit_holds_for_a_held_sale`. `every_command_with_money_in_it_says_what_it_moves` is left out here: main's commands have no word for what they move, and the file would not compile |
| Green | `evidence/limits-shop.green.log` | 924 tests: the shop from nothing, sales, refunds, invoices, payouts, stock, imports, packs, the modules and migrations, and every test of the gate, the kernel and `ledger-control` |
| Breaks | `evidence/limits-shop-mutations.red.log` | 12 of 12 caught; the tests pass again after them |
| Older breaks, two of them with new text | `evidence/limits-shop-older.red.log` | `verification/M3/T6-limits-mutations.sh` whole, and "the rules see no lines" of `verification/M4/T4-rules-mutations.sh`: 10, all caught |
| The whole check | `evidence/limits-shop-workspace.green.log` | `check: all passed`, on main: 1,663 tests pass, none fails, 1 is ignored; 2,275 break anchors, each on one line |

## What it costs

One query more for each command that moves money. A sale of one line through the gate, by the owner and by a manager of one shop in
turns, 1,000 each after 100 that don't count; both versions built once and run in turns, five times each, on the development machine
with other work beside it:

| Median, ms | Run 1 | Run 2 | Run 3 | Run 4 | Run 5 | Middle |
|---|---|---|---|---|---|---|
| without the change, the owner | 10.43 | 12.74 | 14.34 | 13.07 | 13.36 | 13.07 |
| with the change, the owner | 11.50 | 10.86 | 12.84 | 14.34 | 12.95 | 12.84 |
| without the change, a manager of one shop | 10.60 | 12.86 | 14.50 | 13.38 | 13.43 | 13.38 |
| with the change, a manager of one shop | 11.74 | 11.20 | 13.20 | 14.69 | 13.54 | 13.20 |

## Not done

- **No limit on a sum over several commands** ("1,000.00 a day"): `per_day` counts commands.
- **No read lists the permissions with a limit;** `tql profile export` shows them.
- The known issues lose the line on limits.

**Found on the way:** the old break "two at once are counted apart" had gone blind in M6, when the gate got one write lock for the whole
business. Shown on main's sources: with the limit's own lock gone the test passes; with both gone it fails. The break takes both now.
