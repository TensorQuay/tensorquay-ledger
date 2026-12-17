# Verification report: M7, task 5: a question answered

| | |
|---|---|
| Milestone | M7 Shared services |
| Task | T5 of `docs/design/m7-shared-services.md` ("Task 5 in detail"); decision 0013 |
| Cases | RPT-001, RPT-003, RPT-004, RPT-005, RPT-009, RPT-010, RPT-011, RPT-013 (`docs/design/test-cases/phase-1-first-shop.md`, section 4) |
| Date | 6 December 2026 |
| Verdict | **Verified.** `report.query` answers a question of the reporting model: measures, by groupings, with filters, over a period, in the asker's scope. Through `tql`, what every account holds as of each of the 28 day ends of the shop's four weeks equals the answer key. A value never reaches the SQL; a write inside a report is refused by the database; a question the time limit stops returns nothing |

## What was built

- **Migration 0041:**
  - the model, one set for each business: `control.report_subject`, `control.report_measure`, `control.report_grouping`.
    Words, never SQL: a base measure is an aggregate, a column and a sign. Every name is a plain word, checked by its
    table. The service's role reads the model and writes none of it;
  - the schema `reporting`, views only;
  - `reporting.journal_line`: one row for each line of a posted entry, of the units the session reaches, on the
    business's own days. The view states the scope of the entries' own policy, once for an entry;
  - the core's subject, seven measures and ten groupings, shipped with a business.
- **`ledger_control::reports`:** the question read from its inputs; the statement built from the model and the
  question. No database, no clock. Every identifier is the model's, quoted; every value is a bind; the statement holds
  no literal text.
- **The gate's read `report.query`** (group `journal-read`; registry `m7.3`): the caller's session, read only, the time
  limit of every read. `tql report query` comes from the registry.

## What it must do

