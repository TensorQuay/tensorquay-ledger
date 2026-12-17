# Verification report: M5, task 4: the data dictionary

| | |
|---|---|
| Milestone | M5 Dictionary, rules, calculations |
| Task | T4 of `docs/design/m5-dictionary-rules-calculations.md` ("Task 4 in detail"; sections 5.2, 5.3, 7.2, 8.1) |
| Cases | DIC-001, 002, 003, 005, 006, 007, 009, 010, 011 |
| Date | 5 December 2026 |
| Verdict | **Verified.** A business adds fields of its own to items, parties and journal lines. They are inputs of the record commands by name and are checked with the other inputs. They are kept by slot beside each version or line, in tables that are only added to. They read back by the names they have now. A rename touches no value; a retired field keeps its values readable and takes no new one; an old name points to the new one. Core fields stay as they are. `tql describe` and `tql`'s flags show each change at once |

## What was built

- **Migration `0024_dictionary.sql`:**
  - **Tables:**
    - `foundation.field_def` (one live name per record type, slots never reused) and `foundation.field_name`;
    - `foundation.dictionary_epoch`;
    - `kernel.record_custom` and `kernel.line_custom`, both refusing any update or delete, and the second seen as its
      line is.
  - **Core fields** are seeded for every business, now and at its birth.
  - **The functions:**
    - `add_field`, `rename_field`, `retire_field`, `restore_field` and `update_field`, each in the command's event;
    - the guard `check_custom`;
    - `set_custom` and `set_line_custom`;
    - `update_record`.
- **The gate:**
  - **Commands and a read:** five commands `field.*` (group `configuration`) and the read `field.list`.
  - **The record commands:** `item.add`, `item.update`, `party.add`, `party.update` and `journal.post`'s lines take the
    live fields as inputs.
    - Before validation, after permission: old and retired names are named as such, places are checked, and defaults
      are applied.
    - In the command's transaction: values are written by slot after the record's own kernel function.
  - **Reads:** `record.get` and `document.get` give `fields` by name, and `record.get` gives `retired_fields`.
  - **The dictionary:** it is kept per business at its epoch and read again when the epoch moves. `describe`, and the
    registry the service gives `tql`, are the business's own.
- **The registry version** is now `m5.4`.

## What it must do

All in `crates/ledger-gate/tests/dictionary.rs`, through the gate (level 2), and the kernel's guard (level 1).

| Case | Test | Result |
|---|---|---|
| DIC-001: a field added is taken and checked by the next command; `field.list` shows its slot | `dic_001_a_field_added_is_taken_and_checked_by_the_next_command` | Passed |
| DIC-001: describe and the registry show a field at once, and its new name after a rename | `dic_001_describe_shows_a_field_at_once_and_its_old_name_no_more` | Passed |
| DIC-002: renamed, the value reads under the new name; retired, kept and readable, no new value, no default; restored, takes values again | `dic_002_a_renamed_field_keeps_its_values_and_a_retired_one_takes_no_new_value` | Passed |
| DIC-002: a slot is never used again | `dic_002_a_slot_is_never_used_again` | Passed |
| An update keeps the values it does not give, and may give only the business's fields | `dic_002_an_update_keeps_the_values_it_does_not_give` | Passed |
| DIC-003: a core field retired, renamed or retyped: exit 2 (`field.core`); no field takes a core name (`field.name-unique`) | `dic_003_a_core_field_cannot_be_retired_renamed_or_retyped` | Passed |
| A type change while values are stored: exit 2 (`field.type-in-use`) | `a_type_change_is_refused_while_values_are_stored` | Passed |
| DIC-005: a required field missing on add: exit 4, naming it; an update need not give it | `dic_005_a_required_field_is_named_when_missing_on_add_only` | Passed |
| DIC-006: a value outside the allowed ones: exit 4; the default applied; a default that does not fit is refused | `dic_006_a_value_outside_the_allowed_ones_is_refused_and_the_default_applied` | Passed |
| DIC-007: whole, date, decimal places, money, yes or no: exit 4 each, naming the field | `dic_007_each_type_refuses_a_value_that_is_not_of_it` | Passed |
| DIC-009: the old name: exit 4, pointing to the new one | `dic_009_an_old_name_is_refused_pointing_to_the_new_one` | Passed |
| DIC-010: one good line and one bad: exit 4 naming `lines[2]`, nothing written; the good journal's lines read back their fields | `dic_010_a_bad_line_is_named_and_nothing_is_written` | Passed |
| DIC-011: an agent that may only propose configuration: `field.add` held, exit 3 | `dic_011_an_agent_that_may_only_propose_has_its_field_held` | Passed |
| The kernel's guard: a version another event made, an unknown slot, a retired field, a value outside the choice, a wrong type, a date that is no day | `the_kernel_refuses_a_slot_or_value_the_dictionary_does_not_allow` | Passed |
| Custom values are never changed once written | `custom_values_are_never_changed_once_written` | Passed |

