# Verification report: M7, task 5e: a measure over a field, and a pack's measures

| | |
|---|---|
| Milestone | M7 Shared services |
| Task | T5e of `docs/design/m7-shared-services.md` ("Task 5e in detail") |
| Cases | RPT-006, and RPT-014 for the installer's own command (`docs/design/test-cases/phase-1-first-shop.md`, section 4) |
| Date | 6 December 2026 |
| Verdict | **Verified.** A pack brings a base measure over a number field of a line. A measure that needs a field class the asker does not hold is refused, exit 5, naming the measure, the field and the class; so is a business measure over it; nothing comes back and nothing is quietly left out. Only the installer installs a base measure. Removal is refused while a line holds the field's values or the business's own measure reads the pack's |

## What was built

- **A base measure over a number field of the line:** `cost_total` sums `line.unit_cost`. A line's field is a grouping
  and a filter too (`line.cost_centre`).
- **Field classes on measures:** a measure needs the class of the field it reads; a business measure needs the classes
  of the base measures it reads. Asked without it: exit 5, naming the measure, the field and the class.
- **A pack's measures:** the section `[[measures]]`; the installer's own commands `measure.install` and
  `measure.uninstall` (rule `installer.only`; their functions are not granted to the service's role). Registry `m7.6`.
- **Migration 0045:** the measure's field; the journal's view gives a line's fields by slot, only those of the classes
  the session holds; `control.install_measure`, `control.uninstall_measure`; `control.pack_object_use` knows a line's
  field and a pack's measure.
- **The reference pack `ref-cost`** (1.0 and 1.1): a cost field on a line and a measure over it.

## What it must do

| Case | Test | Result |
|---|---|---|
| RPT-006 at the gate: the owner is answered the cost by account and by the line's cost centre, and a margin over it. A clerk who reads the journal and holds no class is answered for money, and refused (exit 5, naming `cost_total`, `line.unit_cost` and `cost`) for the cost, for the cost beside another measure, for the margin, and for the cost as a grouping; nothing comes back. The view gives the clerk's session only the public field. The field retired: the measure and the margin are no longer answerable, every other question is | `rpt_006_a_measure_needing_a_hidden_field_class_is_refused_not_reduced` | Passed |
| RPT-014: the service's gate refuses `measure.install` and `measure.uninstall` to the owner (rule `installer.only`); the service's role cannot call their functions. Eleven measures the installer may not install are refused with nothing written (an aggregate that is not one, a field that is not there, not a number, or a party's; a column that is not the subject's; a column and a field; a subject that is not one; a code of the core's; a kind of value; a sign). Installed again: version 2, version 1 retired by the same event; the pack owns it. Uninstalled only while the pack is being removed; never a measure of the core or of the business | `rpt_014_a_base_measure_is_installed_by_the_installer_and_by_no_one_else` | Passed |
| Through `ledgerd pack` and `tql`: the pack `ref-cost` installed; the cost and a margin asked by the owner; `tql measure list` shows a base measure of a pack; the clerk refused, exit 5, with no figure in what comes back; upgraded to 1.1 by two `measure.install` and nothing else (version 2, and a new count of costed lines); removal refused while two lines hold the field's values and while the business's measure reads the pack's | `rpt_006_a_pack_s_measure_over_a_cost_field_through_ledgerd_and_tql` | Passed |
| The planner: a measure is installed after the field it reads, uninstalled before it; a changed measure is installed again; a dropped one is uninstalled; a measure's faults name it | `a_pack_s_measure_is_installed_after_its_field_and_uninstalled_before_it` | Passed |
| The builder: a field read by its slot, a bind, summed as a number; the class it needs, said with the measure; a business measure over it; a line's field as a grouping and a filter; a subject without a line's fields | two tests of `crates/ledger-control/tests/reports.rs` | Passed |
| Every earlier case | `scripts/check` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo build -p ledgerd -p tql
scripts/capped cargo test -p ledger-control --test reports
scripts/capped cargo test -p ledger-services --test pack_plan
scripts/capped cargo test -p ledger-gate --test field_measures
scripts/capped cargo test -p ledgerd --test packs
CARGO_INCREMENTAL=0 timeout 7200 verification/M7/T5e-field-measures-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T5e-builder.red.log` | Before the code: two tests of the builder fail |
| `evidence/T5e-gate.red.log` | Before the code: "there is no command measure.install" |
| `evidence/T5e-plan.red.log` | Before the code: the planner does not know `[[measures]]` |
| `evidence/T5e-field-measures.green.log` | After: the builder, the planner, the gate's field measures, reports, measures, fields, installer, registry and functions, the packs and reports through `ledgerd` and `tql`, the served commands, the migrations |
| `evidence/T5e-field-measures-mutations.red.log` | Eighteen breaks, eighteen caught (the second run; the first missed one, see below) |
| `evidence/T5e-rerun-*.red.log` | Seven earlier break scripts of M7 run again: all caught |
| `evidence/T5e-report-times.json` | The questions timed again: the view gained a join |

**The test through `ledgerd pack` and `tql` was written after the code.** The builder's, the gate's and the planner's
tests were red first.

## The tests were tested

Eighteen breaks in `T5e-field-measures-mutations.sh`:

- **The view and the functions (migration 0045):**
  - the view gives a line's fields of every class;
  - a field that is not a number is summed;
  - a pack's measure takes the code of a measure of the core;
  - a column that is not the subject's is measured;
  - a field of a party is measured;
  - a measure installed again leaves its earlier version live;
  - the installer uninstalls a measure of the core;
  - a line's field that holds values counts as unused;
  - a measure the business's own measure reads counts as unused.
- **The builder:**
  - a measure over a field needs no class;
  - a line's field as a grouping needs no class;
  - a field's values are summed as text;
  - a count over a field is given as text.
- **The gate:**
  - a measure whose field is retired stays in the model;
  - the service may install a measure.
- **The planner:**
  - a pack's measure is kept when the pack is removed;
  - a changed measure stops an upgrade;
  - a dropped measure stops an upgrade.

**The first run caught seventeen and missed one:** "the installer uninstalls a measure of the core". The test tried it
as a step of a pack, where the pack's own record refuses first ("the pack never made it"), so the function's check was
never reached. The test now also tries it with no pack named, where only the function stands in the way. Run again:
eighteen of eighteen.

**Seven earlier scripts of M7 were run again,** because this task replaced the view and two functions and changed the
planner, the builder and the gate:

| Script | Result |
|---|---|
| `T1-pack-plan` | 16 of 16 |
| `T2-installer` | 17 of 17 |
| `T4-remove` (two breaks re-pointed to migration 0045) | 15 of 15 |
| `T4b-upgrade` (two re-pointed) | 12 of 12 |
| `T5-reporting` (eight re-pointed) | 23 of 23 |
| `T5b-measures` (two re-pointed) | 16 of 16 |
| `T5c-fields` (two re-pointed) | 15 of 15 |

## The view gained a join: the questions timed again

`scripts/bench --reports` on the capped database (`evidence/T5e-report-times.json`), 104,900 lines, the median of 20
runs through `tql`. A question that names no line's field pays nothing for the new column: the database leaves the
join out.

| Question | Before (task 5) | Now |
|---|---|---|
| What every money account holds | 105 ms | 95 ms |
| Money in and lines, by day | 59 ms | 60 ms |
| This month, by account | 243 ms | 229 ms |
| As of today, by account and party | 409 ms | 403 ms |
| Lines by unit, rolled up to the root | 184 ms | 177 ms |
| Stock by item, the first 100 | 83 ms | 72 ms |
| One item's moves by day | 12 ms | 10 ms |

## What self-verification found

- **Two of task 5's tests were about to pass for the wrong reason.** They wrap the journal's view to make it slow, or
  to make it write. The wrapper ran as its caller. The view now reads a line's fields, which the service's role may not
  read directly, so the wrapped view failed with "permission denied": the slow question no longer met its time limit,
  and "nothing a report does is kept" would have passed whatever the report's transaction did. The wrapper is the
  owner's view now, as the migration's is, and that test first shows that outside a report the wrapped view does write.
- **Removing a pack ignored values held on lines.** "What uses a field" counted records only. A pack's field on a line
  could be retired while lines held its values, and a pack's measure while the business's own measure read it. Both
  are counted now, and removal says which.
- **A whole zero beside `71.00`.** A sum over a field that found nothing came back as the number 0 and the others as
  text. A field's sum is a decimal and stays text; a count stays a whole number, whatever it counts.
- **A measure whose field is retired would have broken every report.** The model reads every live measure; one that
  reads a field that is gone could not be read. Such a measure is left out of the model, and asking for it is an
  unknown measure. A test retires the field and asks other questions.
- **A break of this task was missed on its first run.** The installer uninstalling a measure of the core was refused by
  the pack's own record before the function's check was asked, so breaking that check failed no test. The test now
  also tries it outside a pack's steps. Eighteen of eighteen on the second run.
- **Sixteen earlier breaks no longer pointed at what runs** (the view and two functions replaced, four lines changed).
  The check named each; they are re-pointed and their scripts run again.

## Not covered

- **A measure over a field of a party or an item.** A base measure reads the line; a record's fields group it.
- **A subject of a pack's own.** A subject is a view, and packs bring no views.
- **Money fields in a second currency.** A field's sum is a number: it does not know its currency.
