# Verification report: M8, T8a: a measure's own filter and window

| | |
|---|---|
| Milestone | M8 |
| Task | T8a: a measure may carry its own filter and window (decision 0017; `docs/design/m8-shop-track.md`, section 8.2) |
| Cases | RPT-016 (part), RPT-017 to RPT-020 (`docs/design/test-cases/phase-1-first-shop.md`) |
| Date | 18 December 2026 |
| Base | `da856e7` (T2a merged); red captured on `d38bcac`, before the rebase |
| Verdict | Passed. Red: every new test fails on the missing feature; green 58 (`ledger-control`), 378 (`ledger-gate`), 12 (pack plan); 15 breaks of 15 caught; the whole `scripts/check` passed on `da856e7` (1128 cargo tests, 68 tool tests, the audit) |

## What it is

Sell-through needs three quantities in one answer, each over different accounts or days: units sold and received in
the period, and units on hand at its start. In M7 a measure had no accounts or days of its own; a question had one
set of filters and one period. Decision 0017 lets a base measure carry:
- **a fixed filter** on one of its subject's own groupings (a column's or a unit's), joined to the question's filters
  with AND, never replacing them;
- **a window:** `period` (the default), `before_period` (the days before the period's first: the opening), or
  `trailing:<n>d` (the n days ending on the period's last).

## What was changed

- **Migration 0056:** `control.report_measure` gains `filter` and `window_words` (`window` is a word of SQL), on a base
  measure only, and `empty_note`, on a business measure only. `control.install_measure` (0045's) takes `filter` and
  `window`, and checks their shape again, whatever calls it: the window's words, and a filter on a grouping of the
  subject's own of kind column or unit. `control.define_measure` (0042's) takes `empty_note`.
- **The builder** (`crates/ledger-control/src/reports.rs`):
  - `Measure` has `filter: Option<OwnFilter>` and `window: Window`. A model whose measure has a filter or window that
    does not read is refused, as any bad word in it.
  - Each measure with its own conditions is summed with its own `FILTER (WHERE ...)`, beside its sign's. Its filter's
    values are binds, as a question's are.
  - The question's filters stay in the statement's `WHERE`, for every measure, so a measure's filter only narrows,
    and the view's row security (a person's units) holds under both.
  - The statement's days are the period's, reaching back as far as its measures do: no first day when one is
    `before_period`, the earliest trailing day when one is trailing. Each measure keeps to its own days by its own
    condition (`day < first` before the period; from the n-th day back for a trailing one; the period's for the
    others, when the statement's days reach further).
  - A window needs its side of the period (`before_period` its first day, a trailing one its last day). A question
    that groups by a day, a month or a year with one is refused (decision 0017: one figure per question).
  - A question whose measures have neither builds exactly the statement M7 built (a test compares the SQL text).
  - A measure's words say its filter and days: "the sum of quantity, where account_kind = quantity, before the period".
  - A business measure's `empty_note` is the note beside its empty value when it divides by zero.
- **The gate:** `measure.install` is a handler now. It reads `filter` and `window` with the builder's own reader against
  the subject, in the command's transaction, and refuses in words before anything is written. The model's query reads
  the new columns. `measure.define` takes `empty_note`. The registry's version moves to `m8.3`.
- **Docs:** RPT-016's row (part) and T8a's row in the plan; section 8.2's "As built"; the `measures` row of
  `docs/PACKS.md`.
- The `#[allow(clippy::type_complexity)]` left on the gate's `stored()` after H5 is removed (asked for in H5's review).
- `crates/ledger-kernel/tests/schema.rs` and `crates/ledgerd/tests/migrate.rs` name the migrations, their count and
  the schema's version by hand: now 1 to 56, 56 applied, version 56. Before the rebase onto T2a (`da856e7`, which
  brought 0055), three whole checks each failed on one of these by-hand lines alone (the list, then the version, then
  `ledgerd`'s count). At the rebase both files conflicted with T2a's edits, and are T2a's numbers plus this one's.

## What it must do

The world (`crates/ledger-gate/tests/measure_windows.rs`): two shops, a location each, the suppliers and the
customers; a shoe in sizes 38 and 39 (season AW26) and a scarf (season core) that never moves. In December, receipts
and a sale; in January, a receipt on the 1st, sales, a return to the supplier, a customer's return, an exchange
38 -> 39, a sale at the other shop, a sale on the 31st; one in February. The key: every movement is in one list in
the test, and each expected figure is summed from it there, not read from the ledger.

| Case | Promise | Test | Result |
|---|---|---|---|
| RPT-016 (part) | Sold (6 net), received (4 net), on hand at the start (18) and its change, sold in the 28 days to the 31st, in one question for the season; sell-through and weeks of cover within 0.1 % of the key; each measure's words | `rpt_016_sell_through_for_a_season_equals_the_key` | Passed |
| RPT-017 | Nothing on hand and nothing received: an answer, not an error; sell-through empty, with the note "No stock in the period" | `rpt_017_no_stock_and_nothing_received_is_not_an_error` | Passed |
| RPT-018 | A manager of one shop gets that shop's figures; a measure fixed on the other shop gives 0, never its lines; the owner asking for one shop: the measure's filter is added, never in place | `rpt_018_a_fixed_filter_never_widens_the_scope` | Passed |
| RPT-019 | `before_period` with nothing before: 0; the period's first day is the period's, not before it | `rpt_019_before_period_with_nothing_before_is_zero` | Passed |
| RPT-020 | The exchange's day by SKU: -1 and +1; the item over its SKUs: 0; the month by SKU: sales less returns | `rpt_020_an_exchange_of_sizes_nets_to_zero_for_the_item` | Passed |
| 0017 | 28 days to the 31st begin on the 4th (the 3rd is out); to the 30th, on the 3rd | `trailing_28_days_ends_on_the_periods_last_day` | Passed |
| 0017 | A window grouped by month or day, `before_period` with no first day, trailing with no last day: refused in words (exit 4), a business measure over them too | `a_window_needs_its_days_and_gives_one_figure` | Passed |
| 0017 | `measure.install` refuses a filter on a field, a dimension, a day or month, an unknown grouping, a filter that does not read, a unit between two values, and a window not one of the three; the installed ones are listed with their words | `measure_install_checks_its_filter_and_window` | Passed |
| 0017 | The database refuses a bad filter or window whatever calls it | `the_database_checks_a_filter_and_window_whatever_calls` | Passed |
| 0017 | The builder: every value a bind (no literal); one `FILTER` per measure; before the period is `<`; the question's filter in `WHERE`; a sign and a filter together; trailing days across a year's end and a leap day; the words; a bad filter or window refuses the model; a plain question's SQL as M7's, word for word | `ledger-control` `tests/measure_windows.rs`, 7 tests | Passed |
| 0017 | A pack's `measures` entry carries `filter` and `window` as data, to the installer's command | `pack_plan::a_pack_s_measure_carries_its_filter_and_window_as_data` | Passed |
| M7 | Every report, measure, saved report and field-measure test, as before | every test of `ledger-gate` and `ledger-control` | Passed |

**RPT-016 is part.** T8a's key is its own small world's. The comparison with `shop-small`'s answer key needs seasons,
which come with the fashion pack (T8b) and the worlds (T10).

**Timing:** a question with a `before_period` measure (no first day in the statement's `WHERE`), on this world, after
one run to warm it: **4 ms** (`evidence/T8a-timing.green.log`).

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo test -p ledger-control
scripts/capped cargo test -p ledger-gate
scripts/capped cargo test -p ledger-services --test pack_plan
scripts/capped cargo test -p ledger-gate --test measure_windows -- timing_of_a_before_period_question --nocapture
verification/M8/T8a-measure-filter-window-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T8a-builder.red.log` | Before the code (on `d38bcac`): 6 of the builder's 7 tests fail, the filters and windows ignored (no binds of them, no fault, the M7 words); the plain question's SQL test passes, as it must |
| `evidence/T8a-measure-windows.red.log` | Before the code: the 9 gate tests fail at `measure.install` ("filter: not an input of this command"); the world's setup above it passes |
| `evidence/T8a-pack-plan.red.log` | Before the code: the pack test fails ("filter: measure.install takes no such input"); the other 11 pass |
| `evidence/T8a-builder.green.log` | After: every test of `ledger-control`, 58 passed |
| `evidence/T8a-measure-windows.green.log` | After: every test of `ledger-gate`, 378 passed |
| `evidence/T8a-pack-plan.green.log` | After: the pack plan's tests, 12 passed |
| `evidence/T8a-timing.green.log` | The timing above |
| `evidence/T8a-measure-filter-window-mutations.red.log` | Fifteen breaks, fifteen caught (the first run) |
| `evidence/T8a-rerun-M7-T5b-measures.red.log`, `evidence/T8a-rerun-M7-T5e-field-measures.red.log` | M7's measure breaks, re-anchored on 0056: every one caught |
| `evidence/T8a-workspace.green.log` | The whole `scripts/check` on `da856e7`: all passed, 1128 cargo tests, 68 tool tests, the secret scan, the audit |

Written after the red runs, with the code: `the_database_checks_a_filter_and_window_whatever_calls`, and two cases of
`measure_install_checks_its_filter_and_window` (a unit between two values; a filter with an open quote). The filter
and window are checked twice, by the gate and by the database. So a break of one check alone would be missed while
the other refuses, and these tests show each check on its own. The two cases are the ones only the gate refuses: the
database's shape check lets them through, and a model holding them would not read. The pack plan test's lookup was
corrected after its first green run: it indexed `code` on a step that has none.

## The tests were tested

Fifteen breaks in `T8a-measure-filter-window-mutations.sh`, each caught (the first run):
- the design's three that are T8a's: the measure's filter in place of the question's filters (widening the scope:
  RPT-018); `before_period` taking the period's first day (RPT-019); the sign dropped when a measure has its own
  conditions (sold counted gross: RPT-018's measure of what came in);
- a trailing window one day too long; the measure's filter ignored; its window ignored; a window grouped by month; a
  filter value written into the statement; the statement's days beginning on the period's first under a
  `before_period` measure; a period measure beside a window not kept to the period; the empty note not given; a
  filter on the days taken;
- the gate's reading of `filter` and `window` switched off; the database taking any window; any filter.

The design's fourth break, a trade rule loosening a country rule, is T8b's.

**Breaks of M7 moved to 0056.** 0056 replaces `control.install_measure` (0045's) and `control.define_measure`
(0042's), so the breaks of M7 on those functions changed nothing that runs (`BLD-012` named them, in the fourth whole
check). They are anchored on the same lines in 0056 now: five of `verification/M7/T5e-field-measures-mutations.sh`
and three of `verification/M7/T5b-measures-mutations.sh`. One of T5b's, "the next version is not the next", broke the
line that counts the next version; in 0056 that line is in both functions, so it now breaks the version written
(`next_version + 1` in `define_measure`'s `values`), the same fault. Both scripts run again on 0056: T5b 16 caught of
16, T5e 18 of 18 (`evidence/T8a-rerun-M7-T5b-measures.red.log`, `evidence/T8a-rerun-M7-T5e-field-measures.red.log`).
M7's own evidence stays as it was.

`scripts/check-break-anchors`: every break of every script found on exactly one line.

## Open

- **A pack's business measures are T8b's.** A pack's `measures` section installs base measures only, so the fashion
  pack's `sell_through`, `on_hand_end` and `weeks_of_cover`, which are expressions, can't be pack data yet. T8a's
  tests define them with `measure.define`, as a business would.
- **RPT-016 against `shop-small`'s key** waits for seasons (T8b, T10).
- **A grouping by a variant's size, or by the item's own code,** is not in the core: `item` is the SKU. RPT-020's "per
  size" is per SKU here, and "for the item" the total over its SKUs.
- **The registry's version `m8.3`** is taken here; T2b may need to move it again when it merges.
