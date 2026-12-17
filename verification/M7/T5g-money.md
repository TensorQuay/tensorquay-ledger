# Verification report: M7, task 5g: a business measure over money, in its currency

| | |
|---|---|
| Milestone | M7 Shared services |
| Task | T5g of `docs/design/m7-shared-services.md` ("Task 5g in detail: a business measure over money, in its currency"; found in task 8d, raised for M7's close) |
| Cases | RPT-015; RPT-007 and RPT-006's margin, as the design changes their answers |
| Date | 13 December 2026 |
| Verdict | **Passed.** RPT-015 through `ledger-control`, and the margin through the gate and through the running service and `tql`; 5 of 5 breaks caught; the earlier scripts that plant on the same file run again: T5 22 of 23 (the miss above, then 23 of 23), T5b 16 of 16, T5c 15 of 15, T5e 18 of 18, T8d 34 of 34 caught; the workspace from a clean build: 1030 passed, 0 failed, 1 ignored (the real model runs); `scripts/check`: all passed (1042 tests) |

## What was built

- **`Worked::value`** (`ledger-control`, `reports.rs`) takes each base value with its kind, and the row's currency (the
  `currency` grouping a money measure brings, task 5). A money value enters the expression in its currency's major
  units: whole minor units over ten to the currency's places (`currencies::minor_unit`), exactly, as text the
  language's decimal reads (`major_units`). A count, a quantity and a number enter as summed.
- **A row with money and no currency** gets no value for the measure, and a note naming the base measure: "money
  without its currency in this row", never a guess at two places.
- **Unchanged:** a business measure is a number rounded to its places (the answer's `value` and `places` as before);
  a base money measure is whole minor units; no migration; no registry change.
- **`docs/OPERATING.md`**: money enters a business measure in its currency's own units; a margin is
  `amount_out - cost_total`.

## What it must do

| Case | Test | Result |
|---|---|---|
| RPT-015: S$225.00 over four lines is `56.25`; the dong (no places) is not divided (`337500.00`); the dinar (three) is (`5.62`, half to even); `amount_total - line_count` is `221.00`; `amount_total` beside it is `22500` and the count `4`; a subject without a currency: no value, and the note names `amount_total` and the currency | `rpt_015_a_business_measure_over_money_reads_in_its_currency` | Passed |
| RPT-007, as the design changes it: `56.25`, `-3.33`, `0.62` (0.625 half to even), `446` at no places | `rpt_007_a_business_measure_is_worked_out_from_the_base_measures_it_reads` (`ledger-control`), `rpt_007_a_business_measure_combines_measures` (gate) | Passed |
| RPT-007 through the running service and `tql`: each money account's average equals its total in its currency's units over its lines, to two places | `rpt_007_a_measure_of_the_business_s_own_through_tql` (`ledgerd`) | Passed |
| The pack's margin with no hundred written into it: `amount_out - cost_total` is `54.00` through the gate and `44.25` through the running service and `tql` | `rpt_006_a_measure_needing_a_hidden_field_class_is_refused_not_reduced` (gate), the packs test (`ledgerd`) | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo test -p ledger-control
scripts/capped cargo test -p ledger-gate --test field_measures --test measures --test reports \
  --test report_fields --test saved_reports --test profile_export
scripts/capped cargo build -p ledgerd -p tql
scripts/capped cargo test -p ledgerd --test packs --test profiles --test reports
CARGO_INCREMENTAL=0 timeout 7200 verification/M7/T5g-money-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T5g-money.red.log` | Before: RPT-007 and RPT-015 answer `5625.00` where `56.25` is due; the gate's margin `12429.00` where `54.00` is (12,500 cents less S$71 of cost) |
| `evidence/T5g-money.green.log` | After: `ledger-control` 34 + 17; the gate's measure, field, report, field-grouping, saved-report and profile-export tests; `ledgerd`'s packs, profiles and reports |
| `evidence/T5g-money-mutations.red.log` | 5 planted bugs, 5 caught (exit 1 = every break caught) |
| `evidence/T5g-rerun-M7-*.red.log` | The earlier scripts that plant on `reports.rs`, run again: T5 22 of 23, then 23 of 23 (`T5g-rerun2-M7-T5-reporting.red.log`) after RPT-011 was made to ask for the report's own words; T5b 16 of 16; T5c 15 of 15; T5e 18 of 18; T8d 34 of 34 |
| `evidence/T5g-rpt011.green.log` | RPT-011 asking for the report's own words, on the code as it is: the gate's report tests, 10 of 10 |
| `evidence/T5g-part.green.log` | The workspace from a clean build: 1030 passed, 0 failed, 1 ignored (the real model runs) |

## The tests were tested

`verification/M7/T5g-money-mutations.sh` plants 5 bugs, one at a time, in `reports.rs`, and runs `ledger-control`'s
report tests, the gate's measure tests and the packs test through the service. **5 of 5 were caught**: money entering
as minor units; money converted by a fixed hundred (the dong and the dinar catch it); a count divided as if money; a
row without its currency read at two places; the base money measure converted too.

**Run again** (each plants on `ledger-control/src/reports.rs`): T5, T5b, T5c, T5e and T8d.
`scripts/check-break-anchors`:
1574, each found on exactly one line.

## What self-verification found

- **Earlier tests pinned the bug:** RPT-007 in `ledger-control` (`5625.00`, `-333.33`, `44996` at no places) and in
  the gate (`5625.00` and `-5625.00`, `4250.00`, `5625` at no places), and the margin written as
  `amount_out / 100 - cost_total` in the gate's field-measure test (twice) and `ledgerd`'s packs test. Each now
  expects what the design says; the breaks show the new values bite.
- **A test I had not run pinned the bug too,** found by the first re-run of task 5's script, whose last step checks
  that the tests pass on the code as it is ("NOT RESTORED: the tests fail on the code as it is"): `ledgerd`'s RPT-007
  through `tql` worked the average out from minor units. My search for tests over business measures had its output
  cut short (`head`) before that file. The re-runs were stopped at once (no planted line was left; the evidence of the
  invalid run removed), the test fixed to read the row's currency, the green run made again with it, the whole
  workspace run from a clean build, and only then every re-run made again.
- **Task 5's script, run again, missed one break:** "a question the limit stops is answered as any failure". Not
  this task's: task 8e gave the gate one answer for any statement the time limit stops ("the time limit stopped it
  ..."), and RPT-011 asked only for "time limit", so the report's own answer went untested from task 8e on (task 8e's
  re-runs had not included task 5's script). RPT-011 now asks for the report's own words ("nothing is returned",
  "fewer groupings"); task 5's script was run again: 23 of 23.
- **The half-to-even example moved:** `5 / 8` was `0.625` in minor units; in dollars it is `0.00625`, so the example
  is now `125 / 2` (S$1.25 over two lines).
- **`docs/OPERATING.md` told people money was in minor units inside an expression**; it now says the currency's own
  units.

## Not covered

- A business measure that mixes two currencies in one row cannot happen: a money measure brings the `currency`
  grouping, so each row is one currency.
