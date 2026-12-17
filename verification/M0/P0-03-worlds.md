# Verification report: P0-03, second task: the calendar, the two tiny worlds and their planted cases

| | |
|---|---|
| Milestone | M0 Ground |
| Work package | P0-03 Simulator and answer key, first part; this report covers its second and last task in M0 |
| Date | 24 November 2026 |
| Verdict | **Verified**, with the limits listed under "Not covered" |

## What was built

Three things in the simulator crate, and a command of its program:

- `calendar`: dates, moments and the business's own time, written in full with no library. A day ends at midnight
  by the business's clock. `Date`, `Instant`, `Zone`, `full_years`.
- `world`: a world is a set-up (units, accounts, items, people), commands in time order, the outcome each must have,
  and the answer key at every day end. `World::generate` makes one from a profile, a seed and a number of days;
  `World::from_script` makes one from a script written by hand. Two profiles: `shop-tiny` and `office-tiny`, the
  fixtures of the test cases. The first day of each is worked by hand; from the second the seed decides.
- **A world checks itself.** A command that must be recorded and that the answer key refuses, a planted refusal the
  answer key would accept, a refusal by another rule than the one named, and a refusal that is not planted: each is
  a fault of the world, and no world is produced.
- The answer key now says why it refuses (`Reason`), and a line and a movement can be read as text.
- `ledger-sim world --profile <name> [--seed n] [--days n] [--manifest | --day-ends]` prints a world.

Decision record: `docs/decisions/0004-simulator-worlds.md`.

## What it must do

Cases SIM-001, SIM-002, SIM-004, SIM-005, SIM-007, SIM-008 and SIM-009 of
`docs/design/test-cases/phase-0-foundation.md`. Requirements F-VE-1 and F-MD-5.

| Case | Test | Result |
|---|---|---|
| SIM-001 | `sim_001_the_same_seed_gives_the_same_world` (both worlds: script, manifest, every day end) | Passed |
| SIM-002 | `sim_002_another_seed_gives_other_commands` (and the hand-worked first day stays the same) | Passed |
| SIM-004 | `sim_004_a_world_with_no_goods` | Passed |
| SIM-005 | `sim_005_the_simulator_depends_on_no_other_crate_of_the_workspace` | Passed |
| SIM-005, the check itself | `the_check_sees_a_dependency_on_the_workspace_when_there_is_one` | Passed |
| SIM-007 | `sim_007_a_world_whose_script_does_not_balance_is_refused` | Passed |
| SIM-007, more | `a_command_that_takes_more_than_there_is_must_not_pass_as_recorded`, `a_planted_refusal_the_answer_key_would_accept_is_a_fault_of_the_world`, `a_refusal_for_another_reason_than_the_one_named_is_a_fault_of_the_world`, `a_refusal_that_is_not_a_planted_case_is_a_fault_of_the_world`, `commands_out_of_time_order_or_outside_the_days_are_refused` | Passed |
| SIM-008 | `sim_008_the_day_ends_at_midnight_business_time`, `sim_008_a_sale_at_the_last_second_and_one_at_midnight_fall_on_different_days`, `a_day_on_which_nothing_happens_still_ends` | Passed |
| SIM-009 | `sim_009_planted_cases_are_listed_with_position_and_right_outcome`, `a_refused_command_changes_nothing`, `the_last_unit_case_leaves_exactly_nothing_on_the_shelf` | Passed |

Tests of the functions under them:

| Part | Tests | Result |
|---|---|---|
| Calendar (`tests/calendar.rs`, 9 tests) | Days counted from 1970 against values from a separate implementation; every day of four centuries comes back as itself; dates that do not exist; adding days; reading and writing a date; a moment with its offset, east and west and with a half hour; times and offsets that do not exist; full years at anniversaries and for a leap-day start | Passed |
| Set-ups | `the_set_up_of_the_tiny_shop_is_the_fixture`, `the_set_up_of_the_tiny_office_is_the_fixture`, `an_unknown_world_or_a_world_of_no_days_is_refused` | Passed |
| The hand-worked days | `the_first_day_of_the_tiny_shop_is_the_day_worked_by_hand`, `the_first_day_of_the_tiny_office_credits_the_leave_worked_by_hand`, `the_script_reads_one_command_a_line` | Passed |
| Four weeks | `four_weeks_of_the_shop_hold_sales_deliveries_and_money_that_add_up`, `four_weeks_of_the_office_hold_leave_and_hours_on_working_days_only`, `every_seed_gives_a_sound_world` (40 seeds, both worlds) | Passed |
| The answer key | `the_answer_key_says_why_it_refuses`, `a_line_and_a_movement_read_as_text` | Passed |
| The program | `the_program_prints_a_world_its_planted_cases_and_its_day_ends`, `the_program_refuses_what_it_does_not_know` | Passed |

The figures worked by hand:

- **The shop, 1 December 2026.** It opens with 5 pairs of size 38 and 3 of size 39. Two pairs of 38 leave for
  SGD 120.00 in cash; four pairs of 39 arrive. So 3 and 7 on the shelf, 120.00 in cash, 2 pairs with customers, the
  supplier boundary at minus 4.
