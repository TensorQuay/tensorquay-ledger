# Verification report: M8: a pack's saved report over a field of its own pack

| | |
|---|---|
| Milestone | M8 |
| Task | A fault found while writing the worked example pack of `docs/PACKS.md`: a pack could not save a report grouped by, or filtered on, a field the same pack adds |
| Cases | PCK-023 (new, `docs/design/test-cases/phase-1-first-shop.md`) |
| Date | 18 December 2026 |
| Verdict | Passed. Red: the new planner test fails on the fault; green: the 13 planner tests pass; 4 breaks of 4 caught; the worked example's pack installs and its report runs (ONL-005) |

## The fault

A pack installs in two passes. First its plan is made: each entry becomes a step, and a step **needs** the objects of
the same pack it refers to. Then the installer previews the steps whose needs are already met, each as its own dry run
of the gate, before anything is written. A dry run is rolled back, so a step previewed before the object it uses is
made finds that object missing.

The plan knew a report's needs only from its `measures`. A report that grouped by, or filtered on, a field the same
pack adds (`group_by = ["party.channel"]`, `where = "party.channel = website"`) needed nothing, so it was previewed
next to the field's own step, and `report.save`'s check found no such grouping:

```
ledgerd: report [takings-by-channel]: there is no grouping party.channel
```

The pack was refused whole. A pack author would meet this as soon as a pack brings a field and a report over it,
which is the first thing a trade pack does. It was found by the worked example (an online seller's pack, case
ONL-005), written as an outside contributor would.

## What was changed (`crates/ledger-services/src/packs/plan.rs`)

- A section may be marked as holding a question of the reporting model (`groupings`). Only `reports` is.
- For such an entry, the plan reads the question with the reporting model's own parser
  (`ledger_control::reports::Question::parse`): the groupings it groups by, and those its filters name.
- Each one that is a field of the pack itself becomes a need, so the report is previewed and made after the field.
- A core grouping, or a field of no pack of this one, is not a need. Whether it exists is the gate's own check, as
  before. A question that does not parse names no need; the gate's check of the step says what is wrong.
- `docs/PACKS.md`: the reports row says a report may refer to the pack's own fields it groups by or filters on.

## Tests

`crates/ledger-services/tests/pack_plan.rs`, `a_pack_s_report_over_its_own_field_needs_the_field`. A pack with the
field `party.channel` and three reports:
- grouped by `party.channel`: it needs the field;
- filtered on `party.channel = website`: it needs the field;
- grouped by `account` (core) and `party.grade` (a field of no pack of this one): it needs nothing.

End to end, the worked example's pack (`packs/trade/online-seller-1.0.toml`) installs with its report
`takings-by-channel`, and the report answers one row per channel (ONL-005, in the example's own commit).

## Red and green

| Run | Result | Log |
|---|---|---|
| Red: the new test, with `plan.rs` as on main | fails: the report needs `[]`, not the field | `evidence/PCK-report-own-field.red.log` |
| Green: every planner test, with the change | 13 of 13 pass | `evidence/PCK-report-own-field.green.log` |

## Breaks

`verification/M8/PCK-report-own-field-mutations.sh`, run with the planner's tests: **4 of 4 caught** (run time in the log).
An earlier run that also ran the worked example's ONL-005 caught the same 4; the example's own commit carries that test.

| Break | Caught by |
|---|---|
| a report's groupings are not looked at | `a_pack_s_report_over_its_own_field_needs_the_field` |
| the fields it groups by are not taken | `a_pack_s_report_over_its_own_field_needs_the_field` |
| the fields it filters on are not taken | `a_pack_s_report_over_its_own_field_needs_the_field` |
| any field of the pack is taken as a need, named or not | `a_pack_s_report_over_its_own_field_needs_the_field`, `a_pack_s_report_is_saved_and_retired_with_its_pack` |

Log: `evidence/PCK-report-own-field-mutations.log`.

## Not changed

- The installer's preview itself: each step is still tried on its own, once its needs are met.
- A measure's own filter (decision 0017) names a grouping of its subject's own columns and units only, never a field,
  so measures need no such change.
