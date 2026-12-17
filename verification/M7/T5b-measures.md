# Verification report: M7, task 5b: the business's own measures

| | |
|---|---|
| Milestone | M7 Shared services |
| Task | T5b of `docs/design/m7-shared-services.md` ("Task 5b in detail") |
| Cases | RPT-007, RPT-008, RPT-014 (`docs/design/test-cases/phase-1-first-shop.md`, section 4) |
| Date | 6 December 2026 |
| Verdict | **Verified.** The business defines a measure of its own as arithmetic over base measures; it is checked before anything is written, worked out in the service for each row, and never reaches SQL. A column, a table, a function outside the language or SQL in an expression is refused and named. A base measure cannot be written, changed or retired by any command or by the service's role |

## What was built

- **`measure.define`, `measure.retire`** (commands, group `configuration`) and **`measure.list`** (a read, group
  `journal-read`). Registry `m7.4`.
- **A business measure** is arithmetic over base measures of one subject, in the expression language of M5. The gate
  checks it (`ledger_control::reports::check_measure`) in the command's own transaction before anything is written.
- **Asked for,** the statement sums the base measures it reads, each once; the service works the value out for each
  row and rounds it half to even to its places. The expression never reaches SQL.
- **Migration 0042:** the column `places`; `control.define_measure` and `control.retire_measure`, which write a
  business measure and nothing else.
- **The answer** gains `notes` (a measure that could not be worked out for some rows, how many, why), and for a
  business measure `uses`: each base measure it read, with its version.

## What it must do

| Case | Test | Result |
|---|---|---|
| RPT-007: `avg_line = amount_total / line_count`: 5625.00 for CASH (22,500 over 4 lines); the answer names the measure's version and expression and both base measures with their versions; a manager of one shop gets that shop's figure. Defined again: version 2, version 1 retired by the same event. The list shows the core's seven and the business's one. Retired: asking for it is an unknown measure; defined once more: version 3 | `rpt_007_a_business_measure_combines_measures` | Passed |
| RPT-007 through `tql`, on a week of the shop: for every money account the value equals the two measures divided, to two places; `tql measure list`; `tql measure retire` | `rpt_007_a_measure_of_the_business_s_own_through_tql` | Passed |
| A row that cannot be worked out (money out over money in, where nothing came in): no value there; the row's other values stand; a note says which measure, one row, "division by zero" | `a_row_a_measure_cannot_be_worked_out_for_is_empty_there_and_the_answer_says_so` | Passed |
| RPT-008: a column (`amount_minor * 2`), a table (`kernel.event`), a function not of the language (`pg_sleep(1)`), SQL (`(select 1)`, `; drop table`), not a number, no measure, no expression: each exit 4, naming what is unknown; no event and no measure is written; a dry run of a good one writes nothing | `rpt_008_a_business_measure_cannot_reach_outside_the_model`, `rpt_008_a_business_measure_reads_base_measures_and_nothing_else` | Passed |
| RPT-014: `measure.define` with an aggregate, a column or a kind: an input it does not have, exit 4. A base measure's code is not the business's to define or retire ("the installer's"). Manager, accountant and staff: exit 5. The service's own role outside the gate cannot insert, update or call the function. What the function writes is a business measure with no aggregate and no column | `rpt_014_the_base_measures_are_the_installer_s` | Passed |
| The builder: the answer's columns are the question's own; each base measure is summed once in any order of asking; rounding half to even (0.625 gives 0.62); a base measure that is gone is a fault when the measure is asked | four tests of `crates/ledger-control/tests/reports.rs` | Passed |
| Every earlier case | `scripts/check` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo build -p ledgerd -p tql -p ledger-sim
scripts/capped cargo test -p ledger-control --test reports
scripts/capped cargo test -p ledger-gate --test measures
scripts/capped cargo test -p ledgerd --test reports
CARGO_INCREMENTAL=0 timeout 7200 verification/M7/T5b-measures-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T5b-builder.red.log` | Before the code: no `check_measure`, no row worked out |
| `evidence/T5b-gate.red.log` | Before the code: four tests fail; there is no `measure.define` |
| `evidence/T5b-measures.green.log` | After: the builder, the gate's measures and reports, the registry's version and handlers, the functions the service's role may call, the shop through `ledgerd` and `tql`, the served commands, the migrations |
| `evidence/T5b-measures-mutations.red.log` | Sixteen breaks, sixteen caught |
| `evidence/T5b-rerun-T5-reporting.red.log` | Task 5's break script run again (this task changed its files): 23 of 23 |

**One test was written after its code:** the measure through `tql`. The builder's and the gate's tests were red first.

## The tests were tested

Sixteen breaks in `T5b-measures-mutations.sh`, each caught:

- **The functions (migration 0042):**
  - defining a measure again leaves its earlier version live;
  - a retired measure is still a measure;
  - a base measure is retired by the business;
  - a measure's places may be any number;
  - the next version is not the next.
- **The builder:**
  - a base measure's code is the business's to define;
  - an expression that is not a number is a measure;
  - a business measure is not rounded to its places;
  - a row that cannot be worked out does not say so;
  - what a business measure reads is summed only when asked for;
  - what a business measure reads is summed again when asked for;
  - a model's business measure may have any places.
- **The gate:**
  - the answer leaves out its notes;
  - the answer does not say what a business measure read;
  - the model leaves out the business's measures;
  - a retired measure stays in the model.

Task 5's twenty-three breaks were run again, because this task changed the builder and the gate's report: all caught.

## What self-verification found

- **`line_count` counts every line, so a question with it shows every account.** My first test expected only the
  money accounts for `avg_line` beside `line_count`. The quantity accounts were there too, with 0.00. That is the rule
  of task 5 (a count says something of every line), so the test asks for the money accounts.
- **A check in the database was unreachable.** `control.define_measure` first refused a base measure's code in words.
  The gate refuses it before, so no test could reach that line, and the index of one live measure for a code refuses
  it anyway. The line is gone; the index stays the last guard.
- **A row's values come in the statement's order, not the question's.** A test of mine gave them in the question's
  order and read the wrong measure as empty. The builder documents the order: the groupings, the base measures asked
  for in the order asked, then those only a business measure reads.

## Not covered

- **A business measure over business measures.** It reads base measures only, so no chain can loop.
- **Fields, field classes, a pack's measures, the office's leave:** task 5c. **Saved reports:** task 5d.
- **A unit for a business measure's value.** It is a number; whether it is money, a ratio or a count is the
  business's to know. Money stays in minor units inside an expression.
