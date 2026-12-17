# Verification report: M7, task 5c: a record's fields as groupings

| | |
|---|---|
| Milestone | M7 Shared services |
| Task | T5c of `docs/design/m7-shared-services.md` ("Task 5c in detail") |
| Cases | RPT-002 (the year; month by month is not yet proven, see below); RPT-006 for a grouping (`docs/design/test-cases/phase-1-first-shop.md`, section 4) |
| Date | 6 December 2026 |
| Verdict | **Verified, with one part of RPT-002 open.** A field of the dictionary on a party or an item groups and filters a report, read as it stands on the period's last day; a field of a class the asker does not hold is refused, not emptied. On the office's year, leave by person, by grade and by unit equals the answer key's. **Not proven: the same month by month.** The record's days are not the world's for two commands; task 5d lifts that |

## What was built

- **A field of the dictionary on a party or an item is a grouping and a filter:** `party.grade`, `item.brand`.
- **Read as of a day:** the record's fields as they stand on the last day of the period, or on the business's today.
  An effective field is of the version in force by the end of that day; a fact is the latest known. The answer says
  the day in `fields_as_of`.
- **Field classes:** a field of a class the asker does not hold is refused, exit 5, naming the field and its class.
  The function that reads the fields also gives a session only the classes it holds.
- **Migration 0043:** `party_column` and `item_column` on a subject; `party_id` and `item_id` on the journal's view;
  `control.record_fields_on(kind, day)`.
- **The simulator's answer key** keeps what came in and what went out of each balance (`ledger-sim world --moved`).

## What it must do

