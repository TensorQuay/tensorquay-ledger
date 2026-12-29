# Verification report: M8: a break on a pack changes a version that its tests read

| | |
|---|---|
| Milestone | M8 |
| Task | Thirteen breaks of the sales pack's rules changed a file that no test of theirs read |
| Cases | BLD-031 |
| Date | 30 December 2026 |
| Base | ``d58629d`` (main) |
| Verdict | PASS |

## What was wrong

A pack's file never changes once it is in main, so a new rule comes with a new version, and the tests move on to it. Four break lists (sales, invoices, refunds, payouts) stayed at version 1.2 of the sales pack while their tests read 1.5.
Their breaks of the pack's rules changed nothing that was read. Each text still stood in the old file, so `scripts/check-break-anchors` was content. The refunds' list was put right when it was next run whole; it showed the other three. A fifth, the walk's own list, broke 1.3, while the walk ends on the newest.

The ledger itself was never wrong by it. But a rule of the pack loosened in 1.5 wouldn't have been noticed by these lists.

## What it does now

`scripts/check-break-anchors` looks at each break on a pack: when the test programs that its list runs name that pack by newer versions only, the break is refused, and the version that is read is named. It is a step of every whole check. A version in a constant of the pack's name counts, and the walk counts as reading the newest.

The four lists break version 1.5. Two of the sale's texts read otherwise there, as the limit counts a line's discount and the order's together. The three breaks "the discount rule only warns" are now "the discount rule holds nothing":
the words they changed stand twice in 1.5, for the limit and for a sale under cost.

## Evidence

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/read-packs.red.log` | 5 fail on main's sources |
| Green | `evidence/read-packs.green.log` | 12 pass, none fails |
| Breaks | `evidence/read-packs-breaks-*.red.log` | 9 of 9 caught |
| Older breaks | `evidence/read-packs-older-*.red.log` | the four lists' breaks on the pack, aimed anew: 9 of 9 caught |
| A shop's whole life | `evidence/read-packs-walk.green.log` | every step holds |
| The whole check | `evidence/read-packs-workspace.green.log` | `check: all passed`: 2,439 tests pass, none fails, 6 are ignored; 3,842 break anchors, each on one line |

## Not done

- **Tests that name no version aren't judged:** they may take the newest there is, or get it from a program. A list whose tests do so can still break an old version unseen.
- **A list whose tests name the old version too,** for an upgrade, is accepted. A break on it may still prove nothing.

## Run it again

```
scripts/tests/read_packs_test.sh
verification/M8/read-packs-mutations.sh     # exits 1 when every break is caught
```
