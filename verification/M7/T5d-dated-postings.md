# Verification report: M7, task 5d: a posting says when it takes effect

| | |
|---|---|
| Milestone | M7 Shared services |
| Task | T5d of `docs/design/m7-shared-services.md` ("Task 5d in detail") |
| Cases | KER-033, KER-034 (`docs/design/test-cases/phase-0-foundation.md`); RPT-002 month by month (`phase-1-first-shop.md`, section 4) |
| Date | 6 December 2026 |
| Verdict | **Verified.** A posted hold and a reversal take effect on the day the command gives, or now. With every posting of the office's year carrying the world's day, RPT-002 holds month by month: at each of the twelve month ends, leave credited and taken by person, grade, unit and month equals the answer key's |

## What was built

- **`hold.post` and `event.reverse` take `effective_at`:** the entry they write takes effect then. Not given, it is
  the service's clock, as before. A time that does not read is refused, exit 4. Registry `m7.5`.
- **Migration 0044:** `kernel.resolve_hold` and `kernel.reverse_event`, each its latest definition with one change:
  the entry it writes is given the command's `effective_at`.
- **The simulator:**
  - the answer key keeps each movement under the day it takes effect: the day of its command, or for a recheck the
    day the value it adjusts was computed as of, which is where the service puts it (M5);
  - `ledger-sim world --moved-as-of`: what had come in and gone out of each balance by each day, as the whole
    world's record tells it at its end;
  - the replay gives the world's time to `hold.post` and `event.reverse`, as it does to `journal.post`.
- **A quantity that sums nothing keeps its four places** (`0.0000`, not `0`).

## What it must do

| Case | Test | Result |
|---|---|---|
| KER-033: a hold posted with a day: the entry is of that day; a part posted with a day, half past midnight in Singapore: that business day; with no day: the service's day. A report by day tells it so. A time that does not read: exit 4, and the hold is still a hold. A hold is still resolved once. The balance is what was posted, whatever the days | `ker_033_a_posted_hold_says_when_it_takes_effect` | Passed |
| KER-034: a journal reversed with a day: the reversal is of that day; with no day: the service's day. By month, March holds both sales and April takes the first back. An event is still reversed once; a time that does not read: exit 4; the reversal still points to what it reverses | `ker_034_a_reversal_says_when_it_takes_effect` | Passed |
| **RPT-002, month by month:** the office's year through `tql`. At each of the twelve month ends, leave credited and taken up to that day equals the answer key's: by person; by grade as the grades stand that day (one person is promoted from 1 July); by unit; and for the month itself | `rpt_002_the_office_s_leave_by_person_grade_unit_and_month_equals_the_answer_key` | Passed |
| RPT-002, the whole year (task 5c) | `rpt_002_the_office_s_year_of_leave_by_person_grade_and_unit_equals_the_answer_key` | Passed |
| The answer key: a movement under the day it takes effect; a correction made later of an earlier day's value counts by that day; a refused movement is under no day. The program's `--moved-as-of`: on the office's second day a promotion is rechecked, and the day more is of the first day | `the_answer_key_keeps_a_movement_under_the_day_it_takes_effect`, `the_program_prints_a_world_its_planted_cases_and_its_day_ends` | Passed |
| Every earlier case: holds, history, documents, the property test, the office's year at 365 day ends | `scripts/check` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo build -p ledgerd -p tql -p ledger-sim
scripts/capped cargo test -p ledger-sim
scripts/capped cargo test -p ledger-gate --test dated_postings
scripts/capped cargo test -p ledgerd --test reports
CARGO_INCREMENTAL=0 timeout 7200 verification/M7/T5d-dated-postings-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T5d-gate.red.log` | Before the code: "effective_at: not an input of this command" |
| `evidence/T5d-sim.red.log` | Before the code: the answer key has no day |
| `evidence/T5d-dated-postings.green.log` | After: the simulator, the builder, the gate's dated postings, holds, history, reports and registry, the office through `ledgerd` and `tql`, the migrations |
| `evidence/T5d-dated-postings-mutations.red.log` | Seven breaks, seven caught |
| `evidence/T5d-rerun-*.red.log` | Seven earlier break scripts run again: all caught |

The month-by-month test was written in task 5c and failed there; that failure is this task's red.

## The tests were tested

Seven breaks in `T5d-dated-postings-mutations.sh`, each caught:
- a posted hold takes effect at the service's clock, whatever day it is given;
- a reversal takes effect at the service's clock, whatever day it is given;
- the replay does not give the world's time to a posted hold;
- a recheck's adjustment is kept under the day of its command;
- a movement counts before the day it takes effect;
- a movement of the day itself is left out;
- a movement is kept under no day.

The month-by-month test of the office's year catches six of the seven.

**Seven earlier scripts were run again,** because this task replaced two kernel functions and changed the builder:

| Script | Why | Result |
|---|---|---|
| M2 `T4-holds` | Six breaks re-pointed into `kernel.resolve_hold` of migration 0044 | 18 of 18 |
| M2 `T5-documents` | Two re-pointed | 9 of 9 |
| M2 `T6-history` | Five re-pointed into `kernel.reverse_event` of 0044 | 11 of 11 |
| M2 `T9-property` | Five re-pointed | 8 of 8 |
| M7 `T5-reporting`, `T5b-measures`, `T5c-fields` | The builder changed (a quantity's four places) | 23 of 23, 16 of 16, 15 of 15 |

## What self-verification found

- **Eighteen breaks of M2 pointed into the two functions this task replaces.** The check named them (BLD-013). They
  point at migration 0044 now, and the four scripts were run again.
- **A recheck needed no change in the service, only in the answer key.** The service already puts a recheck's
  adjustment on the day of the value it corrects (M5). The answer key counted it on the day of the command. It keeps
  the day it takes effect now, so the two agree by period.
- **A quantity of nothing was written `0` beside `3.0000`.** A sum over no line gave a whole zero. It keeps four places.
- **A new line of mine repeated an older break's text** (M5, task 10, in the replay). The check named it; the line
  is written another way.

## Not covered

- **`hold.void` with a day.** A void posts nothing and no report reads it.
- **A recheck with a day of its own.** Its adjustment belongs to the day of the value it corrects.
- **A limit on how far back or ahead a posting may be dated.** A closed period is the shop track's (M8).
