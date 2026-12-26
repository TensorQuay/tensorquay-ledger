# Verification report: M8: a break list builds the test programs it runs, no others

| | |
|---|---|
| Milestone | M8 |
| Task | Before version 1 every break of every list is run once more; most of that time was spent building programs nobody ran (BLD-029) |
| Date | 27 December 2026 |
| Base | `1c47090` (main). Red, green and breaks ran on the mains before it |
| Verdict | **Done.** Shown red first. Every break of the rule is caught, two lists catch what their logs say, the whole check passes |

## What was wrong

- **121 of 189 lists** built every test program of their crates for each break (`cargo build --tests`; the service alone has 73), and then ran two or three.
- **22 lists of M1 to M4** ran whole crates for each break, up to 158 test programs. In the 15 looked at, one to eight programs had seen a break.

## What it does now

- **Each list builds what it runs:** `cargo test --test NAME --no-run` in place of `cargo build --tests`. The programs a test starts (`tql`, `ledger-sim`,
  `ledgerd`) are built by name where nothing else in the list builds them.
- **15 of the 22 run the fewest programs that saw every break:** by the list's own log; where a test has another name since, by a later log, or by the test that
  holds the promise today. No text of any break is changed.
- **A new list can't bring it back:** `scripts/check-break-anchors`, a part of every check, refuses `cargo build --tests`, and a run that names no program of
  crates with more than five.

## Red, green, breaks

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/quick-lists.red.log` | main's checker with the new cases: three wide lists pass unseen. A fourth check fails there because the break list of the new rule finds no text |
| Green | `evidence/quick-lists.green.log` | the checks of the tools: 109 pass, none fails |
| Breaks | `evidence/quick-lists-breaks-1-1.red.log` | 5 of 5 caught |
| Two of the changed lists, run whole | `evidence/quick-lists-older-*.red.log` | `M2/T2-items`, now one test program, and `M7/T5f-saved-reports`, now three: 24 of 24 caught |
| The whole check | `evidence/quick-lists-workspace.green.log` | `check: all passed`, on main: 2,066 tests pass, none fails, 5 are ignored; 3,100 break anchors, each on one line |

## Not done

- **Seven lists still run whole crates,** by a default the checker doesn't read (`${TESTS:-...}`): `M2/T3-owes`, `M2/T4-holds`, `M2/T5-documents`, `M2/T8-redact-merge`, `M4/T4-rules`,
  `M4/T5-approvals`, `M4/T6-expiry-propose`. Nor does it know `cargo test` without a crate, `--all`, or `--test '*'`.
- **Eleven lists don't build a program their tests start** (`tql` or `ledger-sim`), as before this change: in an empty build folder their breaks would seem caught, and the last line says that the
  tests fail on the code as it is. `M4/fix-break-anchors-rerun`, `M6/T1-jobs`, `M6/T2-nightly`, `M6/T10-exit`, `M7/fix-page-origin`, `M8/T3-sections`, `M8/T5b-invoices`,
  `M8/T8b1-pack-business-measures`, `M8/T8b2-variant-fields`, `M8/T14d-connect`, `M8/T14d-skill`. Both come next, before every list is run once more.
- The other lists are changed by the same program and read, not run. A list whose program was left out would say so: its breaks count as not run or missed.
- What the lists run is as it was, but for the 15. A break seen there by several tests is now seen by fewer.

## Run it again

```
scripts/check-break-anchors
scripts/tests/tools_test.sh
verification/M8/quick-lists-mutations.sh     # exits 1 when every break is caught
```