## Run it again

```
scripts/capped cargo test -p ledger-gate --test dictionary
timeout 3000 verification/M5/T4-dictionary-mutations.sh
verification/M5/T4-proof.sh        # with the dev database up and a build
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T4-dictionary.red.log` | Before the code: 15 of 15 fail |
| `evidence/T4-dictionary.green.log` | After: 15 passed |
| `evidence/T4-dictionary-mutations.log` | Sixteen breaks, sixteen caught |
| `evidence/T4-proof.green.log` | The proof end to end through `tql` and the real service |
| `evidence/T4-rerun-M1-T5-gate.log` | M1 task 5's breaks run again after one was re-pointed: 11 caught (run 1, with a stale break, kept beside it) |

## The tests were tested

Sixteen breaks in `T4-dictionary-mutations.sh`, each caught (`evidence/T4-dictionary-mutations.log`):
- **The gate:**
  - an old name accepted;
  - a retired field's name not named as retired;
  - the default not applied;
  - a required field asked for on update too;
  - a renamed field's values read by the name it was added with;
  - a line's fault not naming its line;
  - the dictionary kept after it changed;
  - the registry `tql` reads leaving the fields out.
- **The kernel:**
  - a core field retired, renamed or changed;
  - a retired field's slot used again;
  - a slot no field has taken;
  - a value taken for a retired field;
  - a value taken that does not fit its field;
  - an update losing the values it does not give;
  - a version another event made taking values;
  - a field's type changed while values are stored.

## What self-verification found

- **An update that gives only the business's fields was refused.** `kernel.add_version` refuses an update with
  neither a name nor a unit, and the first green run met that. `kernel.update_record` now gives `add_version` the
  record's name as it stands when only fields are given. `add_version` itself is unchanged, so no break of M1 to M4
  had to move (task 1c's lesson). An update that gives nothing at all is still refused, as before.
- **Four deliberate lists had to learn of the new migration,** and the full test run named each:
  - the functions the service role may call (nine more);
  - the schema's versions (24);
  - `ledgerd migrate`'s words and its count of tables (30);
  - the commands the service's registry lists.

  The registry's version moves to `m5.4`.
- **The screening of old and retired names was first placed before the permission check.** That would have told a
  caller with no permission which names a field once had. It was moved after the permission check, as every look at
  inputs is, before the first test run.
- **The kernel guard's test set the wrong session setting** (`ledger.business` for `ledger.business_id`), so as first
  written it failed for the wrong reason. Fixed, and two date cases were added to it.
- **Two new lines of the gate repeated an M4 break's text.** `None => None,` is the anchor of M4 task 8's break "the
  cursor is not read", and the anchor check (BLD-012) refused the commit while the text was on three lines. The two
  new lines were rewritten with `if let`, which does the same, and the tests were captured green again.
- **An M1 break was re-pointed, and running its script again found an older stale break.**
  - **Why it moved:** M1 task 5's break "the inputs are not checked" names the gate's call of `validate`. That call now
    checks the inputs with the defaults applied (`&given`), so the break was re-pointed to it, doing the same harm.
  - **What the re-run found:** M1 task 5's break script was run again, as task 1c taught. The re-pointed break was
    caught, but its run 1 (`evidence/T4-rerun-M1-T5-gate.run1.log`) showed "a repeated key is not looked up" as
    missed.
  - **Why it was missed:** the break's stand-in for the stored request still had the three parts of M1. The stored
    request has had six since M4 and decision 0009, so the broken code did not build. That script counts a build that
    fails as no test failing. The break was never wrongly counted as caught, but it tested nothing.
  - **The fix:** its text now has the six-part type. Run 2 (`evidence/T4-rerun-M1-T5-gate.log`) caught 11 of 11.
- **One check is held twice and tested once.** A decimal with more places than its field keeps is refused by the gate
  and again by the kernel, in the same words. A break of the gate's check alone would leave the kernel's in force, so
  it is not in the break list.

## Not covered (task 5)

- **Task 5:**
  - personal values (`custom_personal`) and the class filter for reads;
  - `editable_by`, stored now but not enforced;
  - the class `bank`.
- **Later:** a document's own header fields (M8's trade documents).