| Case | Test | Result |
|---|---|---|
| RPT-001: the shop's four weeks, through `tql` and the service: what every account holds, by item and by party, **as of each of the 28 day ends**, equals the answer key's to the last unit. The answer names its subject, period, each measure's version and definition, the as-of time, the row count | `rpt_001_the_shop_s_four_weeks_as_of_every_day_end_equal_the_answer_key` (ledgerd) | Passed |
| RPT-001 at the gate: sums by account for a month; a day is the business's own (half past midnight on 1 February in Singapore is February); a balance as of a day; in and out; a count; a quantity; a limit that cuts says so; a hold is in no report until it is posted | `rpt_001_a_measure_by_a_grouping_is_the_sum_of_what_was_posted` | Passed |
| RPT-003: each unit alone; at the level of `RETAIL` its two shops add up; at the root everything; a level deeper than a unit leaves it itself; a filter on a unit takes all under it | `rpt_003_a_unit_rolls_up_what_is_under_it` | Passed |
| RPT-004: one row for each value of `channel` and one for the lines without it; the rows add up to the ungrouped total; a dimension filters | `rpt_004_a_dimension_groups_and_a_line_without_it_is_a_row_of_its_own` | Passed |
| RPT-005: the accountant sees three units, the manager of `RETAIL` two, the manager of Bugis one; a roll-up adds only what the caller sees; a unit out of reach gives no row; staff, who may not read the journal, are refused, exit 5 | `rpt_005_a_scope_limits_the_rows` | Passed |
| RPT-005: the lines each kind of session sees through the view are exactly those row-level security shows it: everything (owner, accountant), a unit and all under it, one shop, a clerk's own entries only; a session with no business, or of another business, sees none | `rpt_005_the_subject_s_view_shows_exactly_what_row_level_security_shows` | Passed |
| RPT-009: five hostile values, in an account's filter, a dimension's and a unit's: no row matches, the events are as many as before, the chain verifies. The builder's statement holds no quote at all | `rpt_009_a_filter_s_value_is_a_value`, `rpt_009_every_value_is_a_bind_and_never_text_of_the_statement` | Passed |
| RPT-010: an unknown measure, grouping and filter's grouping: exit 4, naming each; a period or a filter that does not read; a dimension is a grouping once it is defined | `rpt_010_an_unknown_code_is_refused_and_named`, `rpt_010_every_unknown_code_is_named_at_once` | Passed |
| RPT-011: a subject made slow, a limit of 150 ms: exit 1, "the time limit stopped the question", no row, nothing written | `rpt_011_a_slow_question_stops_at_its_limit_and_returns_nothing` | Passed |
| RPT-013: a subject whose view writes a row, and one that moves a sequence, both allowed to the service's role outside a report: inside a report the database refuses each; the table and the sequence are as they were | `rpt_013_nothing_a_report_does_is_kept` | Passed |
| The model: it comes with a business, and with a second one; the service's role cannot change it; a name that is not a plain word is refused by its table; `reporting` holds no table | `the_model_comes_with_the_business_and_the_service_cannot_write_it` | Passed |
| The builder: a statement of the model's names; a measure's three words; a filter's forms and faults; a period's forms; units; a model with a hostile name is refused whole | eight tests of `crates/ledger-control/tests/reports.rs` | Passed |
| Every earlier case | `scripts/check` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo build -p ledgerd -p tql -p ledger-sim
scripts/capped cargo test -p ledger-control --test reports
scripts/capped cargo test -p ledger-gate --test reports
scripts/capped cargo test -p ledgerd --test reports
CARGO_INCREMENTAL=0 timeout 7200 verification/M7/T5-reporting-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T5-builder.red.log` | Before the code: there is no `ledger_control::reports` |
| `evidence/T5-gate.red.log` | Before the code: nine tests fail; there is no model and no read |
| `evidence/T5-reporting.green.log` | After: the builder, the gate's reports, the registry's version and handlers, the shop's four weeks through `ledgerd` and `tql`, the served commands, the migrations |
| `evidence/T5-reporting-mutations.red.log` | Twenty-three breaks, twenty-three caught |
| `evidence/T5-report-times.json` | The questions timed on a loaded record |

**One test was written after its code:** the shop's four weeks through `tql` (`crates/ledgerd/tests/reports.rs`). The
builder's and the gate's tests were red first. The breaks below show that this test fails when the code is wrong.

## The tests were tested

Twenty-three breaks in `T5-reporting-mutations.sh`, each caught:

- **The view and the model (migration 0041):**
  - a hold is counted as posted;
  - a day is the server's, not the business's;
  - a session of one unit sees every unit's lines;
  - a session sees the units it does not reach;
  - a session that sees its own records sees none;
  - a session of another business sees these lines;
  - a unit's codes come from the unit up, not from the root down;
  - a measure's column may be any text;
  - a new business gets no model.
- **The builder:**
  - a value is written into the statement;
  - a name that is not a plain word is taken;
  - an unknown grouping is let through;
  - a money measure comes without its currency;
  - the period leaves out its last day;
  - a unit's filter takes the unit alone;
  - units roll up one level off;
  - the statement asks for more rows than the limit and one;
  - lines a measure says nothing of are in the answer;
  - a sum below zero is given below zero.
- **The gate:**
  - a report's transaction may write;
  - a question the limit stops is answered as any failure;
  - an answer cut at the limit does not say so;
  - a report is run as the owner, whoever asks.

## How long a question takes

Measured by `scripts/bench --reports` (`evidence/T5-report-times.json`): a release build; the database capped at 2
CPUs and 2 GB with durable writes; the service at 2 CPUs and 1 GB. The record holds **101,800 lines** (48,400
sales recorded in four minutes, 202 a second). Each question is asked 20 times through `tql`, so a figure
includes starting `tql` and the HTTP call.

| Question | Rows | Median | Worst of 20 |
|---|---|---|---|
| What every money account holds | 2 | 105 ms | 114 ms |
| Money in and lines, by day | 1 | 59 ms | 71 ms |
| This month, by account | 5 | 243 ms | 248 ms |
| As of today, by account and party | 2 | 409 ms | 423 ms |
| Lines by unit, rolled up to the root | 1 | 184 ms | 193 ms |
| Stock by item, the first 100 | 100 | 83 ms | 87 ms |
| One item's moves by day | 1 | 12 ms | 23 ms |

- **Before the view stated its scope** (the first build, a like load of 102,842 lines): 370, 232, 641, 418, 808, 233
  and 367 ms, in the same order. Those figures are from the first run, whose file this one replaced; they are quoted
  here, not kept as evidence.
- **The slowest is "as of today, by account and party":** 409 ms.
- **A year of the busy shop is about eight times this record.** By these figures its slowest question would take
  about 3.3 s, inside the ten-second limit. The year is measured with the budgets at M7's exit.

## What self-verification found

- **Row-level security was asked twice for every line.** The first build made the view read as its caller, so the
  policies decided. The line's policy asks the entry's again for each line: the simplest question took 0.25 s for
  30,000 lines on the capped database, and a year's record would have needed six seconds and more of the ten allowed. The view now states the
  same scope once for an entry, and reads the session's settings once for a question: 0.07 s for the same question. A
  new test compares, for six kinds of session, the lines seen through the view with those the policies show; four
  breaks of the view's scope are each caught.
- **The bench wrote a time below one second as `.256`,** which is not JSON. It writes `0.256` now. M6's
  `T8-budgets.json` has the same flaw in its `verify` line and stays as it was recorded.
- **A test of mine hung the suite.** It left a transaction open when it dropped its database, and the drop waited. The
  transaction is closed first now. The orphaned test database was removed by hand.

- **A roll-up by a function called for every line would not scale.** The first design asked the database for a unit's
  ancestor once a line. The view now gives each line the codes of its units from the root down, worked out once for a
  unit, and the builder reads the code at the depth asked. No function is called for a row.
- **Money without lines has no row.** A money measure is by currency, so a question that matches no line returns no
  row, not a row of zero. A count, which has no currency, returns one row of zero. Both are stated in the tests.
- **A required input is refused by the gate before the builder sees it,** in the gate's own words (`measures:
  required`), as for every read. The builder's own check stays for a caller that is not the gate.

## Not covered

- **Fields as groupings, field classes on measures, the business's own measures, a pack's measures:** task 5b
  (RPT-002, 006, 007, 008, 014).
- **Saved reports:** task 5c (RPT-012).
- **A year of the busy shop.** The timings here are on a loaded record of a few minutes; the year is timed with the
  budgets at M7's exit.
- **A period uses no index.** The day is worked out from the entry's time and the business's time zone, so a period
  reads every line the caller may see. If the year's figures need it, the view gives the entry's own time and the
  builder bounds it.
