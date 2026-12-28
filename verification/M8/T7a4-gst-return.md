# Verification report: M8 task 7a: the GST return

| | |
|---|---|
| Milestone | M8 |
| Task | T7a, change 4: the boxes of Singapore's return from the shop's own papers |
| Cases | SGP-001, SGP-002 |
| Date | 29 December 2026 |
| Base | ``88cbed9`` (main) |
| Verdict | PASS |

## What it does

`tql taxreturn get --period 2023-11..2024-01` works out the F5 for whole months: each box exactly, and as it is typed into the form. It files nothing, and says so. No accountant has reviewed it, and it says that too.

- **The boxes are the pack's** (`sg` 1.2, a section `[[tax_returns]]`): the core knows no box and no country.
- **What stands in no box is named with its papers:** codes left out on purpose, any other code, GST from before the registration or after its end, another currency, entries by hand on the tax accounts, takings by hand that only box 13 has, papers without a code, goods received.
- **`--box 1` lists the papers behind a box;** they add up to it.
- **The whole business or nothing:** who sees some of the shops is refused.

The quarter was worked out by hand first; the test and a shop's whole life compare every box with it.

Core migration 0108, registry m8.24, pack `sg` 1.2.

## Evidence

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/T7a4-gst-return.red.log` | 17 fail on main's sources |
| Green | `evidence/T7a4-gst-return.green.log` | 518 pass, none fails |
| Breaks | `evidence/T7a4-gst-return-breaks-*.red.log` | 46 of 46 caught |
| Older breaks | `evidence/T7a4-gst-return-older-*.red.log` | narrowed, see below: 17 of 17 caught |
| A shop's whole life | `evidence/T7a4-gst-return-walk.green.log` | every step holds |
| The whole check | `evidence/T7a4-gst-return-workspace.green.log` | `check: all passed`: 2,366 tests pass, none fails, 6 are ignored; 3,606 break anchors, each on one line |

**The older breaks were narrowed.** A break is run again when the text it breaks stands on a line this change wrote, or at most four lines from one: 13 of 17 in tax-lines, 1 of 42 in sg-pack, 1 of 25 in T3-sections,
1 of 31 in T6b-purchases, 1 of 11 in fix-tql-tables.

## Not done

- **Goods given away or taken for oneself** aren't looked at; OPERATING says to ask an accountant.
- **Goods received carry no GST yet.** The return says how many receipts there were and what they are worth. The next change gives them a tax code.
- **Nothing is kept of a filing.** A paper recorded later changes an old quarter: keep a copy of what you filed.
- **Boxes 9 to 12 and 14 to 21,** which the return names as not covered, and what a last return (F8) asks for besides.
- **No accountant has reviewed the figures or the words.**

## Run it again

```
scripts/capped cargo test -p ledgerd --test gst_return
verification/M8/T7a4-gst-return-mutations.sh     # exits 1 when every break is caught
```