| Case | Test | Result |
|---|---|---|
| RPT-002 at the gate: what each party owes by `party.grade`. Up to June 2027 the promoted party counts under G2; for the whole of 2027 under G3; as of 30 June G2 and as of 1 July G3, the day the promotion takes effect; with no period, as of the business's today, and the answer says that day. A party that did not exist yet has no grade. A line with no party is in the row with no value | `rpt_002_a_party_s_field_groups_as_it_stands_on_the_period_s_last_day` | Passed |
| A fact corrected in a version that takes effect later is the corrected value as of an earlier day; a record that did not exist has no fact; a filter on a field, with and without grouping by it; an item's field; a party's and an item's field in one question | `a_fact_is_the_latest_known_a_filter_reads_a_field_and_an_item_s_field_groups` | Passed |
| RPT-006 for a grouping: the owner groups by a field of the class `cost`; a clerk who reads the journal and holds no class is answered for a public field and refused for the cost field (exit 5, naming `party.rating` and `cost`) as a grouping, beside another grouping, and as a filter; nothing is returned. The function gives the clerk's session no value of that class. A personal field is not a grouping; an unknown field is unknown; a retired field is no longer one | `rpt_006_a_field_of_a_class_the_asker_does_not_hold_is_refused_not_emptied` | Passed |
| The subject names its party and item columns for every business; a name that is not a plain word is refused; the function needs the session's business | `the_subject_names_its_party_and_item_columns_for_every_business` | Passed |
| RPT-002 on the office's year through `tql`: leave credited and taken for the year, by person, by grade at the year's end, and by unit, equals the answer key's at the last day end; who is of which grade on 30 June and on 1 July follows the world's promotion; a filter on the grade; the months add up to the year | `rpt_002_the_office_s_year_of_leave_by_person_grade_and_unit_equals_the_answer_key` | Passed |
| **RPT-002 month by month** (twelve month ends, by person, grade, unit and month) | `rpt_002_the_office_s_leave_by_person_grade_unit_and_month_equals_the_answer_key` | **Not run: written, and waiting for task 5d** |
| The builder: one join for a record type; the kind, the day and the field's name are binds; the classes a question needs; a personal or unknown field; a subject with no column for the record | two tests of `crates/ledger-control/tests/reports.rs` | Passed |
| The answer key: what came in and went out; a refused movement moves nothing; a hold moves when posted; a reversal is lines of its own | `the_answer_key_keeps_what_came_in_and_what_went_out`, and the program's `--moved` | Passed |
| Every earlier case | `scripts/check` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo build -p ledgerd -p tql -p ledger-sim
scripts/capped cargo test -p ledger-sim --test answer_key --test world
scripts/capped cargo test -p ledger-control --test reports
scripts/capped cargo test -p ledger-gate --test report_fields
scripts/capped cargo test -p ledgerd --test reports
CARGO_INCREMENTAL=0 timeout 7200 verification/M7/T5c-fields-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T5c-sim.red.log` | Before the code: the answer key has no `moved` |
| `evidence/T5c-builder.red.log` | Before the code: a statement has no `fields_on` and no `needs` |
| `evidence/T5c-gate.red.log` | Before the code: four tests fail |
| `evidence/T5c-fields.green.log` | After: the simulator, the builder, the gate's fields, reports and measures, the functions the service's role may call, the shop and the office through `ledgerd` and `tql`, the migrations |
| `evidence/T5c-fields-mutations.red.log` | Fifteen breaks, fifteen caught |
| `evidence/T5c-rerun-*.red.log` | Tasks 5 and 5b's break scripts run again: 23 of 23 and 16 of 16 |

**The office's test was written after the code,** and it found the fault below.

## The tests were tested

Fifteen breaks in `T5c-fields-mutations.sh`, each caught:

- **The function and the subject (migration 0043):**
  - a version that takes effect tomorrow is read today;
  - a version that takes effect on the day is not read that day;
  - a fact is read as of the day, not as the latest known;
  - a field of a class the session does not hold is given;
  - a record that did not exist yet has its facts;
  - a new business's subject does not name its party and item columns.
- **The builder:**
  - a field's class is not needed to group by it;
  - a field's class is not needed to filter on it;
  - a personal field is said to be unknown, not personal;
  - a record's fields are read as of today whatever the period;
  - a record's fields are joined again for every field named.
- **The gate:**
  - a class the asker does not hold is let through;
  - the answer does not say the day its fields were read;
  - a retired field is still a grouping;
  - today is the server's day, not the business's.

Task 5's twenty-three breaks (seven of them re-pointed to the view in migration 0043) and task 5b's sixteen were run
again: all caught.

## What self-verification found

- **The office's year does not carry the world's days, so RPT-002 is not proven month by month.** The first run of the
  month-end test failed at January: the report gave each person all the year's leave taken by 31 January. `hold.post`
  and `calculation.recheck` date the entries they write by the service's clock; only `journal.post` and
  `calculation.post` take a day, and the year is replayed in a minute. The report is right about the record; the
  record's days are not the world's.
  - What this task proves instead is in the table above: the year's figures, and the grade as of a day.
  - The month-end test stays in the file, marked as waiting. **Task 5d** lets a posting say when it takes effect
    (`hold.post`, `calculation.recheck`, `event.reverse`), and the replay gives the world's time.
  - It matters beyond the test: import (task 6) brings in history, and a business posts yesterday's leave today.
- **The check of break anchors does not see a view that a later migration replaces.** Migration 0043 replaces the
  journal's view to add two columns. Seven of task 5's breaks pointed at the view in migration 0041, where a break
  would change nothing that runs; the check passed all the same, because it follows functions only. I re-pointed them
  by hand and ran the script again. Teaching the check to follow views is a follow-up.
- **Two conditions in the new function could not be reached by any test** (a personal class, a retired field): the
  model refuses both before the function is asked. They are removed.
- **The office's leave is the root's, not the office unit's:** its account belongs to the whole business. My test
  expected `OFFICE`.
- **The world's people begin on its first day,** so as of the real today they do not exist and have no grade. My
  test first asked for the grade "today".

## Not covered

- **RPT-002 month by month:** task 5d, as above.
- **A field of a line; a measure over a field; a pack's measures:** task 5e, with the rest of RPT-006.
- **A field as it stood on the line's own day.** A record's fields are read as of one day for the whole question.
- **How long a question with a field takes on a large record.** The fields are worked out once for each party or
  item, not for each line; it is timed with the year at M7's exit.
