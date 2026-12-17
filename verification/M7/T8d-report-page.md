# Verification report: M7, task 8d: a report as one page, or as CSV

| | |
|---|---|
| Milestone | M7 Shared services |
| Task | T8d of `docs/design/m7-shared-services.md` ("Task 8 in detail"; "Task 8d: what reading the code settled") |
| Cases | EXD-008 |
| Date | 13 December 2026 |
| Verdict | **Passed.** EXD-008 end to end through the real service and `tql` (a saved report as one page, its numbers read back equal to `report.run`'s, and as CSV, byte for byte); 34 of 34 breaks caught; six earlier break scripts run again, 117 of 117 caught; the workspace from a clean build: 1010 passed, 0 failed, 1 ignored; `scripts/check`: all passed (1022 tests) |

## What was built

- **The answer says what kind each measure is** (`ledger-control`, `ledger-gate`): each of an answer's `measures`
  gains `value`, `money`, `quantity` or `number`, and a business measure its `places`. The page and the file read a
  money column by it; nothing is guessed from a measure's name. Registry `m7.19`; no migration.
- **A shared layout** (`ledger-services`, `exports/layout.rs`), taken out of task 8c's voucher: the template (A4,
  56 pt margins, 9.5 pt text), money as a person reads it (`shown`: the currency's decimals, thousands apart, the
  sign), wrapping between words, cutting a name with "...", and one cell placed by its fit (a name cut, a key set
  smaller, an amount set smaller and flush right). The voucher now uses it; its tests and its breaks still pass.
