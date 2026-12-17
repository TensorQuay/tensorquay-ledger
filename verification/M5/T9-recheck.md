# Verification report: M5, task 9: values over a period, recheck and explain

| | |
|---|---|
| Milestone | M5 Dictionary, rules, calculations |
| Task | T9 of `docs/design/m5-dictionary-rules-calculations.md` ("Task 9 in detail"; sections 6.6, 8.4) |
| Cases | CAL-004, CAL-005, CAL-006, CAL-007, CAL-008, CAL-011, CAL-012, CAL-014, CAL-015 (and CAL-013's explain) |
| Date | 5 December 2026 |
| Verdict | **Verified.** A value is computed over its period in parts, cut by each day an effective input changes, and weighted by days. A change to an input that a value read makes a recheck due, once per command. The job runs it: by the calculation's policy it adjusts by the difference (naming the change as its cause), keeps, or flags one task for a person. A recheck never repeats itself, and its dry run writes nothing. `explain` shows a value's formula, version and inputs, or the chain behind a balance with each cause. Through `tql` and the real service, a corrected join day and a promotion each add one day (15.0, then 16.0, then 17.0), and a second recheck writes nothing |

## What was built

- **Migration `0029_recheck.sql`:**
  - **`calculation_context`, replaced:** the period (a year) and its parts. A part is cut by each day inside the
    period on which a version of the party takes effect, a row of a declared table begins, or the day after one ends.
    Each part has the version in force on its first day: effective fields from it, fact fields from the latest. A
    part before the party's first version is left out and counts for nothing.
  - **`derivation_read`** is unique by source *and version*, since a value over parts reads several versions of one
    party.
  - **`record_derivation`** also keeps the value an adjustment adjusts, and its cause.
  - **A recheck due:**
    - triggers on a new party version (if a value was derived for that party) and on a rate row closing (if a value's
      calculation reads its table) call `add_recheck`;
    - `add_recheck` writes one follow-up of the job per event: command `calculation.recheck`, key
      `recheck:<event>`, inputs `{cause}`.
  - **The functions:**
    - `recheck_values`: the values to recheck, each with its policy, what it posted, the values posted so far, and its
      cause (given, or the latest event that superseded what it read);
    - `flag_value`: one open task per value;
    - `close_task`;
    - `explained` and `explain`: one value, or the chain behind a balance with its total.
- **`ledger-control::calculations`:**
  - **`compute`:** each part evaluated, the sum of value × days divided once by the period's days, then rounded.
    `inputs` keeps every part.
  - **`difference`:** the value now against what was posted so far.
- **The gate:**
  - **`calculation.recheck`** (a journal command), with **`calculation.post`** sharing its two steps: computing for a
    party as of a day, and posting a value with its derivation.
  - **`task.close`.**
  - **The read `calculation.explain`**, the formula said in words by the version that made the value.
  - **The registry version** is `m5.9`.
- **`tql explain`** is `calculation explain` under the short name.

## What it must do

| Case | Test | Result |
|---|---|---|
| CAL-004: a promotion from 1 July 2027 makes one recheck due (`recheck:<event>`, its cause the update); the job's round adjusts by 1.0 (15 × 181 + 17 × 184 over 365 = 16.0), naming the promotion; the adjustment keeps its two parts (181 and 184 days) | `cal_004_a_promotion_inside_the_period_adjusts_by_the_difference_naming_its_cause` | Passed |
| A post after a known promotion takes the year in parts (16.0); nothing derived yet, nothing due | `a_post_after_a_known_promotion_takes_the_period_in_parts` | Passed |
| A row taking over inside the period (G2 15 days from 1 July 2027) adjusts by 0.5 | `a_row_taking_over_inside_the_period_adjusts_too` | Passed |
| CAL-005: keep writes nothing; the recheck says 16.0 and "kept" | `cal_005_keep_changes_nothing_in_the_past` | Passed |
| CAL-006: flag opens one task naming 15.0 and 16.0, writes nothing else; a second recheck opens no second task | `cal_006_flag_opens_one_task_and_writes_nothing_else` | Passed |
| CAL-007: the dry run shows the difference 1.0 and "adjusted"; nothing written | `cal_007_a_recheck_dry_run_shows_the_difference_and_writes_nothing` | Passed |
| CAL-011: a recheck after the job's says "unchanged"; nothing written | `cal_011_the_recheck_does_not_repeat_itself` | Passed |
| CAL-012: grade and join day in one command: one recheck due, one adjustment of 2.0 | `cal_012_two_inputs_changed_by_one_command_give_one_adjustment` | Passed |
| CAL-015: the join day corrected: +1.0, its cause the correction | `cal_015_a_corrected_join_date_adds_a_day_linked_to_the_correction` | Passed |
| CAL-008: explain gives the calculation, version 1, the formula and its words, the value, and the inputs (G2, 15 March 2025, 14 days) | `cal_008_explain_gives_the_formula_the_inputs_and_their_values` | Passed |
| CAL-013: after version 2 from 2028, the 2027 value is explained by version 1 and its formula | `cal_013_a_value_is_explained_by_the_version_that_made_it` | Passed |
| CAL-014: explain on the balance: 15.0 (no cause), then 1.0 caused by `party.update`; total 16.0 | `cal_014_explain_on_a_balance_gives_the_chain_each_with_its_reason` | Passed |
| `task.close` closes an open task with a note; closing it again: exit 4 | `task_close_closes_an_open_task_with_a_note` | Passed |
| Through `tql` and the real service, with its job: 15.0 posted; join day corrected, the job adds 1.0; promotion, the job adds 1.0 (two parts); a dry run and a recheck say "unchanged"; `tql explain` gives 15.0, 1.0, 1.0, each adjustment caused by `party.update`, total 17.0; the balance is 17.0 | `cal_004_015_011_014_the_job_rechecks_and_explain_shows_the_chain` (`crates/ledgerd/tests/recheck.rs`) | Passed |

Task 8's tests still pass (`crates/ledger-gate/tests/calculations.rs`, `crates/ledgerd/tests/calculations.rs`), with the
two changes below.

## Run it again

```
scripts/capped cargo test -p ledger-gate --test recheck --test calculations
scripts/capped cargo test -p ledgerd --test recheck --test calculations
timeout 3500 verification/M5/T9-recheck-mutations.sh
timeout 3500 verification/M5/T8-calculations-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T9-recheck.red.log` | Before the code: the 13 new tests fail, and task 8's test of a known promotion fails on its new expectation |
| `evidence/T9-recheck.green.log` | After: 13 and 8 at the gate, 1 and 1 through the real service |
| `evidence/T9-recheck-mutations.log` | Eleven breaks, eleven caught |
| `evidence/T9-T8-calculations-mutations-rerun.log` | Task 8's eleven, four re-pointed to the code as it now runs: eleven caught |

## The tests were tested

Eleven breaks in `T9-recheck-mutations.sh`, each caught by the gate's tests or the proof through the real
service and its job:
- **The period:**
  - the parts not weighted by their days;
  - a version taking effect not cutting the period.
- **When a recheck is due:**
  - a new version of a party making none due;
  - a row closing making none due.
- **The recheck:**
  - the adjustment posting the new value, not the difference;
  - a zero difference still written;
  - what was posted so far counting the first value only, so a recheck repeats itself;
  - keep adjusting;
  - a flag opening a second task while one is open;
  - an adjustment not naming its cause.
- **Explain:** naming the latest version, not the one that made the value.

Task 9 replaced `calculation_context`, which three of task 8's breaks changed, and the line that names the party's
version read. The anchor check refused those four as written ("replaced by 0029_recheck.sql, so the break changes
nothing that runs"; "its text is not found"). They now break the function as it runs. Task 8's eleven were run
again.

## What self-verification found

- **Task 8's test of a known promotion changes its expectation.** Taken as of 1 January it gave 16.0. Over the year in
  parts it is 16 × 181 + 18 × 184 over 365 = 17.0, posted as of January or July alike. This was written in the design
  before the tests. The test also checks that the version named is the one in force on the day posted as of (1, then
  2). Task 8's test of what a derivation keeps now reads the values under `parts`, and the period with its days.
- **A value over parts reads several versions of one party.** `derivation_read`'s key had no version, so the second
  would have collided. It is now unique by version.
- **`ledger-gate` may not depend on `ledger-expr`** (`DEPENDENCIES.md`). The first draft of the recheck added the
  decimals in the gate. The arithmetic is now `ledger-control::calculations::difference`, which gives text.
- **`explain`'s variable `party_id` was ambiguous** with the column of that name. The first run of CAL-014 found it
  (the gate's plain "could not be read or written", with the cause in the service's log).
- **A correction dated "now" cannot follow a version dated later** (M2: a version never takes effect before the one
  it follows). So the proof corrects the join day first, then promotes from 1 July 2027.

## Not covered

- **CAL-012 holds by two things together:** one command writes one version of a party (so one trigger fires), and a
  recheck of a value already adjusted finds no difference. No break separates the per-event key on its own: no
  command in M5 writes two versions or closes two rows at once.
- **A held or refused recheck** opens a task, as any follow-up does (task 7).
- **The adjustment's entry is dated as the first value's** (the start of its day). A business that wants it dated on
  the day of the change can be given that later.
- **Periods other than a year**, and calculations for items, are not built.
- **The dry run is the gate's own** (M4). Its breaks are M4's; here a test shows the recheck's preview writes nothing.
