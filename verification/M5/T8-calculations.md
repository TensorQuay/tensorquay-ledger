# Verification report: M5, task 8: rate tables and calculations

| | |
|---|---|
| Milestone | M5 Dictionary, rules, calculations |
| Task | T8 of `docs/design/m5-dictionary-rules-calculations.md` ("Task 8 in detail"; sections 5.2, 5.4, 6.6, 8.2, 8.3) |
| Cases | CAL-001, CAL-003, CAL-009, CAL-010, CAL-013 |
| Date | 5 December 2026 |
| Verdict | **Verified.** Rate tables hold rows by date: a row that takes over closes the open one the day before, and two rows of the same keys never cover the same day. A calculation's formula reads only the fields and tables it declares, checked when it is defined. `calculation.post` computes a calculation for a party as of a day: the version in force then, effective fields as of the day and fact fields as known now, the rows in force. It rounds half to even to the output's scale, posts the value as an entry, and keeps a derivation naming the calculation, its version, the party's version and each row it read. Through `tql` and the real service, P-MEI's 2027 entitlement is credited as 15.0 days |

## What was built

- **Migration `0028_calculations.sql`:**
  - **A field's time:** `foundation.field_def.time_kind`, `effective` (the default) or `fact`; `field.add` and
    `field.update` take it (`kernel.set_field_time`, called by `define_field` and `change_field`).
  - **The tables:**
    - `control.rate_table` and `control.rate_row`;
    - `control.calculation`, by code and version;
    - `control.derivation` and `control.derivation_read`, which nothing may change. A derivation keeps:
      - what it posted (`posting`: to, from, sku), so that task 9's adjustment posts between the same accounts;
      - the values it read (`inputs`: the record's fields, the period, the day, each row's values), for `explain`.

      `derivation_read` is indexed by source for task 9's recheck.
  - **Rows apart:** a constraint trigger refuses two rows of a table and the same keys whose days overlap
    (`raterow.overlap`, exit 2). `set_rate_row` locks the table's row first.
  - **The functions:**
    - `define_rate_table` and `set_rate_row`: values checked against the table's types; the open row of the same keys
      that began earlier is closed the day before;
    - `find_rate_row`;
    - `define_calculation`: the next version takes over from its day, and the one before ends the day before;
    - `calculation_schema`: the types of what a formula declares;
    - `calculation_context`: what a post reads as of a day;
    - `record_derivation`.
- **`ledger-expr`:** `Checked::evaluate_reading` evaluates and says which rows its lookups found. `evaluate` is
  unchanged for its callers.
- **`ledger-control::calculations`:** the schema of what a calculation declares (`record`, `period`, `as_of`, its
  tables), the formula's check (it must give a number), and `compute`: the facts and rows from what the database
  read, evaluation, rounding, and the rows read.
- **The gate:**
  - **Configuration:** `ratetable.define`, `raterow.set` and `calculation.define`. The last checks its formula in the
    command's transaction, against the fields and tables the database knows (exit 4, naming what it read without
    declaring).
  - **`calculation.post`** is in the group `journal`, as it writes an entry. An evaluation error refuses it (exit 2,
    rule `calculation.evaluate`), naming the calculation, the party, the day and the error.
  - **The read `raterow.find`.**
  - **The registry version** is `m5.8`.

## What it must do

| Case | Test | Result |
|---|---|---|
| CAL-001: the lookup either side of 1 January 2027 finds the old row (closed on 31 December) and the new | `cal_001_a_lookup_by_date_finds_the_row_in_force` | Passed |
| CAL-009: a row of the same keys from the same day, and one inside a closed row: exit 2, `raterow.overlap`; a value not of its type: exit 4 | `cal_009_rows_of_the_same_keys_never_cover_the_same_day` | Passed |
| CAL-003: P-MEI's 2027 entitlement is 15.0 days on `LEAVE-ANNUAL` under P-MEI; the derivation names `leave_entitlement` version 1, P-MEI's version 1 and the `G2` row; two reads kept; the posting and the values read (G2, 15 March 2025, the period, 14 days) kept | `cal_003_the_entitlement_is_credited_with_where_it_came_from` | Passed |
| An effective field as of the day, a fact field as known now: a promotion from 1 July 2027 and a corrected join day give 16.0 on 1 January (still G2, two full years) and 18.0 on 1 July | `an_effective_field_is_read_as_of_the_date_and_a_fact_as_known_now` | Passed |
| CAL-010: a formula reading an undeclared field, an undeclared table, or giving true or false: exit 4, naming it | `cal_010_a_formula_reads_only_what_it_declares` | Passed |
| CAL-013: version 2 from 2028; a 2027 post names version 1, a 2028 post version 2, the first value still version 1 | `cal_013_a_new_version_takes_over_from_its_date_and_the_old_keeps_its_values` | Passed |
| A lookup with no row refuses the post (exit 2), naming the calculation and "no row" | `a_lookup_with_no_row_refuses_the_post` | Passed |
| Rounded half to even: 3.5 to 4, 2.5 to 2 | `the_value_is_rounded_half_to_even_at_its_scale` | Passed |
| CAL-003 through `tql` and the real service: the set-up, an undeclared field (exit 4), an overlapping row (exit 2), then `calculation post` crediting 15.0 days with its derivation, and the balance | `cal_003_the_entitlement_is_credited_through_tql_with_its_derivation` (`crates/ledgerd/tests/calculations.rs`) | Passed |

