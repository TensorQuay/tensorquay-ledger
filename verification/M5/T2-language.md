# Verification report: M5, task 2: the expression language

| | |
|---|---|
| Milestone | M5 Dictionary, rules, calculations |
| Task | T2 of `docs/design/m5-dictionary-rules-calculations.md` ("Task 2 in detail"; sections 4.2, 6.1) |
| Cases | EXP-004 (the size), EXP-005 (the words), EXP-007 (order of operations); parse errors with their position |
| Date | 5 December 2026 |
| Verdict | **Verified.** `ledger-expr` parses the grammar of section 6.1 into a tree that keeps every node's span. It refuses what it cannot read, naming the line and column. It holds the limits of 2,000 characters and 200 nodes, prints a tree back as text that parses to the same tree, and says each expression in words. It has no dependency, and no floating point |

## What was built

- **`crates/ledger-expr`:** a new crate, ring 1C. It depends on nothing in the workspace and nothing outside it but the
  standard library. The crate graph check: 8 crates, 8 edges, all allowed.
- **`parse(text, &Limits)`:**
  - a lexer and a recursive-descent parser, one function per rule of the grammar;
  - a number kept exactly as written: its digits and its scale, at most 18 decimals;
  - text with the escapes `\"` and `\\`;
  - `true`, `false` and `in` as words of the language.
- **Errors:** `ParseError` gives a line and a column, counted in characters from 1. Its message names what was expected
  and what was found, and says "after `+`" when an operator has nothing to its right.
- **`Display`:** a tree prints back fully bracketed. A `!` is bracketed where only a whole condition may stand, and a
  number, `!` or `-` is bracketed before a `.`.
- **`words`:** a sentence for each kind of node. A function over lines reads its variable as "the line": for example,
  `lines.sum(l, l.amount)` reads "the sum over the lines of the line's amount". Task 3 adds what only types know.

## What it must do

All tests are in `crates/ledger-expr/tests/language.rs`, level 0.

| Case | Test | Result |
|---|---|---|
| EXP-007: `*` before `+`; brackets first; left to right; sums before comparisons | `exp_007_times_before_plus_and_brackets_first` | Passed |
| EXP-007: `&&` before `||`; `!` over a whole comparison; `in` | `exp_007_and_before_or_and_not_over_a_comparison` | Passed |
| EXP-007: `-` takes a member; the choice is lowest and groups to the right | `exp_007_minus_takes_a_member_and_the_choice_is_lowest` | Passed |
| EXP-004: 2,000 characters accepted, 2,001 refused | `exp_004_two_thousand_characters_and_no_more` | Passed |
| EXP-004: characters counted, not bytes | `exp_004_characters_are_counted_not_bytes` | Passed |
| EXP-004: 200 nodes accepted, 201 refused (a list's items count) | `exp_004_two_hundred_nodes_and_no_more` | Passed |
| EXP-005: 36 expressions, one of each kind of node, with their sentences | `exp_005_each_kind_of_node_says_what_it_does` | Passed |
| Parse errors with line and column, 15 kinds, one on a second line | `a_parse_error_names_its_line_and_column`, `a_comparison_is_not_chained` | Passed |
| Numbers, text escapes, lists, calls, member calls, spans | four tests | Passed |
| A thousand random trees print and parse back the same | `a_thousand_random_trees_print_and_parse_back_the_same` | Passed |
| A thousand random strings: never a panic; every error inside the text | `a_thousand_random_strings_never_panic_and_name_a_place_in_the_text` | Passed |
| EXP-003's guard, before any arithmetic: no `f32` or `f64` in the crate, and the guard sees both | two tests | Passed |

## Run it again

```
scripts/capped cargo test -p ledger-expr
timeout 1800 verification/M5/T2-language-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T2-language.red.log` | Before the code: 14 of 16 tests fail. The float guard, and the random strings that cannot make a stub panic, pass |
| `evidence/T2-language.green.log` | After: 17 passed. The guard's self-test was added with the break script |
| `evidence/T2-language-mutations.log` | Ten breaks, ten caught |
| `evidence/T2-language-mutations.run1.log` | The first run, kept: two of its breaks changed nothing (see below) |

## The tests were tested

The ten breaks of `T2-language-mutations.sh`:
- `*` read at the level of `+`;
- `&&` at the level of `||`;
- `!` binding only its name;
- a column off by one;
- the character limit off by one;
- a list's items not counted;
- a comparison's words reversed;
- an escaped quote ending the text;
- input left after an expression accepted;
- the float guard blind to `f64`.

## What self-verification found

- **Two of the breaks, as first written, changed nothing.** Adding `*` to the operators of the sums still left the
  products below taking it first, and the same was true for `&&` and `||`. The tests were right; the breaks were not.
  Each now skips the level below it, and both are caught. The first run is kept.
- **The float guard could not have failed.** The crate has no floating point, so a guard blind to `f64` would still
  pass. A self-test on a sample with both types, and with a longer name that only contains one of them, now holds it.

## Not covered (task 3)

- **Task 3:**
  - types and the type check;
  - exact arithmetic;
  - evaluation and the step limit;
  - the words only types can give, such as a currency.
- **Later tasks:** the fixed set of functions is checked when an expression is saved (tasks 3 and 6). The parser takes
  any name with brackets as a call.
