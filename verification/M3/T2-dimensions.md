# Verification report: M3, task 2: dimensions

| | |
|---|---|
| Milestone | M3 Access and structure |
| Task | T2 of `docs/design/m3-access-structure.md` |
| Date | 30 November 2026 |
| Verdict | **Verified**: dimensions and their dated values, one value per dimension on a line, checked by the kernel; the four dimension cases of the task |

## What was built

- **Dimensions** (`migrations/0012_dimensions.sql`): `foundation.dimension` (what it tags: documents, entries or
  both; active or retired) and `foundation.dimension_value` (a tree of values, each with the days it may be used,
  open or closed; a value's code never changes). Five doors: `kernel.define_dimension`, `retire_dimension`,
  `add_dimension_value`, `update_dimension_value`, `close_dimension_value`.
- **Dims on lines.** `entry_line.dims` and `document_line.dims` (an object of dimension and value). When a new
  document's lines are written, `kernel.check_dims` refuses an unknown dimension, a retired one, one that tags
  documents only, a list of values, an unknown or closed value, and a value outside its days, counted in the
  business's own calendar. A reversal and the post of a hold take the dims of the lines they answer, by trigger.
- **The gate**: `dimension.define`, `dimension.retire`, `dimvalue.add`, `dimvalue.update`, `dimvalue.close`; `dims` on
  a journal's lines; the read `dimension.list`; `document.get` shows the document's lines with their dims. The
  contract gains the input kind `date`. Registry version `m3.2`.

## What it must do

| Case | Test (`crates/ledger-gate/tests/dimensions.rs`) | Result |
|---|---|---|
| Dimensions and values by commands | `dimensions_and_their_values_are_defined_by_commands_and_listed` (listed with their days; renamed; codes used once; an unknown dimension and days the wrong way round are invalid) | Passed |
| ORG-003 | `org_003_a_value_that_cannot_be_used_is_named` (an unknown value, an unknown dimension, a closed value: each named; a good line keeps its dims, a line without dims has none) | Passed |
| ORG-008 | `org_008_a_value_has_dates` (30 November, 1 and 31 December, 1 January; 30 November 17:00 Greenwich is 1 December in Singapore) | Passed |
| ORG-009 | `org_009_one_value_for_each_dimension` (through the gate) and `the_kernel_itself_takes_one_value_per_dimension` (past the gate, with its reason) | Passed |
| ORG-010 | `org_010_a_retired_dimension_takes_no_new_line_and_old_lines_keep_theirs` | Passed |
| What tags documents only | `a_dimension_for_documents_only_is_refused_on_an_entry_line` | Passed |
| Corrections keep their tags | `a_reversal_and_the_post_of_a_hold_carry_the_dims_of_their_lines` (a reversal after the value closed; a hold's post) | Passed |
| Moved on by this task | The doors (`holds.rs`, now twenty-two), migrations and tables (twelve, twenty-four), the registry (`serve.rs`), the kinds of the contract (`contract.rs`: `date`) | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo test -p ledger-gate --test dimensions --test holds -p ledgerd --test migrate --test serve -p ledger-kernel --test schema -p ledger-api
timeout 1800 verification/M3/T2-dimensions-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T2-dimensions.red.log` (30 Nov) | Before the code: no dimension command exists; the counts are short |
| `evidence/T2-dimensions.green.log` (30 Nov) | All pass: dimensions 8, holds 13, schema 9, migrate 3, serve 10, the contract |
| `evidence/T2-check.green.log` (30 Nov) | The whole check: 281 Rust tests, the crate graph, 43 guardrail tests, 33 tool tests, the secret scan, the evidence audit |

## The tests were tested

| Evidence | What it shows |
|---|---|
| `evidence/T2-dimensions-mutation.red.log` (30 Nov) | Twelve breaks of the migration, twelve caught: a retired dimension used; a dimension of documents on an entry line; two values taken by the kernel; a closed value used; a value's days ignored; the day counted in Greenwich; no check at all; the dims not kept; a reversal or a hold's post losing them; a value's code used twice; retiring doing nothing; closing doing nothing |

## What self-verification found

- **An inner check, tested on its own before the first break run.** The gate refuses a list of values before the
  kernel sees it, so the kernel's own check would have been invisible: a test calls the kernel past the gate.
- **One gap, found by the breaks.** The first run caught 11 of 12: with the kernel's check of one value switched off,
  the list was still refused, by the next check ("not a value of project"). The check's real worth is its reason,
  which tells an agent what to correct. The test now asks for that reason; second run, 12 of 12.
- **A sorting slip in a test of mine** (the list of doors is sorted, and `add_dimension_value` comes before
  `add_record`), found by its first run and corrected.
- **The design was corrected where the build settled it** (marked "as built, task 2"): the read `dimension.list`,
  lines on `document.get`, the contract's `date`, and how corrections carry their dims.

## Not covered

- Dimension values drawn from records (a project as a record with its customer and dates): M5 and M7.
- Rules that require a dimension on a line (for example, every sale has a channel): M5.
- Access limited to dimension values (F-OR-4): phase 2.
- Document lines of trade documents carry dims from M8; only entry lines are written now.

## Screenshots

| Image | What it shows |
|---|---|
| `evidence/T2-dimensions.red.png`, `evidence/T2-dimensions.green.png` | The tests failing, then passing |
| `evidence/T2-dimensions-mutation.red.png` | The twelve breaks, each caught |
| `evidence/T2-check.green.png` | The whole check, all passed |
