# Verification report: M2, task 3: who owes

| | |
|---|---|
| Milestone | M2 Kernel |
| Task | T3 of `docs/design/m2-kernel.md` |
| Date | 29 November 2026 |
| Verdict | **Verified**, with the limits listed under "Not covered" |

## What was built

- **`migrations/0006_who_owes.sql`.** Entry lines and balances gain `party_id`. A balance is now kept for each
  account, item or currency, and party: the key of `kernel.balance` is (business, account, variant, currency, party),
  with nulls not distinct, so a line without a party has one balance as before.
  `kernel.post_entry` learns parties:
  - a line may name one, and an unknown party is named, with its line;
  - an account that may not go below zero may not go below zero for any party, so one employee cannot take another's
    days of leave;
  - the refusal says for whom, and only when there is someone (`party` in its facts), so M1's refusals are unchanged;
  - balances are locked in a fixed order: account, then variant or currency, then party.
  Its temporary table has a new name, so no open session keeps the old shape.
- **The gate:** a journal line takes `party`; `balance.list` shows each balance's party and takes `party` as a filter;
  `state.hash` includes the party.

## What it must do

| Case | Test (in `crates/ledger-gate/tests/owes.rs`) | Result |
|---|---|---|
| KER-022 | `ker_022_a_receivable_is_kept_for_the_party_who_owes_it` (120.00 owed by `P-ALICE`; nothing by `P-BOB`; a line without a party has none) | Passed |
| KER-030 | `ker_030_days_of_leave_are_items_kept_for_each_employee` (14 days granted to `P-MEI`, 3 taken, 11 left; no change to the kernel to count days) | Passed |
| A floor for each party | `no_party_may_go_below_zero_where_the_account_may_not` (`P-TOM`, granted nothing, cannot take one; `P-MEI` cannot take 15 of 14; the facts name the party) | Passed |
| An unknown party | `a_party_that_does_not_exist_is_named` | Passed |
| KER-029 | `ker_029_every_balance_is_the_sum_of_its_lines` (party by party) | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo test -p ledger-gate --test owes
verification/M2/T3-owes-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T3-owes.red.log` (29 Nov, 04:35 UTC) | The five tests before the code: all fail; a line does not take a party |
| `evidence/T3-owes.green.log` (29 Nov, 05:17 UTC) | Five pass |
| `evidence/T3-check.green.log` | The whole check: 198 Rust tests, the crate graph (6 crates, 6 edges, all allowed), 43 guardrail tests, 32 tool tests, the secret scan, the evidence audit |

## The tests were tested

| Evidence | What it shows |
|---|---|
| `evidence/T3-owes-mutation.red.log` (29 Nov, 05:18 UTC) | Seven breaks, seven caught on the first run: an unknown party let through; a balance updated for every party at once; a line that forgets its party; a refusal that does not say for whom; a new balance opened for no party; `balance.list` ignoring the party asked for; a balance not showing its party |

## What self-verification found

- Every break was caught on the first run, each by the test it was aimed at.
- **One thing that cannot be tested from outside, and is said so.** `state.hash` includes the party of each balance;
  but the hash also covers the last event, which differs whenever the parties do, so no test can tell the party apart.
  It is kept for the shape of the record, and the break script says why it does not break it.
- All tests of M1 and of tasks 1 and 2 pass unchanged except for the count of migrations: no refusal of M1 changed its
  facts.

## Not covered

- The simulator does not yet write parties: the shop's world from day 3 has lines kept under a party. It learns them
  next, and the replay then runs past day 2.
- Organisation units on lines (M3).

## Screenshots

| Image | What it shows |
|---|---|
| `evidence/T3-owes.red.png`, `evidence/T3-owes.green.png` | The tests failing, then passing |
| `evidence/T3-owes-mutation.red.png` | The seven breaks, each caught by name |
| `evidence/T3-check.green.png` | The whole check, all passed |
