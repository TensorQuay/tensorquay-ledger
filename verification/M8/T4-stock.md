# Verification report: M8, T4: stock

| | |
|---|---|
| Milestone | M8 |
| Task | T4: stock (design `docs/design/m8-shop-track.md`, section 18, with its answers in 18.6) |
| Cases | STK-004, STK-014, STK-015, STK-016, STK-017, STK-019 (the stock halves; the sale and refund halves are 5a's and 5c's under the same numbers). Section 18.3's tests, and those the review of the questions asked for |
| Date | 20 December 2026 |
| Base | `01d8abe` (main, the kernel fix 0062 merged) |
| Verdict | **Done.** Every promise of section 18 and every answer to its questions (1 to 10) has a test that passes; red first for 18.3's tests and for stock on hand; 24 T4 breaks caught in one run and the 25th (stock on hand) caught alone; the four older scripts whose tests T4 changed all caught again; the whole check passes. Open: the value on hand per item (below) |

## What it is

Task 2b gave the kernel a valuation per variant and T2c a shell for the stock module. This task fills the shell: a
shop can say where its stock is (locations, each a quantity account of a kind), receive it from a supplier at a cost,
move it between locations or send it through transit over days, count it and post the difference, write off what is
damaged or lost and take in what is found, and be told when a variant falls below its reorder point. Every command is
one event, and the module's tables move inside the kernel's transaction.

## What was changed

