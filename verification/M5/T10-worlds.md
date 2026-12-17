# Verification report: M5, task 10: the worlds

| | |
|---|---|
| Milestone | M5 Dictionary, rules, calculations |
| Task | T10 of `docs/design/m5-dictionary-rules-calculations.md` ("Task 10 in detail"; section 11, fixtures) |
| Cases | SIM-* of both worlds, again; CAL-003 and CAL-004 against the answer key's own formula |
| Date | 5 December 2026 |
| Verdict | **Verified.** Both worlds set up M5's fixtures through `tql` and run end to end through the real service, every outcome and the record at the end agreeing with the answer key. The shop writes its fields and two dated limits: its answer key holds each journal over the limit of its day (three in the 28 days of seed 7), and the service holds the same ones, by the same rule. The office writes its fields, the leave table and three calculations; day 1 credits leave by `calculation post`, each reply equal to the answer key's own `leave_days`; a planted promotion is rechecked, and the difference the answer key's own pro rata works out is the one credited |

## What was built

- **`ledger-sim`, the set-up (`world.rs`):**
  - **New fixtures:** `Field`, `RateTable` with `RateRow`, `Calculation` and `Rule`. Items carry their field values;
    a party's facts are its values for the business's fields.
  - **The shop:**
    - fields `season` (choice, default SS26; the shoes are AW26), `cost_note` (class cost), `warranty_months`
      (whole) and the supplier's `bank_account` (class bank);
    - `journal.limit.nov` (`amount > 500.00` to 30 November 2026) and `journal.limit.dec` (`amount > 300.00` from
      1 December).
  - **The office:**
    - fields `grade` (effective) and `joined` (fact);
    - `leave_days` (G2 14, G3 16 from 1 January 2026);
    - `leave_entitlement` (adjust), `sample_keep` and `sample_flag`.
- **The answer key's own readings:**
  - `journal_limit`: a rule's limit as a number of cents, with its dates, never the expression. The money counted
    is the journal's lines of zero or more, as the gate counts it.
  - `prorated`: parts weighted by days, half to even to a tenth of a day. Neither shares code with the service.
- **The commands:**
  - `Outcome::Held`: not refused, not recorded.
  - `Command::call` for commands that are not journals (`calculation.post`, `party.update`, `calculation.recheck`),
    with their inputs and, for a post, the value the reply must give.
- **The generator:**
  - a journal over the limit of its day is held, and the key does not take it;
  - the office's day 1 is two calculation posts;
  - on day 2, P-MEI is promoted to G3 from 1 July and rechecked.
