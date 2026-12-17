# Verification report: M2, task 3 (second part): the simulator gives parties, and the shop's month runs

| | |
|---|---|
| Milestone | M2 Kernel |
| Task | T3 of `docs/design/m2-kernel.md`: "replay past day 2" |
| Date | 29 November 2026 |
| Verdict | **Verified**: all 28 days of `shop-tiny` through `tql` and the real service equal the answer key |

## What was built

`crates/ledger-sim/src/replay.rs`. The replay now gives what M1 could not:

- **The world's parties, in the setup.** Each is added after the items with `party add` (its code as its name, its
  role, its own key). The world gives a party's role but not its kind; a supplier is taken to be an organisation and
  anyone else a person. The guess is said in the code and tested.
- **Lines kept under a party** are written with `party=` (they were an error in M1).
- **The record by party.** `balance list` now shows each balance's party, and the replay compares party by party with
  the answer key, which has always kept them.
- The report no longer lists parties among what cannot be given; units of organisation still are (M3).

## What it must do

| Case | Test | Result |
|---|---|---|
| The setup | `crates/ledger-sim/tests/replay.rs`, `the_setup_comes_first_through_the_same_commands`: accounts, the item, the three parties (exact arguments; the supplier an organisation), the openings, the day | Passed |
| A party line | `a_line_kept_under_a_party_names_it` (`account=RECEIVABLE,amount_minor=500,currency=SGD,party=P-ALICE`) | Passed |
| The report | `the_replay_passes_when_every_outcome_and_the_record_agree_with_the_answer_key` (units still said; parties no longer) | Passed |
| **The month** | `crates/ledgerd/tests/first_day.rs`, `the_whole_month_of_the_shop_agrees_with_the_answer_key`: 28 days, 165 steps, 12 balances equal to the answer key, among them the receivable kept for `P-ALICE`; the nine planted cases (oversells, unbalanced entries, last units) each come back as the answer key says | Passed |
| W1-001 and the two days | Still pass; W1-001 now counts 19 steps and events (three parties in the setup) | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo build -p tql -p ledger-sim
scripts/capped cargo test -p ledger-sim --test replay
scripts/capped cargo test -p ledgerd --test first_day -- --nocapture
verification/M2/T3-sim-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T3-sim.red.log` (29 Nov, 05:35 UTC) | The changed and new tests before the code: four fail; the month stops at day 3 ("M1 has no parties") |
| `evidence/T3-sim.green.log` (29 Nov, 05:55 UTC) | The replay's 12 tests and the three end-to-end runs pass; the reports are printed: the month, 165 steps, 12 balances, PASSED |
| `evidence/T3-sim-check.green.log` | The whole check: 199 Rust tests (the month among them), the crate graph (6 crates, 6 edges, all allowed), 43 guardrail tests, 32 tool tests, the secret scan, the evidence audit |

## The tests were tested

| Evidence | What it shows |
|---|---|
| `evidence/T3-sim-mutation.red.log` (29 Nov, 05:55 UTC) | Four breaks, four caught, each built into `ledger-sim` and run against the real service: a line written without its party (caught by the unit test and the month); no party in the setup (the setup test, W1-001 and the month); a supplier added as a person (the setup test); the record read without its parties (the month) |

## What self-verification found

- **The answer key and the kernel agree on a whole month**, written independently: every planted refusal comes back by
  the rule the answer key names, and every balance, party by party, is equal.
- **W1-001's counts move with the setup:** 16 steps and events in M1, 19 now. The test says why.
- One choice is a guess and is labelled as such: a party's kind is taken from its role, because the world does not
  give it.

## Not covered

- `office-tiny`, the goods-free world: it needs organisation units and leave rules (M3, M5).
- Holds and reversals in the answer key: they come with tasks 4 and 6, test first in the simulator.

## Screenshots

| Image | What it shows |
|---|---|
| `evidence/T3-sim.red.png`, `evidence/T3-sim.green.png` | The tests failing, then passing, with the month's report |
| `evidence/T3-sim-mutation.red.png` | The four breaks, each caught by name |
| `evidence/T3-sim-check.green.png` | The whole check, all passed |