- **Migration 0063** (`0063_stock.sql`; 0062 is a kernel fix of the same day):
  - `kernel.record_stock(m)`: the kernel's part of every stock document. For a move or an arrival, a quantity entry
    only, no valuation locked (STK-012). For a receipt or an adjustment, in the order of 18.2.9: the checks (the
    location is one, the supplier exists and a merged one leads to its survivor, a unit cost above zero, the reason, no
    write-off beyond what is on hand unless a count's post), `kernel.lock_valuations`, the number, the quantity entry,
    the money entry (a receipt at its cost against received-not-billed; a loss at cost to stock losses through
    `values.cost_account`; found units at the average, or the last receipt's cost at nothing on hand, the restock
    way), then the links and the status moves. Its answer names the lines' values and how many valuations it locked.
  - `kernel.set_location_negative(code, allowed)`: back-orders off is refused while the location is below zero in any
    variant (`location.below-zero`, naming the location, the SKU and what it holds).
  - Helpers: a location by code (`stock.not-a-location`), a stock document by number, a document's status check
    (`stock.document-status`), the money account stock is valued in.
- **The module** (`crates/ledger-mod-stock`), version `2`:
  - Migration `0002_stock.sql`: the schema `mod_stock`: `location_kind` (shop, stockroom, in-transit), `location`,
    `count` with its unique open index, `count_line` (append-only: what was on hand at each record), `transfer` and
    `transfer_line` (sent, arrived, lost; never more taken than sent), `reorder_point`. Row security by the location's
    unit. One function per command: each locks its own row first (step 0, 18.2.9), checks, calls
    `kernel.record_stock`, and keeps its own tables. `mod_stock.landing`: where a command lands for the actor's scope
    (a sending in the unit it leaves from, an arrival in the destination's, a count at its location; the transit's
    unit never). `mod_stock.low` (the read), `mod_stock.held` (what keeps the pack). The task kind `reorder`, the job
    kinds `stock.low` and `stock.reorder-night`, and the job's rights, by triggers and a backfill.
  - `lib.rs`: the eleven commands (`location.add`, `location.set`, `stock.receive`, `stock.move`, `stock.adjust`,
    `stockcount.open`, `.record`, `.post`, `.cancel`, `reorder.set`, `reorder.flag`), each a call of its function;
    the read `stock.low`; `held`; the jobs. A unit cost is read to minor units with at most two places.
  - `low.rs`: when a pair is low (below its minimum, not at it), what to order (to the target, less what is in
    transit to it), and the consumer `stock.low` (on a receipt, a move, an adjustment or a count's post: open the
    task or close it) and the nightly check `stock.reorder-night` at 03:00, after the core's 02:00 and 02:30.
- **`packs/domain/stock-1.0.toml`**: the four document types and their moves, the three link kinds, the six settings
  (`stock.inventory_account` and the rest; `stock.transit_location`, default `LOC-TRANSIT`), the permissions (staff
  `group:stock`, `group:stock-losses`; managers also `group:stock-admin`, all by unit) and the rule
  `stock-needs-approval` (staff's write-offs and posts wait for approval).
- **`packs/reference/ref-stock-country-1.0.toml`**: the six accounts the settings name (`INVENTORY` valued by variant
  with `COGS` its cost account, `STOCK-LOSSES`, `RECEIVED-NOT-BILLED`, `BND-SUPPLIERS`, `BND-ADJUST`), for tests until
  T7a's Singapore pack carries them.
- **Gate** (`packs.rs`): the accounts section's `cost_account` refers to an account, so the plan makes `COGS` before
  `INVENTORY` in the same pack.
- **`ledger-sim`** (`replay.rs`): the world's stock lines are written in `tql`'s long form
  (`sku=STY-01-36,quantity=4,unit_cost=23.50`), as 18.2.1 says; `tql` is unchanged.
- **`ledgerd`** (`mcp.rs`): the tool-name and settings tests read the wired registry, the modules' commands too.
- **Stock on hand** (the stock pack): the measures `on_hand_start` (before the period) and `on_hand_change` (in it),
  both the quantity of the quantity accounts, which are the locations; the business measure `on_hand_end`; the saved
  report `stock-on-hand`, grouped by location and SKU, asked with the day wanted as its period. No subject, view or
  section: decision 0013, item 3.
- **The design**, 18.2.2: a zero unit cost is refused, and why (answer 8); 18.2.10: stock on hand as measures and a
  saved report, not a subject.

## What it must do

Section 18.3's tests, in `crates/ledgerd/tests/stock.rs` (the gate in process, the packs installed by the installer)
unless named otherwise:

| Test | What it shows |
|---|---|
| `location_add_kinds_and_back_orders` | a location is a quantity account of a kind (shop, stockroom, in-transit); an unknown kind refused in words |
| `stk_014_back_orders_switch` | STK-014: back-orders on, a location goes below zero; off, it doesn't |
| `back_orders_off_while_below_zero` | `location.set` off refused while below zero (`location.below-zero`), naming the location, the SKU and -2 |
| `receive_values_at_the_given_cost` | GR- numbers; the average 23.00; inventory and received-not-billed; the supplier on the boundary's and the money line |
| `receive_the_same_delivery_note_twice` | one note once per supplier (`document.outside-ref-taken`); another supplier's same number taken |
| `receive_refusals` | a boundary as the location; a cost below zero or zero (`stock.unit-cost`, saying what to do); an unknown SKU; an unknown supplier |
| `stk_019_receipt_covers_units_below_zero` | STK-019: a receipt after units went below zero: the guess corrected to cost of goods, nothing of it left in the valuation |
| `receipt_reversed` | the valuation as if the receipt never happened |
| `move_between_locations` | quantity only, no valuation locked, none in the event's answer; one location twice refused |
| `stk_015_transfer_through_transit` | STK-015: sent into transit, arrived in parts; the transfer arrives at its last arrival |
| `transfer_arrival_beyond_what_is_left` | `stock.transfer-beyond`, naming the SKU and what is left |
| `transfer_lost_in_transit` | staff's loss of a transfer held; approved, at cost to losses, linked `loss_of`; the rest arrives |
| `staff_send_through_transit_within_their_scope` | staff send to another shop; can't record the arrival at a shop outside their scope, or send from one |
| `a_transfer_needs_the_transit_location` | the setting naming a shop: `stock.no-transit`, naming the setting and its value |
| `adjust_damaged_valued_at_cost_to_losses` | a write-off at the average to stock losses (`values.cost_account`) |
| `adjust_found_valued_at_the_average` | found units at the average, the restock way: the last receipt's cost unmoved |
| `adjust_found_never_received` | found units of a SKU never received: refused, it has no cost yet |
| `adjust_beyond_on_hand` | a write-off beyond what is on hand refused |
| `adjust_by_staff_is_held` | staff's write-off waits for approval; approved after a dearer receipt, at the average of the moment |
| `stk_004_count_finds_one_missing` | STK-004: the difference at the average of the moment, held for approval, linked `counted_by`, posted |
| `stk_016_difference_ignores_what_moved_between` | STK-016: a receipt between the record and the post changes nothing of the difference |
| `count_recorded_twice_takes_the_latest` | the latest record of a variant |
| `count_one_open_per_location` | a second open count refused; two opens at once on two connections: one passes |
| `count_posted_twice` | the second post refused (`stock.document-status`, naming the count and posted) |
| `count_cancelled` | a cancelled count posts nothing |
| `count_with_no_difference` | posted, no adjustment, no valuation locked |
| `count_and_transfer_named_by_number_or_key` | by its number, by the key of the command that made it; an unknown one invalid, named |
| `step_zero_holds_on_two_connections` | 200 rounds of arrival against loss and post against cancel on two connections: one of each pair passes, refused in the module's words; no deadlock |
| `stk_017_one_open_task` | STK-017: low opens one task, a receipt closes it |
| `reorder_task_the_feed_and_the_night_at_once` | the consumer and the nightly check at once: one task; two openings at once: one |
| `reorder_consumer_repeats_nothing_after_a_crash` | a failed run leaves the cursor before the event; an action done before a crash repeats as a replay |
| `stock_low_read` | `stock.low`: on hand, minimum, target and in transit; staff see their shop only |
| `ledger_app_writes_no_mod_stock_table` | the service's role writes no table of `mod_stock` |
| `the_stock_pack_stays_while_the_business_holds_stock_work` | removal refused while a count is open, naming it |
| `stock_on_hand_as_of_a_day` | the saved report as of day 2, as of day 1, and with day 1 before the period: every row equals the table worked out in the test |

And:

| Test | Where | What it shows |
|---|---|---|
| `tql_builds_a_stock_command` | ledgerd `stock_service` | `tql stock receive` built from the service's registry and recorded |
| `the_world_s_stock_commands` | ledgerd `stock_service` | the shop-small world's first day through `tql apply`: each receipt's valuation is the key's cost times pairs; a count in the world's shape |
| `tool_names_are_one_to_one_with_the_registry` and the settings test | ledgerd `mcp.rs` (unit) | over the wired registry: the stock commands are tools, named one to one |
| `low.rs` (3 tests) | ledger-mod-stock | below the minimum, not at it; what to order counts what is in transit; one task through a week |
| `the_module_s_version_changes_with_its_commands` | ledger-mod-stock | version 2, with its digest |
| `a_stock_line_reads_in_its_long_form` | ledger-sim `shop_small` | the world's stock line as `tql` takes it |

## Run it again

```
scripts/verify M8 T4-stock green -- scripts/capped cargo test -p ledgerd --test stock --no-fail-fast
scripts/verify M8 T4-stock-service green -- scripts/capped cargo test -p ledgerd --test stock_service --no-fail-fast
scripts/verify M8 T4-mcp green -- scripts/capped cargo test -p ledgerd --bin ledgerd --no-fail-fast
scripts/verify M8 T4-low green -- scripts/capped cargo test -p ledger-mod-stock --no-fail-fast
verification/M8/T4-stock-mutations.sh
scripts/check
```

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red, stock | `evidence/T4-stock.red.log` | before any code: 34 of 34 fail, each on "there is no command location.add" |
| Red, service | `evidence/T4-stock-service.red.log` | 2 of 2 fail: `location add` unknown, the world's file refused |
| Red, mcp | `evidence/T4-mcp.red.log` | "stock.receive is in the wired registry" |
| Red, low | `evidence/T4-low.red.log` | no module `low` (does not build) |
| Red, on hand | `evidence/T4-on-hand.red.log` | the new test, before the pack's measures: "there is no report stock-on-hand" |
| Green, stock | `evidence/T4-stock.green.log` | 35 of 35 |
| Green, service | `evidence/T4-stock-service.green.log` | 2 of 2 |
| Green, mcp | `evidence/T4-mcp.green.log` | 19 of 19 |
| Green, low | `evidence/T4-low.green.log` | 4 of 4 |
| Green, the world's line | `evidence/T4-sim.green.log` | 18 of 18 |
| The whole check | `evidence/T4-workspace.green.log` | `scripts/check`: all passed; 1301 tests, lint, format, the modules alone, the tool tests (68), break anchors (1865), the evidence audit |

**The four first red logs were captured by hand,** not by `scripts/verify`. They were given its path replacements
afterwards (the repository, the home directory and the temporary directory), the build tool's waiting line was
taken out, and the exit code line was added, which the capture did not keep (cargo exits 101 on the failure each log
ends with: "test failed", or for `low`, "could not compile"); each says so in its header.

**Tests written after the code, or changed after the red run:**
1. `a_stock_line_reads_in_its_long_form` was written with the replay's change; it is shown red by its break.
2. The review's tightening, after the first green: the step-zero refusals in the module's words, two opens and two
   reorder flags at once on two connections, and the cursor left before a failed event. Each is shown by a break.
3. `receive_refusals` asked for a zero cost to be taken; it asks for the refusal since answer 8.
4. The step-zero test's arrival names its lines (the transfer's two pairs), and its count records one fewer than on
   hand; the reorder tests run each worker on a gate of its own, as two workers of the service do. They set things
   up; what they check didn't change.

## The tests were tested

**T4's own breaks** (`T4-stock-mutations.sh`, `evidence/T4-stock-mutations.red.log`): **24 of 24 caught** in one
run; the tests pass again on the restored code. The 25th, stock on hand's, came with answer 10 and was run alone
(`ONLY="stock on hand"`, `evidence/T4-stock-mutations-on-hand.red.log`): caught, restored. 18.4's eighteen, the
transit's unit (answer 3), and five of the review's.

| Break | Caught by |
|---|---|
| the count's difference taken at the post (counted - on hand now) | `stk_004_count_finds_one_missing`, `stk_016_difference_ignores_what_moved_between`, `stk_019_receipt_covers_units_below_zero` |
| the post uses the first record of a variant, not the latest | `count_recorded_twice_takes_the_latest` |
| the count's status not checked at the post | `count_cancelled`, `count_posted_twice`, `step_zero_holds_on_two_connections` |
| the count's row not locked at the post (step 0 dropped) | `step_zero_holds_on_two_connections` |
| the post locks its count row after record_stock (step 0 moved) | `count_posted_twice`, `step_zero_holds_on_two_connections` |
| an arrival locks its transfer row after record_stock | `step_zero_holds_on_two_connections` |
| the one-open-count index dropped | `count_one_open_per_location` |
| a loss's cost to the account's cost account (values.cost_account ignored) | `adjust_by_staff_is_held`, `adjust_damaged_valued_at_cost_to_losses`, `count_posted_twice`, `count_recorded_twice_takes_the_latest`, `reorder_consumer_repeats_nothing_after_a_crash`, `reorder_task_the_feed_and_the_night_at_once`, `step_zero_holds_on_two_connections`, `stk_004_count_finds_one_missing`, `stk_016_difference_ignores_what_moved_between`, `stk_017_one_open_task`, `stk_019_receipt_covers_units_below_zero`, `the_world_s_stock_commands`, `transfer_lost_in_transit` |
| found units taken the receipt way (the last receipt's cost moves) | `adjust_found_valued_at_the_average` |
| a move locks valuations | `move_between_locations` |
| the transfer's left-over not checked | `step_zero_holds_on_two_connections`, `transfer_arrival_beyond_what_is_left` |
| a transfer moves to arrived at its first arrival | `stk_015_transfer_through_transit`, `transfer_arrival_beyond_what_is_left` |
| the transit's unit counted (a sending lands in the transit's unit) | `staff_send_through_transit_within_their_scope`, `transfer_lost_in_transit` |
| a sending lands where it goes, not where it leaves from | `staff_send_through_transit_within_their_scope`, `transfer_lost_in_transit` |
| the transit location's kind not checked (stock.no-transit) | `a_transfer_needs_the_transit_location` |
| a count or a transfer named by its number only, not by the key of the command that made it | `count_and_transfer_named_by_number_or_key`, `count_one_open_per_location`, `the_world_s_stock_commands` |
| location.set doesn't check below zero | `back_orders_off_while_below_zero` |
| the reorder index dropped | `reorder_task_the_feed_and_the_night_at_once` |
| the consumer moves its cursor before it acts | `reorder_consumer_repeats_nothing_after_a_crash` |
| the consumer doesn't close a task when stock comes back | `at_the_minimum_is_not_below_it`, `stk_017_one_open_task`, `stk_017_one_open_task_through_a_week` |
| the receipt's outside reference left out | `receive_the_same_delivery_note_twice` |
| a zero unit cost taken | `receive_refusals` |
| stock-needs-approval left out of the pack (its condition never holds) | `adjust_by_staff_is_held`, `count_posted_twice`, `stk_004_count_finds_one_missing`, `transfer_lost_in_transit` |
| the world's stock line given in its short form | `a_stock_line_reads_in_its_long_form`, `the_world_s_stock_commands` |
| stock on hand: the measures' filter dropped (the boundaries counted) | `stock_on_hand_as_of_a_day` |

18.4 named `count_posted_twice` for "the count's row not locked"; the run at once is `step_zero_holds_on_two_connections`,
which catches it. Two breaks move a lock to after `record_stock`, an edit in two places: the script refuses one whose
second text is not there exactly once (the anchor check reads the first).

**The older scripts whose tests T4 changed**, each run again (own build-lock call):

| Script | Evidence | Caught |
|---|---|---|
| M8 T1b shop-small (the replay) | `evidence/T4-rerun-M8-T1b-shop-small.red.log` | 18 of 18 |
| M7 T9c mcp (the tool tests) | `evidence/T4-rerun-M7-T9c-mcp.red.log` | 23 of 23 |
| M8 T2c module seam (the module's migrations and version) | `evidence/T4-rerun-M8-T2c-module-seam.red.log` | 22 of 22 |
| M8 T3 sections (`packs.rs`) | `evidence/T4-rerun-M8-T3-sections.red.log` | 25 of 25 |

No older anchor pointed at code T4 replaced. Break anchors: 1865, each found on exactly one line.

## Found on the way

1. **The accounts section's plan made `INVENTORY` before `COGS`,** its cost account in the same pack: the plan's
   preview refused it. The section names `cost_account` as a reference to an account, so the plan orders them.
2. **The service listed the stock commands as tools and served them in `/v1/commands`,** and ran the stock jobs; four
   older `ledgerd` tests asked for the core's alone (`mcp.rs`'s tool list, `serve.rs`'s registry, `jobs.rs`'s kinds).
   They ask for this build's: the test support gives the registry from the modules the build carries. Found by
   M7 T9c's rerun, which stopped on "the tests fail on the code as it is". `modules.rs` named one migration per
   module (`stock 0001`); it reads the migrations the build carries, and compares the recorded ones with them.
3. **A rule in a pack needs a condition** (or a fact and its bound): `stock-needs-approval` has `condition = "true"`.
4. **PL/pgSQL:** a record read in a branch not taken is "not assigned yet"; a loop variable named like a query's alias
   is the variable; `pg_catalog.greatest` is not a function (it is a keyword).
5. **The functions the module's row security calls need `execute` for the service's role.**
6. **The gate keeps a business's grants for its life:** the crash test deletes the job's permission and puts it back,
   so the runs after it are on a gate opened afresh.
7. **`kernel.record_stock` and `kernel.set_location_negative` were granted to the service's role,** which the kernel's
   list of doors (`the_service_role_may_call_exactly_the_kernel_doors`) caught in the whole check. Only the module's
   functions call them, as the owner, so the grants are gone: the service can't write a stock entry past the module's
   checks. The stock tests pass without them.
8. **The two measure filters were one line twice;** each has a comment of its own, so a break can name it.

## Deviations from section 18

1. **Migration 0063, not 0061:** T3 took 0061 and a kernel fix 0062.
2. **Location kinds are rows of the module's migration**, not a pack section: a module's own section has no retiring
   command in the plan yet (follow-up).
3. **No settings cache** (18.2.11): the settings are read in SQL inside the command's transaction, where they can't
   be stale; nothing in the process is cached at all.
4. **A delivery note's reference** is the kernel's outside reference with source `supplier` and the value
   `<PARTY>/<ref>`, so one note is taken once per supplier (`document.outside-ref-taken`) and two suppliers may use
   the same number.
5. **The answers name `valuations_locked`**, so a test can see that a move locks none.
6. **The world's commands through the service are a test file of their own** (`stock_service.rs`): it runs the built
   `ledger-sim` and `tql`, which `ledgerd` may not depend on (the crate graph).
7. **Module files:** the commands are one generic `Command` in `lib.rs`, each a SQL function; 18.5's `commands.rs`,
   `counts.rs`, `transfers.rs` would each hold a line or two.

## Open

1. **The value on hand per item:** the stock pack's report gives units by location and SKU. Its money is not there:
   a money line carries its variant as `values_variant_id`, not as the line's item, so `journal_line` can't group
   money by item.
2. **Free goods with no purchase:** refused for now (a zero unit cost); a valued zero-amount line in the kernel if
   users ask (follow-up).
3. **A short form per input for `tql`**, if users ask (follow-up).
4. **The Singapore pack (T7a) carries the reference pack's six account codes** (follow-up).
