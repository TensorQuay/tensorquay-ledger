# Verification report: M5, task 5: the classes of fields, and who may set them

| | |
|---|---|
| Milestone | M5 Dictionary, rules, calculations |
| Task | T5 of `docs/design/m5-dictionary-rules-calculations.md` ("Task 5 in detail"; sections 5.2, 5.3) |
| Cases | DIC-004, DIC-008, ACC-005, ACC-011 ("fields only") |
| Date | 5 December 2026 |
| Verdict | **Verified.** A business's own field has a class: public by default, or internal, personal, cost or bank. A reader gets only the values whose class it holds, and the filter is in the database. A personal value is kept apart, never in an event, read only with the class, and blanked when its party is redacted. A field may name the roles that may set it, and an agent passes only if its person does too. A manager changes fields and no other configuration |

## What was built

- **Migration `0025_field_access.sql`:**
  - **Classes:**
    - the default class is `public`, and task 4's fields become public;
    - the class `bank` is added.
  - **Personal values:**
    - `kernel.record_custom_personal`, with a guard: only a redaction blanks it;
    - a trigger on `kernel.party` that blanks those values when the party is redacted;
    - a trigger that refuses a personal value in `kernel.record_custom`, whoever writes it.
  - **The views:** the service role can no longer read the three custom tables. It reads
    `kernel.record_custom_seen`, `kernel.line_custom_seen` and `kernel.record_custom_personal_seen`, filtered by
    `kernel.custom_seen` and `foundation.holds_class`.
  - **Functions:**
    - `kernel.define_field` and `kernel.change_field` wrap task 4's functions and set the class and `editable_by` (task
      4's functions are unchanged);
    - `kernel.set_custom_personal`;
    - `control.may_set_field`.
  - **"Fields only":** the manager's permissions on the five `field.*` commands, for every business now and at its
    birth.
- **The gate:**
  - **Before anything is written,** in the command's transaction: the `editable_by` check, for the actor and, for an
    agent, its person.
  - **On write:** a party's personal values are split from the others. The event names the personal fields given and
    keeps none of their values.
  - **Reads:** `record.get` and `document.get` read through the views in the reader's session, and log a personal
    read.
  - **`field.add` and `field.update`** take `field_class` and `editable_by`.
- **`ledger-control`:** `group:*` gives `bank` with the other classes.

## What it must do

| Case | Test | Result |
|---|---|---|
| DIC-004: a personal value is not in the event (which names the field), not in `record_custom`; read with `personal` and logged; not read without; blanked by redaction | `dic_004_a_personal_value_is_kept_apart_and_never_in_the_event` | Passed |
| A personal value is refused by the table of the others, whoever writes it | `a_personal_value_is_refused_by_the_table_of_the_others_whoever_writes_it` | Passed (written after the code: see below) |
| `personal` is for parties; `editable_by` names roles that exist | `personal_is_for_parties_and_editable_by_names_roles_that_exist` | Passed |
| ACC-005: `cost_note` is not in staff's reply; a public field is; the manager, the accountant and the owner see the cost | `acc_005_a_cost_field_is_not_in_the_reply_of_one_without_the_class` | Passed |
| The class `bank`: hidden from a manager, seen by the owner | `a_bank_field_is_hidden_from_a_manager_and_seen_by_the_owner` | Passed |
| The views give only the classes the session holds, for records and lines | `the_views_give_only_the_classes_the_session_holds` | Passed |
| The service role cannot read the three custom tables | `the_service_role_cannot_read_the_custom_tables` | Passed |
| DIC-008: staff sets a field only a manager may: exit 5, naming the field and the role; without it, staff adds the customer; the manager and the owner set it | `dic_008_a_field_only_a_manager_may_set_is_refused_to_staff` | Passed |
| An agent sets a field only if its person may too | `an_agent_sets_a_field_only_if_its_person_may_too` | Passed |
| ACC-011 "fields only": the manager adds and renames a field; a unit, a dimension and a role are refused; staff cannot add a field | `acc_011_a_manager_changes_fields_and_no_other_configuration` | Passed |
| ACC-001's table through `tql`, with the new column "change fields": owner and manager 0, every other starter role 5 | `acc_001_the_can_and_cannot_table_of_the_starter_roles_through_tql` | Passed |

## Run it again

```
scripts/capped cargo test -p ledger-gate --test field_classes
scripts/capped cargo test -p ledgerd --test access_table
timeout 3500 verification/M5/T5-classes-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T5-classes.red.log` | Before the code: 9 of 9 fail |
| `evidence/T5-classes.green.log` | After: 10 passed (one added after the code, see below), and the access table |
| `evidence/T5-classes-mutations.log` | Thirteen breaks, thirteen caught |
| `evidence/T5-rerun-T4-dictionary.log` | Task 4's breaks run again after one was re-pointed: 16 caught |
| `evidence/T5-rerun-M3-T7-classes.log` | M3 task 7's breaks run again after one was re-pointed: 8 caught |

## The tests were tested

Thirteen breaks in `T5-classes-mutations.sh`, each caught by the tests of task 5 or the access table through `tql`
(`evidence/T5-classes-mutations.log`):
- **Personal values:**
  - written into the event;
  - sent with the others;
  - taken by the table of the others;
  - shown by the personal view without the class;
  - left behind by a redaction.
- **The class filter:**
  - the views give every class;
  - the owner's "every class" leaves out `bank`;
  - a new field is `internal` unless it says otherwise.
- **Who may set a field:**
  - `editable_by` not checked;
  - an agent passing on its own role alone;
  - every group not letting the owner set a field.
- **The configuration:**
  - the manager given no field permissions;
  - an item's field allowed to be personal.

## What self-verification found

- **Task 4's default class hid every field from all but the owner.** Task 4 stored `internal` by default and gave no
  choice. Only `group:*` holds `internal`, so a manager or staff would have seen none of a business's fields. The
  default is now `public`, and task 4's fields became public, as no business had chosen otherwise.
- **A guard that nothing could reach.** The trigger that keeps personal values out of `record_custom` is never met
  while the gate sends them apart, so a break of it would go unnoticed. A test writes straight at the table, past the
  gate. It was written after the code, because the need was seen while writing the breaks.
- **One test's key was used twice.** The bank test's update used the key `u1`, which the set-up had already used for
  a unit, so the first green run met a conflict. The key was renamed.
- **Two breaks of earlier tasks named lines this task changed,** and the anchor check (BLD-012) refused the first
  commit for them. Each was re-pointed to the line as it is now, doing the same harm, and its script was run again:
  - task 4's "a renamed field's values are read by the name it was added with": the record read now goes through the
    views. Task 4's script caught 16 of 16;
  - M3 task 7's "group:* holds no class": the line now gives `bank` too. M3 task 7's script caught 8 of 8.
- **Task 4's functions stay as they are.** The class and the roles are set by wrappers (`define_field`,
  `change_field`), and the trigger keeps personal values out of `record_custom`. No break of task 4 had to move.

## Not covered

- **RUL-012** reads a changed field's class in an expression rule: task 6.
- **Calculations** read only the fields they declare: task 8.
- **A document's own header fields,** and personal values on lines: not in M5.
