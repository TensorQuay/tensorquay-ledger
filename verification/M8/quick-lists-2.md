# Verification report: M8: no way round for a break list that builds everything

| | |
|---|---|
| Milestone | M8 |
| Task | what a second reader of the quick break lists found, before every list is run once more (BLD-029) |
| Date | 27 December 2026 |
| Base | `d821e23` (main) |
| Verdict | **Done.** Shown red first. Every break of the rule is caught, two of the changed lists catch all of theirs, the whole check passes |

## What was wrong

- **Seven lists still ran whole crates,** by a default the checker took for a name: `cargo test ${TESTS:--p ledger-gate -p ledgerd}`.
- **The checker knew only one word for all of them.** `cargo test` without a crate, `--all`, `--test '*'` and `--package=NAME` went through.
- **Eleven lists didn't build a program their tests start** (`tql`, `ledger-sim`). In an empty build folder their tests fail for want of it, and every break would seem caught; only the last line
  says that they fail on the code as it is.

## What it does now

- **The seven name the programs that saw their breaks,** one to three of them, by their logs. `TESTS` still says others when it is set.
- **The eleven build those programs** first; if they don't build, no break counts as caught.
- **The checker reads what stands behind `${X:-`** as if it stood there, and refuses the four ways above. Any other variable counts as a name only in a script that has some.

## Red, green, breaks

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/quick-lists-2.red.log` | main's checker with the new cases: 6 fail on main's sources |
| Green | `evidence/quick-lists-2.green.log` | the checks of the tools: 115 pass, none fails |
| Breaks | `evidence/quick-lists-2-breaks-1-1.red.log` | 8 of 8 caught |
| Two of the seven, run whole | `evidence/quick-lists-2-older-*.red.log` | `M2/T3-owes` and `M4/T5-approvals`: 17 of 17 caught |
| The whole check | `evidence/quick-lists-2-workspace.green.log` | `check: all passed`: 2,082 tests pass, none fails, 5 are ignored; 3,149 break anchors, each on one line |

## Not done

- **Other spellings of a test run** (`cargo -q test`, `cargo t`, `cargo nextest run`) are not seen as one. No list has them.
- **A list that builds a program and doesn't run it** is not refused, as long as it names it.

## Run it again

```
scripts/check-break-anchors
verification/M8/quick-lists-mutations.sh     # exits 1 when every break is caught
```
