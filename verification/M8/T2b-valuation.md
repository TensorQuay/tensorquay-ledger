# Verification report: M8, task 2b: valuation in the kernel

| | |
|---|---|
| Milestone | M8 Shop track: version 1 |
| Task | T2b of `docs/design/m8-shop-track.md`: stock valued at average cost in the kernel (decision 0016), with the lock order's first step (section 4.4) |
| Design | Section 16 ("Task 2b in detail"); section 4.3 (decision 0016); section 4.4 (one lock order) |
| Date | 18 December 2026 |
| Verdict | **Passed at level 1.** 17 tests, written before the code, failed (17 of 17) and now pass; the whole check passes; 16 of 16 breaks caught. 46 earlier breaks now point at 0059: their 15 scripts are run again below |

## What was built

Migration `0059_valuation.sql`:

- **`kernel.account`** gains `valued_by_variant` and `cost_account_id` (a valued account is a money account with a
  cost account). **`kernel.entry_line`** gains `values_variant_id` and `values_quantity`: a money line names the
  variant and the units it values. **`kernel.valuation`**: one row per variant (amount, the last receipt's unit cost,
  the cost units below zero were sold at, version).
- **`kernel.lock_valuations(skus)`**: step 1 of the lock order, by variant id, before any entry; the event's book is
  kept as it stood and as the event's lines move it.
- **`kernel.value_line`**, called by `write_entry` for every valued line, in line order: a receipt and a restock add,
  covering units below zero first (the difference to the cost account, on a line of its own); at cost, the kernel
  works the amount out as the answer key's book does and writes the cost account's line; a reversing line moves the
  book by what it carries. Only a receipt sets the last receipt's cost.
- **`write_entry`**: in a business that values its stock, units that cross between a location and a boundary need
  the variant's lock (`valuation.not-locked`); its answer gains `valued`.
- **`append_event`**: for each variant the event locked, the units its valued lines moved must be the units that
  crossed (`valuation.units-agree`), and the result gains `valuation` before the event is hashed.
- **`reverse_event`** reverses every entry of an event (it reversed only the first: a stock or sales event writes
  two), under one valuation lock, each valued line carrying its variant and units back.
- **`kernel.reconcile`** also compares each valuation with its posted valued lines (figure `valuation`).
- **`post_entry`** refuses a valued line. Nothing new is granted to `ledger_app`.

## What it must do (section 16.2)

| Case | Test (`crates/ledger-kernel/tests/valuation.rs`) | Result |
|---|---|---|
| STK-001: receive 10 at S$20.00 and 10 at S$26.00, sell 4: cost S$92.00, valuation S$368.00, Inventory = the valuations | `stk_001_a_sale_costs_the_average` | R |
| STK-005: 3 for S$100.00 sold one by one: S$33.33, S$33.34, S$33.33; value and quantity zero together | `stk_005_the_last_unit_takes_the_remainder` | R |
| STK-006: a receipt reversed: the valuation as before; the reversing line values the variant | `stk_006_a_reversed_receipt_takes_its_value_back` | R |
| STK-007: a valuation changed behind Ledger's back: `reconcile` names it | `stk_007_the_rebuild_finds_a_changed_valuation` | R |
| STK-008: a valued line on an account not flagged; a flagged account's line with no variant: refused, naming the account | `stk_008_only_a_flagged_account_is_valued_and_always_with_its_variant` | R |
| STK-009: a quantity line with `values`: invalid | `stk_009_a_quantity_line_with_values_is_invalid` | R |
| STK-010: a sale and a receipt of two variants in opposite orders, 200 rounds, two connections: no deadlock, every cost as the book | `stk_010_opposite_orders_never_deadlock_and_cost_as_the_book` | R |
| STK-011: a receipt without the lock: refused, naming the variant | `stk_011_crossing_the_boundary_needs_the_lock` | R |
| STK-012: a move between locations, no lock: recorded, the average unchanged | `stk_012_a_move_between_locations_is_not_valued` | R |
| STK-013: a held sale posted after a dearer receipt: costed at the average when posted | `stk_013_a_held_sale_costs_the_average_when_posted` | R |
| STK-018: the result names the cost; an event from before the migration verifies | `stk_018_the_result_names_the_cost_and_old_events_verify` | R |
| STK-019: back-orders, sell 2 at the last cost, receive 10 at S$26.00: S$12.00 to cost of goods, valuation S$208.00 | `stk_019_a_receipt_covers_units_sold_below_zero_first` | R |
| STK-003 at the kernel: a restock puts back the sale's cost and is not a receipt | `a_restock_puts_back_the_sales_cost_and_is_not_a_receipt` | R |
| Units that don't agree: refused, naming both | `valued_units_must_agree_with_the_units_that_cross` | R |
| A valued line through `post_entry`: invalid | `post_entry_refuses_a_valued_line` | R |
| The service taking a valuation lock: permission denied | `the_service_cannot_lock_valuations` | R |
| 200 random receipts, sales and restocks, back-orders on: every cost and valuation as the book | `two_hundred_random_moves_cost_as_the_book` | R |
| Every earlier case unchanged | the whole check | R |