- **The report's page** (`exports/page.rs`): the business's name; the report's name (a saved report's name, else its
  code; a question's subject); "Period: 2027-02-01 to 2027-02-28" ("every day", "from …", "up to …" when open);
  the filters, wrapped; the day the fields were read as of, when asked; "As of: 2026-12-13 00:20 (+08:00)", the
  answer's UTC time on the business's clock (`status.get`'s `utc_offset`), worked out with civil-day arithmetic and no
  date library. The table: groupings left, measures flush right, each column as wide as its widest text plus a gap,
  all set smaller together when wider than the page. Notes ("Note: avg_line was not worked out for 2 rows: division
  by zero") under the table; a footer, "Sales by party · as of …". One page, or refused: columns below 6 pt, rows
  past the footer (an A4 page holds the head and 43 rows), or an answer that came back in part, each refused with
  "ask for it with --format csv". The same answer gives the same bytes (the PDF's ID is the digest of the business and
  the answer).
- **The report's CSV** (`exports/mod.rs`, `report_csv`): the answer's columns in order; money a plain number in its
  row's currency's decimals, signed, with no thousands (`-1234.56`, `JPY -1500`, `BHD -1.500`), never guarded; a
  grouping that would start a formula guarded as every file of the ledger's is; quantities and business measures as
  the answer gives them; an answer in part refused, naming the largest limit. Money in a row without a currency is
  refused, page and file alike, never printed in a guessed currency's decimals (one rule, `money_in`, for both).
- **`report.render`, group `journal-read`** (`ledger-gate`), registered last: `format` (`pdf` or `csv`) and a saved
  report's `code` (with `period` at most), or a question's own inputs (`measures`, `group_by`, `where`, `period`,
  `unit_level`, `limit`); one of the two, else refused naming both. The gate answers as `report.run` or
  `report.query` do, as the caller may read; a CSV with more rows than `LEDGER_EXPORT_MAX_ROWS` is refused there,
  naming it and the count, as the other files are.
- **The seam** (`ledger_services::read_as`): `report.render` asks the gate as the caller, then `status.get`, and
  draws the page with the fonts of the fonts folder, or writes the CSV. The answer is a file: `application/pdf`,
  `sales-by-party.pdf`, or `text/csv; charset=utf-8`, `sales-by-party.csv`, with the row count.
- **`tql report render <code> --format pdf|csv --file <path>`**, and `tql report render --measures … --format …`
  for a question; saved as the other files are.
- **`docs/OPERATING.md`:** a section "Reports as a page or a file".

## What it must do

| Case | Test | Result |
|---|---|---|
| EXD-008: a saved report of SALES by party over the fixture's day; `tql report render <name> --format pdf`, then `--format csv`: one page, its numbers read back equal to the answer's; the CSV holds the same rows | `exd_008_a_saved_report_as_one_page_and_as_csv` (through the service and `tql`: four rows, CHAN -150.00 2, LIM -45.50 1, TAN -1,234.56 1, no party -9.90 1, read back from the PDF; the CSV byte for byte); gate `exd_008_report_render_answers_as_report_run_or_report_query_do` (a saved report, another period, a question: each equal to `report.run`'s or `report.query`'s); units `exd_008_the_page_reads_back_as_the_answer_says`, `exd_008_the_csv_holds_the_answer_s_rows_in_its_columns`; gate `exd_008_the_answer_says_what_kind_each_measure_is` | Passed |
| A question renders as a saved report does; a page without a period says so | `a_question_renders_as_a_saved_report_does` | Passed |
| One page or refused, and no file: 60 rows as a PDF (exit 4, naming `--format csv`), the same as CSV given (61 lines); a saved report not there (exit 4) | `a_report_too_long_for_a_page_or_a_saved_report_not_there_writes_no_file` | Passed |
| `report.render`'s inputs: both or neither of code and measures refused, naming both; a format neither pdf nor csv; a question's input beside a saved report's code, named; staff refused (exit 5) | `report_render_takes_a_saved_report_or_a_question_and_a_format`; the gate's `exd_008` | Passed |
| A CSV past `LEDGER_EXPORT_MAX_ROWS` refused at the gate, naming it and the count; a page is not | `a_report_file_past_the_export_limit_is_refused_at_the_gate` | Passed |
| The page's own promises: money in the row's currency (JPY 1,500, BHD -1.500, SGD 15.00); quantities and business measures as answered; money without a currency refused; a part refused; 80 rows refused and 40 drawn; 40 columns refused and 6 set smaller; groupings left and amounts right; filters, the fields' day and notes; a saved report's name, else its code; the same and a later answer's bytes; the business's clock (four offsets, a day and a year turned, bad input); a period open at either end | the other 12 units of `exports::page` | Passed |
| The CSV's own promises: money decimals, signed, never guarded; a grouping guarded; quantities and business measures as numbers; a part refused, naming 10000; money without a currency refused | the other 5 units of `exports::tests` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo test -p ledger-control --lib reports
scripts/capped cargo test -p ledger-services --lib exports::
scripts/capped cargo test -p ledger-gate --test measures --test reports --test field_measures --test saved_reports --test handlers --test registry_version
scripts/capped cargo build -p ledgerd -p tql
scripts/capped cargo test -p ledgerd --test report_pages --test vouchers --test reports --test mcp --test agent_skill
CARGO_INCREMENTAL=0 timeout 7200 verification/M7/T8d-report-page-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T8d-kinds.red.log` | The answer's measures before the change: no `value`, no `places` (1 failed) |
| `evidence/T8d-kinds.green.log` | After: the control's report units and the gate's report tests, 27 of 27 (four exact answers updated for the two new fields) |
| `evidence/T8d-page.red.log` | The page a `todo!()`: its 12 tests fail, "not yet implemented: page::page" and "page::local" |
| `evidence/T8d-page.green.log` | After: the exports units, 50 of 50 |
| `evidence/T8d-csv.red.log` | `report_csv` a `todo!()`: its 6 tests fail, "not yet implemented: report_csv" (10 passed) |
| `evidence/T8d-csv.green.log` | After: 56 of 56 |
| `evidence/T8d-render-gate.red.log` | The gate before the read: its 3 tests fail, "there is no read report.render" (2 passed) |
| `evidence/T8d-render-gate.green.log` | After: the saved reports, handlers, registry, measures and reports tests, 24 of 24 |
| `evidence/T8d-report-pages.red.log` | Through the service before the seam and `tql`: 3 of 3 fail, "--file is not an input of report.render" and "there is no command or read \"report render sales-by-party\"" |
| `evidence/T8d-period.red.log` | A page without a period: "Period: to" (1 failed) |
| `evidence/T8d-period.green.log` | After: the exports units, 57 of 57 |
| `evidence/T8d-report-pages.green.log` | After: the report pages, vouchers, MCP, agent skill and reports tests through the real service, 24 of 24 |
| `evidence/T8d.green.log` | The workspace from a clean build: 1010 passed, 0 failed, 1 ignored |
| `evidence/T8d-report-page-mutations.red.log` | 34 planted bugs, 34 caught (exit 1 = every break caught) |
| `evidence/T8d-rerun-T8c-voucher-mutations.red.log` | That earlier script, run again on this code: 31 of 31 caught |
| `evidence/T8d-rerun-T5-reporting-mutations.red.log` | 23 of 23 caught |
| `evidence/T8d-rerun-T5b-measures-mutations.red.log` | 16 of 16 caught |
| `evidence/T8d-rerun-T5c-fields-mutations.red.log` | 15 of 15 caught |
| `evidence/T8d-rerun-T5e-field-measures-mutations.red.log` | 18 of 18 caught |
| `evidence/T8d-rerun-T5f-saved-reports-mutations.red.log` | 14 of 14 caught |

## The tests were tested

`verification/M7/T8d-report-page-mutations.sh` plants 34 bugs, one at a time, in the files this task wrote or
changed, and runs the tests named above against each; every one must make at least one test fail. **34 of 34 were
caught** (`evidence/T8d-report-page-mutations.red.log`).

| Area | Breaks |
|---|---|
| The page (`exports/page.rs`) | a page of a part; rows past the page's bottom; columns past the floor drawn; money in minor units; money in another currency's decimals; money without thousands apart; the heads out of the columns' order; measures not flush right; as of in UTC; a note dropped; the filters dropped; the fields' day dropped; the footer without when; a saved report without a name titled by its subject; a period open at both ends printed empty |
| The CSV (`exports/mod.rs`) | a file of a part; a grouping not guarded; money in minor units; a money cell guarded; money in another currency's decimals; the sign dropped; a currency guessed for money |
| The measures' kinds and `report.render` (`ledger-control`, `ledger-gate`) | money's kind misnamed; a business measure without its places; the answer's measures without `value`; without `places`; a format neither pdf nor csv taken; both code and measures taken; a question's input beside a saved report taken; a file past the export limit |
| The seam and `tql` | `report.render` sent to the gate; the format swapped; `tql` takes no code; `tql` saves no file |

**Earlier scripts, run again** because they test code this task changed (the voucher, now on the shared layout; the
report answer's measures, in `ledger-control` and `ledger-gate`): M7 task 8c voucher 31 of 31, task 5 reporting 23 of
23, task 5b measures 16 of 16, task 5c fields 15 of 15, task 5e field measures 18 of 18, task 5f saved reports 14 of
14: 117 of 117 caught. Two of task 8c's breaks now point at the shared layout, where the code they break moved ("a key
cut like a name", "a long reason cut inside a word"). `scripts/check-break-anchors`: 1531 anchors, each found on
exactly one line.

## What self-verification found

- **A saved report was refused before the read ran.** The question's inputs mark `measures` required, and the gate
  checks required inputs before the handler, so `report.render --code …` answered "measures: required". For this
  read, every question input is optional and the read itself asks for one of the two (found by the first green).
- **The currency's formatter leaves out the sign**, by design: the accountant's file has debit and credit columns.
  The first report CSV wrote -3.50 as 3.50 and JPY -1500 as 1500. The report CSV adds the sign; the page's `shown`
  always did. Found by the tests.
- **A question without a period printed "Period:  to "**, found while writing the end-to-end test of a question. The
  page says "every day", "from …" or "up to …"; a unit test went red, then green, before the end-to-end test ran.
- **The file row limit is the gate's**, not the service's (`ledger-services` cannot see `LEDGER_EXPORT_MAX_ROWS`): the
  gate's read refuses a CSV past it, as `export.entries` does.
- **The first wide-page test was wrong about the font:** eight columns of `measure_number_NN` fell below the 6 pt floor
  with the real font, so it was refused; the test now uses six, and checks through the layout that the heads, not the
  short values, were set smaller.
- **`tql`'s answer for a saved file** gives the file's path and `media_type` at the top of its result, not under
  `file`; the first end-to-end assertion read the wrong place.
- **A page and its CSV agree with the answer at every step:** the page read back from the real service is
  `CHAN SGD -150.00 2`, `LIM SGD -45.50 1`, `TAN SGD -1,234.56 1`, `SGD -9.90 1`; the CSV the same numbers without
  thousands. Looked at as a picture too: groupings left, amounts right, the footer at the bottom.

## Not covered, and one finding to raise

- **A business measure over money reads in minor units.** A measure of the business's own, such as
  `avg_line = amount_total / line_count`, is worked out over minor units and typed `number` (task 5b; migration
  0042), so an average sale of S$56.25 answers `5625.00`. The page and the file print the answer as it is, so such a
  measure reads 100 times too large. Not this task's to change (task 5b's tests pin it); raised for M7's close:
  evaluate money in its currency's major units, or give a business measure a money kind.
- **Cosmetic:** a question's page is titled by its subject's code (`journal_line`); counts print without thousands
  (`1234`) while money has them.
- **Who may render** (`journal-read`) is tested by the gate (staff refused, the accountant allowed), but has no break:
  the group's line is the same text as other reads'.
- **The agent's task and MCP for files, and who may export (EXD-009)** are task 8e.
