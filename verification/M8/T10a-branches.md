# Verification report: M8, task 10a, first part: two shops and a warehouse

| | |
|---|---|
| Milestone | M8 |
| Task | The world `shop-branches`, and the play of a world by people with a credential of their own (design `docs/design/m8-shop-track.md`, sections 3 and 33) |
| Cases | SIM-016, SIM-017, SIM-018 |
| Date | 26 December 2026 |
| Base | `36beb1b` (main, a line of a place goes by the place) |
| Verdict | **Done.** Every break was caught, 13 of 13. The whole check passes |

## What it is

**Every world so far was played by one person: the owner.** What a clerk may do at which shop was tried case by case, never over
days of trade; and the first faults of a business with two shops were found by people, not by the check.

## What was built

- **The world:** two shops, a warehouse and the goods on their way between them, 200 variants, 14 days. Deliveries come to the
  warehouse; every second day a shop is filled up again, and the goods are two days on their way. 12 to 16 sales a day at each shop.
- **Five people, each with a credential of their own.** The replay makes them, gives each their role at their unit, and sends every
  command as whoever's it is. The secrets stay in its memory.
- **The key's own reading of who works where:** a command of somebody at a place that isn't theirs is planted as refused, and any
  other of the kind is a fault of the world.
- **Four planted cases:** staff of one shop sell at the other (refused, exit 5); a transfer of two days; a count while a transfer is
  on its way to the same shelf; a pair of one shop given back at the other.
- **Figures by unit and day** (`ledger-sim world --figures`), from the movements alone.

## What it must do

| Promise | Tests |
|---|---|
| SIM-016: refused, and nothing changes; everybody else at their own place | `sim_016_staff_of_one_shop_sell_at_the_other` (`ledger-sim`); exit 5 in `branches_world` (`ledgerd`) |
| SIM-017: two days in transit, never at two places or at none | `sim_017_a_transfer_takes_two_days_and_loses_nothing` |
| SIM-018: the owner's figures are the sum of all places, each day | `sim_018_the_whole_is_the_sum_of_its_places` |
| what is on its way is not missing in a count | `a_count_leaves_out_what_is_on_its_way` |
| a pair of one shop given back at the other | `a_pair_of_one_shop_is_given_back_at_the_other` |
| seven days through `tql` and the service, every day's end as the key, each manager's shelf and their report of stock as the world has them | `two_shops_and_a_warehouse_agree_with_the_answer_key_and_each_manager_reads_their_own` (`ledgerd`, `branches_world`) |

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Green | `evidence/T10a-branches.green.log` | 190 tests: the simulator's own and the play through the service, 307 commands, 988 balances at 7 day ends, each manager's report |
| Breaks | `evidence/T10a-branches-breaks.red.log` | 13 of 13 caught. They are the red of this task: a world has no code before it to fail on |
| The whole check | `evidence/T10a-branches-workspace.green.log` | `check: all passed`, on main: 1,851 tests pass, none fails, 5 are ignored; 2,688 break anchors, each on one line |

## Not done

- **Sales by unit** in the managers' reports: with the readable reports.
- **The commands are of today,** not of the world's days: a sale of an earlier day by staff waits for approval, rightly.
- `shop-online` and `shop-busy`: the next parts of this task.
