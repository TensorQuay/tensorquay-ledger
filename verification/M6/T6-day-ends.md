# Verification report: M6, task 6: the shop over four weeks, checked at every day end

| | |
|---|---|
| Milestone | M6 Foundation exit |
| Task | T6 of `docs/design/m6-foundation-exit.md` ("Task 6 in detail"; section 10.5) |
| Cases | W1-010, W1-011, W1-012; F-CM-3 for a refused command |
| Date | 5 December 2026 |
| Verdict | **Verified, with a fault found and fixed by a decision.** The shop's four weeks through `tql` agree with the answer key at every one of its 28 day ends. The same seed in a fresh database gives the same tables. The same file applied twice changes nothing. **W1-012 found that a refused command sent again with its key could be recorded when the state had changed:** a refusal is now kept under its key |

## What was built

- **`ledger-sim`, the replay:**
  - a step knows its business day;
  - every day end is compared with the record once the day is over, days without a command included;
  - the first day that differs is named with its balances, and no later day is compared;
  - a run that finds the world already recorded (its first answer a replay: a run resumed after a stop) compares only
    the last day end, and says so;
  - the report says how many day ends were compared.
- **The gate:** a command refused by a rule or an invariant (exit 2) is kept under its key (migration 0033,
  `control.refused_key`). The same request again, by the same actor with the same inputs, gets the same refusal, marked
  as replayed, whatever the state is now. Other inputs or another actor get a conflict. A refusal of permission (exit
  5), a failure of the service, an invalid request and a dry run are not kept. The answer to a key used for another
  request is now one function, `key_conflict`.
- **The fake `tql` of the replay's tests** can answer every call as a replay (`FAKE_REPLAYED=1`).

## What it must do

| Case | Test | Result |
|---|---|---|
| Set-up steps have no day; each command's step has its business day, in order | `steps_carry_their_business_day` | Passed |
| A two-day world whose record holds day 1's balances: day 1's end agrees, day 2's is named as differing, at 2 day ends; the first look at the record comes right after day 1's last command | `every_day_end_is_compared_and_the_first_that_differs_is_named` | Passed |
| Day 1 differs: it is named, and no later day is compared | `a_first_day_that_differs_stops_the_comparisons_there` | Passed |
| A resumed run compares only the last day end, and says so | `a_resumed_run_compares_only_the_last_day_end` | Passed |
| W1-010, W1-011: four weeks of the shop, PASSED at 28 day ends; a second fresh database, the same seed: the same content of every table (accounts, items, variants, parties and their versions, balances, documents, events by number, command, key and digest) | `w1_010_and_w1_011_four_weeks_at_every_day_end_and_the_same_seed_gives_the_same_tables` | Passed |
| W1-012: the 28 days as a file, applied twice. The second time nothing is done: every recorded, held or refused line a replay, and the content unchanged | `w1_012_the_same_file_applied_twice_changes_nothing` | Passed |
| A sale refused for want of stock; the stock arrives; the same key and inputs: the first refusal, replayed, nothing written. A new key runs | `a_refused_command_sent_again_is_refused_again_even_when_it_would_pass_now` | Passed |
| Other inputs, or another actor, under a refused key: a conflict | `other_inputs_or_another_actor_under_a_refused_key_conflict` | Passed |
| Forbidden, then granted: the same request runs | `a_refusal_of_permission_is_not_kept` | Passed |
| A transfer refused for landing outside the units of the actor's grant (a refusal of permission inside the command); granted the root unit, the same request runs | `a_command_that_lands_outside_its_grants_is_not_kept` | Passed |
| The hard stop of task 5 (a resumed run), and every earlier case | `hard_stop.rs`; `scripts/check` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo build -p ledgerd -p tql -p ledger-sim
scripts/capped cargo test -p ledger-sim --test replay
scripts/capped cargo test -p ledger-gate --test keys
scripts/capped cargo test -p ledgerd --test worlds --test hard_stop
CARGO_INCREMENTAL=0 timeout 3500 verification/M6/T6-day-ends-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T6-day-ends.red.log` | Before the code: the replay's new tests do not build (no `day` on a step) |
| `evidence/T6-refused-keys.red.log` | Before the fix: the refused sale is recorded on its second sending; another actor's use of the key is not a conflict |
| `evidence/T6-w1-012.red.log` | Before the fix: the file applied twice records two sales the first run refused (keys 00061 and 00115) |
| `evidence/T6-day-ends.green.log` | After: the replay's tests, the keys' tests, the worlds and the hard stop |
| `evidence/T6-day-ends-mutations.red.log` | Six breaks, six caught (after the test of a refusal inside the command was added: see below) |
| `evidence/T3-bypass-mutations.red.log`, `evidence/T6-rerun-*.red.log` | Task 3's breaks (5 of 5) and M1 task 5's and M4's re-run (11 of 11 each) again, after their lines moved |

## The tests were tested

Six breaks in `T6-day-ends-mutations.sh`, each caught:
- a day end before the last is not compared;
- a run is never told apart as resumed;
- a step does not know its day;
- a refusal is not kept;
- a refusal of permission is kept too;
- a kept refusal answers another actor.

## What self-verification found

- **A refused command sent again with its key was recorded once the state allowed it.** The shop's file applied a
  second time recorded two sales its first run had refused for want of stock, dated weeks in the past (keys
  `shop-tiny-7-00061` and `-00115`). F-CM-3 says a repeat changes nothing. The design said nothing about refused keys.
  **Decided and fixed:** a refusal by a rule or an invariant is kept under its key (`docs/design/m6-foundation-exit.md`,
  the decision in task 6's detail). A corrected command takes a new key.
- **Day ends cannot be compared on a run over a record that already holds the world:** day 1's answer key against a
  record already at day 14. The hard stop (task 5), which runs the world again after each kill, failed on day 1.
  **Fixed:** a run whose first answer is a replay compares only its last day end, and says so.
- **The first plan for naming a differing day tampered with a balance between two runs,** which fails for the same
  reason. The test uses the replay's fake program instead: day 1's balances, so day 1 agrees and day 2 is named.
- **One break went unnoticed at first: "a refusal of permission is kept too".** A refusal by the permission check
  comes back before the command runs, so it never reaches the code that keeps refusals. The test of it held whatever that
  code did. A refusal of permission can also come from inside the command: a transfer that lands outside the units of
  the actor's grant. A test of that path now holds it, and the break is caught.
- **Two grants of one role on two units do not reach together.** A manager granted the shop and, separately, the
  warehouse is refused a transfer between them; a grant at a unit above both allows it. That is M3's behaviour (each grant
  is judged on its own), not this task's, and is noted for the founder and M7: whether grants of one role should add up.
- **The answer to a used key was written twice** (a recorded key and a kept refusal). It is one function now. Two
  earlier breaks (M1, M4) pointed at it and were re-pointed and run again.

## Not covered

- **A refusal of permission is not kept,** so a file applied again after a grant runs what was forbidden the first time.
  That is the point of not keeping it; it is said here so that it is a choice, not a gap.
- **The kept refusals are never cleared.** A business with many refusals keeps a row each, small. A clean-up after a
  time is a decision for later.
