# Verification report: M5, task 3: types, exact numbers and evaluation

| | |
|---|---|
| Milestone | M5 Dictionary, rules, calculations |
| Task | T3 of `docs/design/m5-dictionary-rules-calculations.md` ("Task 3 in detail"; sections 4.2, 6.1, 6.2) |
| Cases | EXP-001 (the reference set), 002, 003, 004 (steps), 006, 008 to 016; RUL-010 and CAL-002 at unit level |
| Date | 5 December 2026 |
| Verdict | **Verified.** `ledger-expr` checks an expression against a schema, refusing a clash with its line and column. It evaluates on the facts and rows it is given, with exact decimals, and stops at the step limit. A result out of range, a division by zero, a missing row or a missing record is an error, never a value. Same inputs give the same value, and the crate does no input or output |

## What was built

Four modules in `crates/ledger-expr`, still with no dependency:
- **`decimal`:**
  - `Decimal` is a signed 128-bit count of units at a scale from 0 to 18, with `i128::MIN` left out so negation
    never overflows.
  - `+` and `-` work at the larger scale. `*` adds the scales and rounds half to even past 18. `/` gives scale 18,
    rounded half to even. `round` is half to even.
  - Products and quotients go through a 256-bit intermediate of our own, so a result that fits is never lost on the
    way.
  - Equality and order are by value. Each decimal keeps its scale when printed.
- **`date`:**
  - `Date` covers 0001-01-01 to 9999-12-31 and is read and printed only as `YYYY-MM-DD`.
  - Days between two dates are simple subtraction. Full years count by anniversary; 29 February's anniversary in a
    common year is 1 March.
- **`check`:**
  - **Types:** `Type`, `Schema` (facts, and rate tables with keys and values), and `check(text, &Schema, &Limits)`.
  - **The typed tree:** `Checked` is the only tree that runs. It names the facts it reads as paths and the tables
    it reads, and its words say the currency.
  - **Money:** a number written beside money takes its currency and places, and must fit them. Two currencies
    never meet.
- **`eval`:**
  - `Value`, `Facts`, `Row` and `Rows`, and `Checked::evaluate(&Facts, &Rows, &Limits)`.
  - The caller's facts are checked against the saved types before anything runs.
  - Steps are counted per node, per record visited and per item compared by `in`.
  - `&&`, `||` and the choice stop at the side that decides.

## What it must do

| Case | Tests | Result |
|---|---|---|
| EXP-001: the reference set, 69 expressions in `tests/reference-set.txt`, each with its value as printed | `exp_001_the_reference_set_evaluates_as_stated` | Passed |
| EXP-002: a number compared with text, refused with line and column; each operator's types; the type of each kind of expression | three tests in `types.rs` | Passed |
| EXP-003: `0.1 + 0.2 == 0.3`; numbers read from text exactly; equal values whatever the scale; the float guard (task 2) | three tests, and the guard | Passed |
| EXP-004: each node, each line visited and each item compared is a step; 60,000 lines and a nested function over 400 are over the limit | five tests in `steps.rs` | Passed |
| EXP-006: 3,000 random well-typed expressions, each with random facts, each ends with a value or a known error | `exp_006_thousands_of_random_expressions_each_end` | Passed |
| EXP-008: SGD and USD never meet in ten places; a written number takes the currency and fits its places; a number fact beside money is refused | three tests | Passed |
| EXP-009: text in a list exactly, numbers by value | `exp_009_text_is_in_a_list_only_exactly` | Passed |
| EXP-010: sum, count, min, max over three lines and over none | two tests | Passed |
| EXP-011: full years and days across leap days, by anniversary | two tests, and the dates test | Passed |
| EXP-012: no row is an error naming the table and key; two rows for one key is an error | three tests | Passed |
| EXP-013: division by zero is an error with its place, inside a function over lines too | `exp_013_division_by_zero_is_an_error_with_its_place` | Passed |
| EXP-014: an unknown fact is refused with the facts it may use; unknown fields, tables and functions likewise | two tests | Passed |
| EXP-015: results beyond the range are errors (sums, products, quotients, rounding); results that fit pass through 256 bits; a written number out of range is refused when saved | four tests | Passed |
| EXP-016: 1/3 the same 18 places a thousand times; half to even at the 18th place, in division and in products | three tests, and `round` | Passed |
| The fixed set of functions with their arguments; a variable of its own; an empty list only after `in`; the facts and tables a tree reads; its words with the currency; a parse error through the check; a schema with no facts | seven tests in `types.rs` | Passed |
| The caller's facts: one not given, or of the wrong type, is an error; text that is not a date; `&&`, `||` and the choice stop at the side that decides | three tests in `values.rs` | Passed |
| RUL-010, CAL-002: the same tree, facts and rows give the same value or error a thousand times; the guard finds no input, output, clock or hash map in the crate | three tests | Passed |