- **The office, 4 January 2027.** The leave of 2027, counted on 1 January. `P-MEI`, grade G2 (14 days), joined
  15 March 2025: one full year, so 15. `P-RAJ`, grade G3 (16 days), joined 1 June 2020: six full years make 22, but
  at most 18.

## Run it again

```
scripts/capped cargo test --test calendar --test world --test stands_alone
target/debug/ledger-sim world --profile shop-tiny
target/debug/ledger-sim world --profile office-tiny --manifest
verification/M0/P0-03-worlds-mutations.sh
scripts/check
```

## Red: the run before the code

| Evidence | What it shows |
|---|---|
| `evidence/P0-03-worlds.red.log` | The tests do not compile: there is no calendar and no world, and the answer key gives no reason |

SIM-005 has no red run of its own: the rule already held, since the workspace has one crate. Its check is tested
instead by a second test, which gives it a manifest that does lean on the workspace and expects it to say so.

## Green: the runs after the code

| Evidence | What it shows |
|---|---|
| `evidence/P0-03-worlds.green.log` | 9 calendar tests, 27 world tests and 2 stand-alone tests pass |
| `evidence/P0-03-worlds-program.green.log` | The program itself: the first days of both worlds, their planted cases, the day end worked by hand, the same seed twice and another seed, and a world that does not exist refused with exit code 64 |
| `evidence/P0-03-worlds-check.green.log` | The whole check on the final state: 82 tests, 41 guardrail tests, the secret scan, the evidence audit |

## The tests were tested

All 38 new tests passed on their first run, which proves little by itself. So the code was broken on purpose in ten
ways, one at a time, and the tests were run after each (`P0-03-worlds-mutations.sh`).

| Evidence | What it shows |
|---|---|
| `evidence/P0-03-worlds-mutation.red.log` | Ten breaks, ten caught: the day taken by the clock of Greenwich; every fourth year a leap year; the anniversary not counted; leave with no upper limit; the seed ignored; work at the weekend; any refusal accepted for a planted case; a refusal that is not planted; a day ending before its own commands; an oversell that asks for exactly what is there. The code is restored after each and the tests pass again |

## What self-verification found

1. **A kind of planted case could lose its turn.** Reading the list of planted cases for seed 7 showed four
   `oversell` and two `last-unit`: with an empty shelf there was no last unit to sell, and the generator planted an
   oversell instead. A test was added first (the three kinds of the shop come three times each in four weeks, for
   40 seeds), it failed, and the generator now brings a delivery first so that the case keeps its turn.

   | Evidence | What it shows |
   |---|---|
   | `evidence/P0-03-worlds-turns.red.log` | Seed 3: `last-unit` twice, `oversell` four times |
   | `evidence/P0-03-worlds-turns.green.log` | Each kind three times, for every seed tried |

2. **A shop that did not use its warehouse.** Reading four weeks of commands showed an empty shelf refilled from
   the supplier while the warehouse only filled up. No test could have said so. An empty shelf is now refilled from
   the warehouse first.
3. **A rule of the kernel named after one trade.** The design called the rule against going below zero
   `stock.no-negative`. In the goods-free world the same rule refuses taking more leave than is left. It is now
   `account.no-negative`, in the three documents that named it, and recorded as the ninth design point settled by
   the cases.

## Screenshots

| Image | What it shows |
|---|---|
| `evidence/P0-03-worlds.red.png` | The compile errors before the code |
| `evidence/P0-03-worlds.green.png` | The tests passing |
| `evidence/P0-03-worlds-program.green.png` | The program printing a world, its planted cases and a day end |
| `evidence/P0-03-worlds-mutation.red.png` | The ten breaks, each caught by name |
| `evidence/P0-03-worlds-turns.red.png`, `evidence/P0-03-worlds-turns.green.png` | The test of the turns, failing and passing |
| `evidence/P0-03-worlds-check.green.png` | The whole check passing |

## Not covered

- **SIM-006** (every generated command is valid input for the service) waits for the command line. A command in a
  world is neutral text for now: who, when, which command, which lines.
- **A world holds journals only.** No holds, no reversals, no approvals, no master-data commands yet. The set-up
  holds what journals need: the actors with their roles, the dimensions, the rules, the limits, the custom fields,
  the phone number of the customer and the rate table as data are not in it yet. Each joins with the milestone
  that uses it.
- **The office's leave is worked by the generator's own small function**, not by a table held as data. It agrees
  with the figures worked by hand for the two employees of the fixture; a third grade is refused.
- **Clocks that change in summer** are not modelled: the offset of a zone is fixed.
- **Only the first day of each world is worked by hand.** The later days are checked for what must always hold
  (goods and hours are neither made nor lost, money adds up, nothing guarded goes below zero), not figure by figure.
- **The worlds are small on purpose.** Leave is taken far more often than in a real office, so that four weeks
  show every case.
- The ten breaks are a sample. A break of another kind may still pass unnoticed.

## Environment

Base commit `dcc1894` plus this change. rustc 1.100.0, cargo 1.100.0, Linux x86_64. Runs captured on
24 November 2026, from 02:45 UTC (10:45 local time); each log records its own time at its head.
