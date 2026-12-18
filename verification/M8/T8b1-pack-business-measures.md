# Verification report: M8, T8b-1: a pack's business measures

| | |
|---|---|
| Milestone | M8 |
| Task | T8b-1: a pack's business measures as pack data; and, from T8a's review, a measure's own filter the model does not hold is a fault (design `docs/design/m8-shop-track.md`, section 8.2) |
| Cases | No case of its own: the first of the fashion pack's four parts (T8b-1 to T8b-4). The pack's `sell_through` and `weeks_of_cover` (section 8.2) are business measures; T8b-4 writes them into the pack |
| Date | 18 December 2026 |
| Base | `053e293` (main after PRs #15 and #16; first written on `365616f`, then rebased) |
| Verdict | **Passed.** Red first, then green; 11 of 11 breaks caught, and every touched break script of M7 and M8 again; the whole check passed on `053e293` |

## What it is

A pack held base measures (M7, T5e), but the measures a fashion shop asks for, sell-through and weeks of cover, are
expressions over them. A business could define them with `measure.define`; a pack couldn't. Now it can, and they stay
the pack's.

## What was changed

- **The manifest's `business_measures` section** (`crates/ledger-services/src/packs/plan.rs`): each entry is the
  inputs of `measure.define` (`code`, `expression`, `places`, `empty_note`), run by the installer, as `fields` are by
  `field.add`. The plan reads the expression's names (`ledger_control::expressions::names`, new): each one is a measure
  of the pack, of a pack it requires, or of the core, or the plan says so before anything is written. A step needs the
  pack's measures it reads, so it comes after them. Removal goes in reverse: the business measures first, by the
  installer's `measure.uninstall`. An upgrade that changes one defines it again, its next version (the kind `measure`
  was already changed in place).
- **One code is one object of its kind in a manifest,** whichever section names it: the "twice" check now runs across
  sections. Before, it ran within one section, and a business measure could take a base measure's code in the same
  pack.