- **`ledger-sim`, the replay (`replay.rs`):**
  - **The set-up, in order:** the tree, the fields, accounts, items and parties with their values (parties in force
    from 1 January of the world's first year), tables and rows, calculations, rules, openings.
  - **Each step:** a held step must leave with exit 3 naming the rule, and a calculation post's reply must give the
    answer key's value.
- **`tql apply`** reads the registry again after a `field` line (see below).

## What it must do

| Case | Test | Result |
|---|---|---|
| The shop's set-up: its four fields, `season`'s choices and default, the two limits with their dates | `the_shop_sets_up_its_fields_and_its_limits` | Passed |
| The office's set-up: grade effective, joined a fact, the leave table, three calculations with their policies | `the_office_sets_up_grade_joined_the_leave_table_and_three_calculations` | Passed |
| The set-up writes fields before the records, tables before rows before calculations, and a party with its values in force from 1 January; the shop's two rules | `the_set_up_writes_fields_before_the_records_that_carry_them` | Passed |
| A journal is held only above the limit in force on its day (300.00 recorded, 300.01 held; 400.00 in November recorded) | `a_journal_is_held_only_above_the_limit_in_force_on_its_day` | Passed |
| The shop's month: each held journal is over its day's limit by the rule named; no recorded one is | `the_shop_month_holds_what_passes_the_limit_and_records_the_rest` | Passed (three held) |
| Day 1 of the office: two calculation posts, their values (15.0, 18.0) and movements as `leave_days` works them out | `day_one_credits_leave_with_calculation_post_as_the_answer_key_works_it_out` | Passed |
| The pro rata by hand: 15 × 181 + 17 × 184 over 365 is 16.0; halves to even | `prorated_weighs_each_part_by_its_days_and_rounds_half_to_even` | Passed |
| The office's planted promotion (G3 from 1 July) and its recheck, worth one day | `the_office_plants_a_promotion_and_rechecks_it` | Passed |
| SIM-001 to SIM-009 and the worlds' own tests, again (`world.rs`, `replay.rs`, `tql_file.rs` and the rest of `ledger-sim`) | `cargo test -p ledger-sim` | Passed |
| The office's 28 days through `tql` and the real service: replay PASSED; two first values and one adjustment of 1.0 | `the_office_month_credits_leave_by_calculation_and_agrees_with_the_answer_key` (`crates/ledgerd/tests/office_world.rs`) | Passed (69 steps) |
| The shop's 28 days through `tql` and the real service, with fields, rules and holds | `the_whole_month_of_the_shop_agrees_with_the_answer_key` (`first_day.rs`) | Passed (174 steps) |
| W1-001 and the shop as a file applied twice (CLI-012, SIM-006) | `first_day.rs`, `apply_file.rs` | Passed |

## Run it again

```
scripts/capped cargo test -p ledger-sim
scripts/capped cargo build -p tql -p ledger-sim
scripts/capped cargo test -p ledgerd --test office_world --test first_day --test apply_file
CARGO_INCREMENTAL=0 timeout 3500 verification/M5/T10-worlds-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T10-worlds.red.log` | Before the code: the new tests do not build (17 errors: no fields, rules, `journal_limit`, `prorated`, `Held`) |
| `evidence/T10-worlds.green.log` | After: `ledger-sim`'s tests, `tql`'s, and both worlds through the real service |
| `evidence/T10-worlds-mutations.log` | Eight breaks, eight caught |

## The tests were tested

Eight breaks in `T10-worlds-mutations.sh`, each caught:
- **The limit:**
  - the answer key never holding;
  - holding at exactly the limit;
  - the generator recording a journal over the limit.
- **The leave:**
  - the pro rata not weighted by days;
  - the answer key working out another value than the service: the replay must see the disagreement.
- **The set-up:**
  - no fields written;
  - the parties not in force from the first of the year.
- **`tql apply`:** not reading the registry again after a field line.

## What self-verification found

- **`tql apply` refused a world's own fields.** It read the registry once, before the file. A field added by the file
  was unknown to it, so the shoes' `--season` was refused as invalid (exit 4) before it reached the service. The item
  was never added, and every later line on those SKUs failed. A single command reads the registry afresh, so only
  files were affected. `tql apply` now reads the registry again after each `field` line that succeeds. A break holds
  that.
- **A held payment is not a sale yet.** The shop's own test, "the pairs with customers, times the price, are the
  sales", failed once payments over the limit were held: the shoes left, and the money waits for a person's
  approval. The test now counts the held payments' sales beside the recorded ones. The world does not approve them:
  it runs as one credential, and approving one's own command is a person's step.
- **Deliberate lists, updated with M5's set-up:**
  - the replay's order of set-up steps and the shoes' and P-ALICE's arguments;
  - W1-001's count, from 22 steps and events to 28 (four fields and two rules);
  - the worlds' rules that every command is a journal and every refusal is planted. A held journal is not
    planted: it comes from the limit.
- **SIM-006's check of a file against the service's descriptions** is made before the file runs, so it counts the
  fields the file itself adds as inputs of their record type.
- **Parties in force from the first of the year.** Without it a party added on the day the replay runs would leave a
  part of the year with no version, and would count for nothing there. That would be right for a party who joined in
  the year, but wrong for a fixture. A test holds the flag.

## Not covered

- **Held journals are not approved in the worlds** (see above). Approval has its own tests (M4, task 5).
- **The comparison of the record with the answer key** is made at the end of the last day, with every step's outcome
  on the way. A comparison at each day end would need the replay to stop at each one.
- **The office has no expression rule.** Rules are proved at the gate (task 6) and in the shop's limits here.
- **`sample_keep` and `sample_flag`** are defined in the office but not posted. Their policies are proved at the
  gate (task 9).