## Run it again

```
scripts/capped cargo test -p ledger-expr
timeout 3000 verification/M5/T3-values-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T3-values.red.log` | Before the code, on stubs: 47 of the 49 new tests fail; the purity guard and its self-test pass, as the stubs reach nothing. The 17 language tests pass |
| `evidence/T3-values.green.log` | After: every test of the crate passes |
| `evidence/T3-values-mutations.log` | Eighteen breaks, eighteen caught |
| `evidence/T3-values-mutations.run1.log` | The first run, kept: one break not run (see below) |
| `evidence/T3-values-mutations.run2.log` | The second run, kept: eighteen caught, but three breaks written over two lines, which the anchor check cannot read (see below) |

## The tests were tested

Eighteen breaks in `T3-values-mutations.sh`, each caught (`evidence/T3-values-mutations.log`):
- **Numbers:**
  - division rounding half up;
  - a product past 18 places cut, not rounded;
  - an addition that wraps;
  - a product that wraps;
  - scales compared without being brought together;
  - division by zero giving zero.
- **Dates:** years counted in blocks of 365 days.
- **The check:**
  - two currencies meeting in `+`;
  - a number written beside money not held to its places;
  - an unknown fact allowed;
  - the words without the currency.
- **Evaluation:**
  - a visited line not counted as a step;
  - text found in a list whatever its case;
  - the smallest over no lines given as 0;
  - a lookup with no row giving the first row;
  - `&&` running its right side when the left decides;
  - a fact of the wrong type taken.
- **The guard:** the purity guard blind to `HashMap`.

## What self-verification found

- **A wrapping addition was invisible to the tests as first written.** The only sum in the overflow test was
  `i128::MAX + 1`, which wraps to exactly `i128::MIN`. `Decimal::new` refuses `i128::MIN` anyway, so that sum could
  not tell a checked addition from a wrapping one. Writing the break showed it, and two sums that wrap past
  `i128::MIN` were added before the break run: `MAX + 2`, and 10^38 + 10^38.
- **One break did not run the first time.** `cargo fmt` split the addition line after the script was written, so its
  text was not found and the run reported it NOT RUN: 17 caught, 1 not run. Run 1 is kept as
  `evidence/T3-values-mutations.run1.log`. With the text as formatted, run 2 caught all eighteen.
- **The anchor check refused run 2's script.** `check-break-anchors` (BLD-012) reads each break from one line, and
  three of the breaks had a text over two lines, so the commit's check failed. The three were rewritten on one line,
  doing the same harm, and run 3 (`evidence/T3-values-mutations.log`) caught all eighteen:
  - the wrapping addition takes the wrapped sum when the checked one fails;
  - the uncounted visit gives back the step just taken;
  - the missing row falls back to the table's first row.
- **"Takes the currency, in those same places" was ambiguous** in the detail. Before the tests ran, it was settled as
  "takes the currency and its places": `0` beside SGD is SGD 0.00, so a written number beside money prints and reads
  like the money. The detail was corrected the same day.

## Not covered

- **Task 6:**
  - storing a checked tree beside its text in `control.rule`;
  - the facts each command gives;
  - a rule's condition must be true or false.
- **Task 8:** a calculation's declared inputs and its output's scale.
- **Words:** the words of a lookup and of a comparison say no more than task 2's. "Three lines or more" for
  `lines.count() >= 3` (section 6.1's example) is not built.