- **Migration 0057:**
  - `control.define_measure` (0056's) knows who runs it, as `control.save_report` does (0046): run by the installer,
    the measure is the pack's (origin `pack`). Run by anyone else, it refuses a pack's measure's code; the installer's
    refuses the code of the business's own.
  - `control.retire_measure` (0042's) refuses a pack's measure: it goes with its pack.
  - `control.pack_object_use` (0045's): a pack's measure is held back by the business's own measures that read it, not
    by its own pack's business measures, which are removed before it.
- **The builder** (`crates/ledger-control/src/reports.rs`, from T8a's review): a measure's own filter on a grouping
  its subject does not hold, or with too few values for its operator, is a fault of the question. Before, the measure
  was summed without it, a wider sum, and a `between` of one value would have panicked. `Model::from_json` already
  refused both; a model built by hand no longer leans on it.
- **Reference packs** `packs/reference/ref-stock-1.0.toml` and `1.1`: three base measures with their own filter and
  window, and business measures over them (`on_hand_end`, `sell_through`); 1.1 changes `sell_through` and adds one
  over the core's measures.
- **Docs:** the `business_measures` row of `docs/PACKS.md`; "As built, task 8b-1" in section 8.2 of the design.
- `measure.install` and the registry are unchanged (`m8.3`).

## How it was decided

The plan first made a pack's business measure with the installer's `measure.install`, its `aggregate` optional and an
`expression` added. An existing test caught what that cost: a base measure without its aggregate passed the plan, and
would be refused only at install (`pack_plan::a_pack_s_measure_is_installed_after_its_field_and_uninstalled_before_it`).
So it is `measure.define`, run by the installer, as the approved plan said (`T8b-notes.md`, 2a). The tests were
changed to that, and red was captured again on them, with the code set aside.

## What it must do

| Promise | Test | Result |
|---|---|---|
| A pack's business measure answers, its empty note when it divides by zero, and is listed as the pack's (`kind` business, `origin` pack) | `ledger-gate` `pack_business_measures::a_pack_s_business_measure_answers_and_is_the_pack_s` | Passed |
| Checked before it is written, as the business's own: what it reads is there; no aggregate or filter; not the code of a base measure of the pack or the core; places 0 to 6; not the code of the business's own measure | `…::a_pack_s_business_measure_is_checked_before_it_is_written` | Passed |
| The business can't define a measure under a pack's measure's code, nor retire one; its own over the pack's it may | `…::the_business_can_neither_take_nor_retire_a_pack_s_measure` | Passed |
| Defined again by the installer: its next version, one live | `…::defined_again_by_the_installer_it_is_its_next_version` | Passed (and before the code: a guard) |
| The database alone: `define_measure` and `retire_measure` refuse a pack's measure in a session that is not the installer's | `…::the_database_keeps_a_pack_s_measure_the_pack_s` | Passed |
| The plan: `business_measures` to `measure.define`, after the measures it reads (its needs read from the expression), the core's read without a need; removed first, by `measure.uninstall` | `pack_plan::a_pack_s_business_measure_is_installed_after_the_measures_it_reads` | Passed |
| The plan's faults: a measure read that is nowhere; an input `measure.define` doesn't take; the expression missing or not parsing; places not a whole number; a code in two sections | `pack_plan::a_pack_s_business_measure_is_checked_before_anything_is_written` | Passed |
| An upgrade changes one in place and adds one; one dropped is uninstalled | `pack_plan::an_upgrade_changes_a_pack_s_business_measure_in_place_and_adds_one` | Passed |
| Through `ledgerd pack` and `tql`: installed (5 objects), upgraded (two `measure.define`, nothing else), its removal held back by the business's own measure over the pack's base measure (named), not by the pack's own business measures; removed (6 retired) | `ledgerd` `packs::a_pack_s_business_measures_install_upgrade_and_go_with_it` | Passed |
| A filter the model does not hold, or a `between` of one value, an `=` or `in` of none: a fault naming the measure, never a wider sum or a panic | `ledger-control` `measure_windows::a_filter_the_model_does_not_hold_is_a_fault_not_a_wider_sum` | Passed |
| Everything of M7 and T8a as before | every test of `ledger-control`, `ledger-gate`, `ledger-services`; `ledgerd`'s `packs` and `migrate`; `ledger-kernel`'s `schema` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo test -p ledger-control
scripts/capped cargo test -p ledger-gate
scripts/capped cargo test -p ledger-services
scripts/capped cargo test -p ledgerd --test packs --test migrate
verification/M8/T8b1-pack-business-measures-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T8b1-builder.red.log` | Before the code: the filter test fails, `shelf = A1` built with no fault; the other 7 pass |
| `evidence/T8b1-gate.red.log` | Before the code: 4 of 5 fail (kept as `business`; the business takes and would retire the pack's code; the installer takes the business's; the database refuses nothing). "Defined again" passes: `define_measure` made next versions already |
| `evidence/T8b1-pack-plan.red.log` | Before the code: the 3 new tests fail (no section `business_measures`); the other 12 pass |
| `evidence/T8b1-ledgerd.red.log` | Before the code: `ledgerd pack install` refuses the file: no section `business_measures` |
| `evidence/T8b1-builder.green.log` | After: every test of `ledger-control`, 59 passed |
| `evidence/T8b1-gate.green.log` | After: every test of `ledger-gate`, 383 passed |
| `evidence/T8b1-pack-plan.green.log` | After, rebased on `05dc989`: `ledger-services`' `pack_plan`, 16 passed (12 of before, the packs fix's 1, these 3). Every test of `ledger-services` runs in the whole check |
| `evidence/T8b1-ledgerd.green.log` | After, rebased: `ledgerd`'s `packs` and `migrate`, 23 passed |
| `evidence/T8b1-schema.green.log` | After: `ledger-kernel`'s `schema`, 9 passed (migrations 1 to 57) |
| `evidence/T8b1-pack-business-measures-mutations.red.log` | The 11 breaks below: caught 11, missed 0 |
| `evidence/T8b1-rerun-M7-*.red.log`, `evidence/T8b1-rerun-M8-PCK-report-own-field.red.log` | The break scripts this change touches, run again on it: every break caught |
| `evidence/T8b1-workspace.green.log` | `scripts/check`, the whole check, rebased on `053e293`: 1289 tests passed in 159 test binaries; format, clippy, break anchors, evidence audit; `check: all passed` |

## The tests were tested

`verification/M8/T8b1-pack-business-measures-mutations.sh` breaks each promise once and runs the tests above
(`ledger-control` `measure_windows`, `ledger-gate` `pack_business_measures`, `ledger-services` `pack_plan`, `ledgerd`
`packs` for `a_pack_s_business_measures`). Every break is caught:

| Break | Tests that fail |
|---|---|
| a pack's business measure kept as the business's (`define_measure` writes origin `business`) | 5 |
| the business takes a pack's measure's code | 2 |
| the installer takes the business's measure's code | 1 |
| the business retires a pack's measure | 2 |
| a pack's own business measures hold back its removal (`pack_object_use` reads every business measure) | 1 |
| the plan does not read what a business measure's expression names | 3 |
| an expression's right side not read for its names (`walk(right)`) | 2 |
| a code named in two sections is two objects (`seen` kept per section) | 2 |
| a pack's business measure made by the installer's `measure.install` | 3 |
| a filter on a grouping the model does not hold is skipped, a wider sum | 1 |
| a `between` with one value is taken | 1 |

**Breaks of M7 moved.** 0057 replaces three functions, and `plan.rs` changed under four breaks:
- `control.pack_object_use`: T4's two and T5e's two now break 0057's lines.
- `control.define_measure` and `control.retire_measure`: T5b's five break 0057's. "The next version is not the next"
  is back on the line that counts the next version (in 0057 that line is `define_measure`'s alone; in T8a it had moved
  to the `values` line). `define_measure`'s new lookup of the measure held takes `for update`, as the other lookups
  do, which also keeps T5b's "defining a measure again leaves its earlier version live" on one line.
- T1's "an object may be in a pack twice" breaks the new check across sections.
- T5f's "the core's measures are not known to the planner" and T7a's "a business's measure is the installer's" broke
  lines that the new section repeats (`core: CORE_MEASURES,`, `business: "measure.define",`). Those two lines of the
  `reports` and `measures` sections now carry a comment saying what they are, and the breaks name them whole.

Each of the six scripts runs again on this change, and so does the packs fix's
`verification/M8/PCK-report-own-field-mutations.sh` (it breaks `plan.rs` too): T1 16 caught, T4 15, T5b 16, T5e 18,
T5f 14, T7a 33, PCK-report-own-field 4; none missed or not run. M7's own evidence stays as it was.
`scripts/check-break-anchors`: 1724 breaks, each found on exactly one line.

**The rebases.** Onto `05dc989`, then `053e293` (an example pack and its tests, no code; the evidence manifest regenerated, not merged). `05dc989` added a `groupings` field to every section (true for `reports` only): `business_measures`
takes `false`, as its expression names measures, not groupings. Its block in the needs loop reads
`if of_this_pack && !needs.contains(&need) {`, which does not hold T1's anchor `if !needs.contains(&need) {`; that
break stays on one line and is caught.

## Open

- **A business measure reads base measures only** (M7, 5b): the design's `weeks_of_cover = on_hand_end /
  weekly_sales_4w` is written over the base measures in T8b-4, as T8a's test did.
- **In a profile,** the business's own measures are still the `measures` section (task 7a). A `business_measures`
  section in a profile was not tested here, and the export does not write one.
- **T8b-2 to T8b-4** follow: variant attributes (FSH-005), grouping by size and item code, the pack file (FSH-006).
