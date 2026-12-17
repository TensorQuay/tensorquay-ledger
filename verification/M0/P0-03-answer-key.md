# Verification report: P0-03, first task: the random source and the answer-key ledger

| | |
|---|---|
| Milestone | M0 Ground |
| Work package | P0-03 Simulator and answer key; this report covers its first task |
| Date | 24 November 2026 |
| Verdict | **Verified**, with the limits listed under "Not covered" |

## What was built

Two modules of the simulator crate:

- `rng`: a seeded source of random numbers (the published SplitMix64, written here in full so that no library can
  change what an old seed gives). `Rng::new`, `next_u64`, `below`, `pick`.
- `answer`: the answer-key ledger. `AnswerKey::apply` takes a movement in full or not at all, and refuses one that
  has no line, does not balance for each item and each currency, or would leave a guarded account below zero.
  Balances are kept by account, by item or currency, and by party. `digest` gives the whole state as text.

The answer key shares no code with anything else. It knows nothing of commands, rules or permissions.

## What it must do

Cases SIM-001, SIM-002, SIM-003 and SIM-007 of `docs/design/test-cases/phase-0-foundation.md`. Requirement F-VE-1.

| Case or function | Test (in `crates/ledger-sim/tests/answer_key.rs`) | Result |
|---|---|---|
| SIM-001 | `sim_001_the_same_seed_gives_the_same_numbers` | Passed |
| SIM-002 | `sim_002_another_seed_gives_other_numbers` | Passed |
| `Rng` | `the_random_source_matches_values_worked_out_independently` | Passed |
| `Rng::below`, `pick` | `a_number_below_a_bound_is_below_it_and_a_pick_is_from_the_list` | Passed |
| SIM-003 | `sim_003_the_answer_key_equals_figures_worked_by_hand` | Passed |
| SIM-007 | `sim_007_the_answer_key_refuses_a_movement_that_does_not_balance` | Passed |
| `AnswerKey::apply` | `the_answer_key_refuses_to_take_more_than_there_is` | Passed |
| `AnswerKey::apply` | `a_movement_is_all_or_nothing` | Passed |
| Balances by party | `who_owes_is_kept_by_party` | Passed |
| A world with no goods | `days_and_hours_are_counted_like_goods` | Passed |
| `AnswerKey::digest` | `the_digest_is_the_same_for_the_same_state_whatever_the_order` | Passed |

The figures of SIM-003, worked by hand: the shop opens with 5 and 3 pairs; two pairs of one size leave for SGD 120.00
in cash and four of the other arrive; so the shelf holds 3 and 7, cash is 120.00, customers hold 2, and the supplier
boundary shows minus 4.

The expected values for the random source were worked out by a separate implementation of the same algorithm.

## Run it again

```
scripts/capped cargo test --test answer_key
scripts/check
```

## Red: the run before the code

| Evidence | What it shows |
|---|---|
| `evidence/P0-03-answer-key.red.log` | The tests do not compile: the modules `answer` and `rng` do not exist |

## Green: the runs after the code

| Evidence | What it shows |
|---|---|
| `evidence/P0-03-answer-key.green.log` | 11 tests pass, with the 33 earlier tests: 44 in all |
| `evidence/P0-03-answer-key-check.green.log` | The whole check on the final state |

## The tests were tested

The tests passed on their first run, which proves little by itself. So the code was broken on purpose: the check
"not below zero" was switched off, and the tests were run again.

| Evidence | What it shows |
|---|---|
| `evidence/P0-03-answer-key-mutation.red.log` | With the check switched off, 3 of the 11 tests fail. The code was then restored, and all 11 pass |

## Screenshots

| Image | What it shows |
|---|---|
| `evidence/P0-03-answer-key.red.png` | The compile errors before the code |
| `evidence/P0-03-answer-key.green.png` | The tests passing |
| `evidence/P0-03-answer-key-mutation.red.png` | The tests failing when the code is broken on purpose |
| `evidence/P0-03-answer-key-check.green.png` | The whole check passing |

## Not covered

- Only one rule was broken on purpose. The balance rule and the all-or-nothing rule were not, so their tests are
  trusted on reading, not on a failing run.
- The answer key has no holds, no versions and no history yet. They come with the kernel work it must check.
- Nothing generates a world yet. The two tiny worlds, the calendar and the planted cases are the next task.
- The answer key could repeat a mistake of the design itself: if the design is wrong about what must balance, both
  ledgers will agree and both be wrong. Hand-worked figures guard this for one day of one small shop only.

## Environment

Base commit `5b29fd3` plus this change. rustc 1.100.0, cargo 1.100.0, Linux x86_64. Runs captured on
24 November 2026 between 02:14 and 02:17 UTC (10:14 to 10:17 local time), as the head of each log records.