The reply of `calculation post` through `tql`, from the green log:

```
{"derivation":{"as_of":"2027-01-01","calculation":"leave_entitlement","id":"…","party":"P-MEI","party_version":1,
 "rows":[{"keys":["G2"],"table":"leave_days","valid_from":"2026-01-01"}],"version":1},"entry_id":"…","value":"15.0"}
```

## Run it again

```
scripts/capped cargo test -p ledger-gate --test calculations
scripts/capped cargo test -p ledgerd --test calculations
timeout 3500 verification/M5/T8-calculations-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T8-calculations.red.log` | Before the code: 8 of 8 fail |
| `evidence/T8-calculations.green.log` | After: the gate's 8, the service's 1, and `ledger-expr`'s own tests unchanged |
| `evidence/T8-calculations-mutations.log` | Eleven breaks, eleven caught |
| `evidence/T8-T3-values-mutations-rerun.log` | Task 3's eighteen breaks, run again on the changed evaluator: eighteen caught |

## The tests were tested

Eleven breaks in `T8-calculations-mutations.sh`, each caught by the gate's tests or the proof through the real
service:
- **Rows:**
  - two rows of the same keys covering the same day;
  - the open row not closed when another takes over.
- **What a value reads:**
  - the version not chosen by date (the latest always);
  - a fact field read as in force on the day;
  - an effective field read as known now;
  - the formula not checked against what it declares.
- **The value:**
  - a lookup with no row taken as zero;
  - the value not rounded to its scale.
- **The derivation:**
  - it does not name the party's version it read;
  - it keeps none of the values it read;
  - the evaluator does not say which rows it read.

`ledger-expr`'s evaluator changed (it now records the rows it reads), so task 3's eighteen breaks were run again:
eighteen caught (`evidence/T8-T3-values-mutations-rerun.log`).

## What self-verification found

- **A list input takes at least one code.** CAL-010's test declared `"tables": []` for a formula with no table. The
  gate refuses an empty list before the command runs, so the refusal would not have named the table. The test now
  leaves the input out, as a calculation with no table does. Changed after the red run, before the code.
- **The rounding test could not tell half to even from half up.** 14 / 4 = 3.5 goes to 4 either way. It now also
  posts (14 + 6) / 8 = 2.5, which half to even takes to 2 and half up to 3. Written after the code.
- **"In force on a day" is at the day's start.** A first draft took any version that began during the day. It now
  takes the version in force at 00:00 in the business's time zone. A party's versions never take effect before the
  one they follow (M2), so the latest such version is the one.
- **What task 9 needs of a derivation is kept now.** Drafting task 9 showed that an adjustment must post between the
  first value's accounts, and that `explain` must show the values read. A first run of the code kept neither. Both
  columns were added before the merge, with a test and a break.
- **The rows read are matched as values, not as text.** Writing a key back as text would print a number key as
  `14.0` where the row keeps `14`. The calculator now hands back the database's own rows that it read.

## Not covered

- **A value over a period whose inputs change inside it** (computed in parts by days, CAL-004), the recheck, keep and
  flag, and `explain` are task 9's. Task 8 computes as of one day.
- **A rule on `calculation.post`** sees it as a journal command without lines (as for `hold.void`): its value is
  computed inside the command. A rule on the entry's quantity does not apply to it yet.
- **`calculation.retire`** and a listing of rate rows (`raterow list`) are not built. `raterow.find` answers the
  question CAL-001 asks.
- **Party records only.** A calculation is for a party in M5; items come when a module needs them.