**Written before the code** (16 December, during another team's long test on the same disk, so compiled and linted
only). Run red on 18 December, before the migration: 0 passed, 17 failed (`evidence/T2b-valuation.red.log`,
`evidence/T2b-valuation.red.png`).

## Found on the way

- **`reverse_event` reversed only an event's first entry** (`select ... into` one row). Every event until now wrote
  one entry; a stock or sales event writes two, so 0059 reverses each.
- **The boundary-crossing check applies only in a business that values its stock** (an account flagged). Applied
  everywhere, it would refuse every stock journal of the worlds and tests from M1 to M7, which value nothing.
- **The kernel's tests can't use the answer key** (`ledger-sim`; `DEPENDENCIES.md`, section 4 allows the kernel only
  `ledger-api`): decision 0016 is written again, small, in the test (`Book`). The key checks the same figures through
  the service in task 4.
- **The ledger counts its migrations and tables in two tests** (`schema.rs`, `ledgerd/tests/migrate.rs`): 59
  migrations (0058 is task 8b-2's, merged first), 37 tables with `valuation`.
- **The breaks were written before the code too**, against the shape the design suggested (`w.amount`, `named`,
  `correction`). Fifteen were moved to the code as written, each breaking the same thing, and one was added: the
  cost account's line not written. Each break's text is found once in the migration, as the script counts it.
- **`least` is not a function in `pg_catalog`** (it is SQL syntax): written `pg_catalog.least`, the below-zero cover
  failed STK-019 and the 200 random moves on the first run; the other 15 cases passed first time.

## Breaks

`verification/M8/T2b-valuation-mutations.sh`, finished 18 December 2026 16:23, with the development database up: **16 of 16
caught** (`evidence/T2b-valuation-mutations.log`). The migration was as staged after the run.

| Break | Caught by |
|---|---|
| a sale costs the last receipt's cost, not the average | `stk_001_a_sale_costs_the_average`, `stk_005_the_last_unit_takes_the_remainder` and 3 more |
| the last units leave the remainder behind | `two_hundred_random_moves_cost_as_the_book` |
| an account not flagged takes a valued line | `stk_008_only_a_flagged_account_is_valued_and_always_with_its_variant` |
| a flagged account takes a line with no variant | `stk_008_only_a_flagged_account_is_valued_and_always_with_its_variant` |
| lock_valuations locks in the order given | `a_restock_puts_back_the_sales_cost_and_is_not_a_receipt`, `stk_001_a_sale_costs_the_average` and 12 more |
| units cross the boundary without the lock | `stk_011_crossing_the_boundary_needs_the_lock` |
| the units need not agree | `valued_units_must_agree_with_the_units_that_cross` |
| a reversal leaves the valuation as it was | `stk_006_a_reversed_receipt_takes_its_value_back` |
| a reversal reverses only the event's first entry | `stk_006_a_reversed_receipt_takes_its_value_back` |
| the nightly rebuild leaves the valuations out | `stk_007_the_rebuild_finds_a_changed_valuation` |
| the event's result leaves out the cost | `stk_018_the_result_names_the_cost_and_old_events_verify` |
| a restock sets the last receipt's cost | `a_restock_puts_back_the_sales_cost_and_is_not_a_receipt` |
| a receipt does not cover units sold below zero | `stk_019_a_receipt_covers_units_sold_below_zero_first`, `two_hundred_random_moves_cost_as_the_book` |
| the cost account's line is not added | `a_restock_puts_back_the_sales_cost_and_is_not_a_receipt`, `stk_001_a_sale_costs_the_average` and 7 more |
| a journal may value a variant | `post_entry_refuses_a_valued_line` |
| lock_valuations granted to ledger_app | `the_service_cannot_lock_valuations` |

"The last units leave the remainder behind" is caught by the 200 random moves only: STK-005 sells one unit at a
time, and one unit's average is the whole remainder, so it can't tell the two apart.

## The re-pointed scripts, run again

The 15 scripts whose breaks now point at 0059 are run after this commit, one at a time through the build lock, with
every binary built first (T2a's lesson: a test that drives `tql` proves nothing if `tql` was never built). Their logs
and this section's table come in the next commit.

## Run logs

- `cargo test -p ledger-kernel --test valuation` before migration 0059: 17 failed of 17
  (`evidence/T2b-valuation.red.log`).
- The same with 0059, on main at task 8b-2: 17 passed (`evidence/T2b-valuation.green.log`).
- `scripts/check`, 18 December 2026 16:47 to 16:54: **all passed**: format, lint, fault points, 1173 tests in 161
  suites, crate graph, licences, guardrails, 68 tool tests, 1763 break anchors each found on exactly one line, secrets,
  evidence. (The first run, at 16:43, stopped at the table count of `migrate.rs`: 36, now 37.)
- `verification/M8/T2b-valuation-mutations.sh`, 16:23: caught 16, missed 0 (table above).
