# Verification report: M8, T8b-2: a variant's attributes as fields of the dictionary

| | |
|---|---|
| Milestone | M8 |
| Task | T8b-2: variant attributes as dictionary fields (design `docs/design/m8-shop-track.md`, section 8.1: "On a variant: `size` and `colour`, as variant attributes") |
| Cases | FSH-005: the pack installed, a season put on a variant, refused (exit 4) by the pack's field definition |
| Date | 18 December 2026 |
| Base | `d41c9fd` (T8b-1 merged) |
| Verdict | **Pass**: every promise kept, 17 of 17 breaks caught, the earlier breaks moved to 0058 caught again, the whole check passed |

## What it is

A variant's attributes were free JSON (`kernel.item_variant.attributes`, 0005): `{"size": "38"}`, checked by nothing
but their shape. The fashion pack declares `size` and `colour` on a variant and `season` on an item, and a season put on
a variant must be refused by that definition (FSH-005). Now a variant's attribute is a field of the one dictionary,
`field.add` with `record_type` `variant`, and the database checks every variant written against it. The values stay
where they were, by name: nothing that reads attributes changes.

## What was changed

- **Migration 0058:**
  - `foundation.field_def` takes the record type `variant`; `kernel.add_field` (0024's) too, and nothing else of it
    changes. A variant field has a slot, as every field of the business has (the table's check); no value is kept
    under it.
  - `kernel.field_def_kept`, a trigger on `foundation.field_def`, before insert or update, so that every command that
    writes a field is held by it (`field.add`, `field.rename`, `field.retire`, `field.restore`, `field.update`, and a
    field's access and time, which update the row after `field.add`):
    - an item field and a variant field never share a live name: added, renamed or restored, either way round
      (refused, exit 2, as a name taken is);
    - a variant field is a text or a choice, never required, with no default, of class public or internal (its values
      are read with the variant by whoever reads items, so a `cost` or `personal` class would promise what it can't
      keep) (exit 4);
    - it keeps its name, by which its values are kept (exit 4); its type stays while a variant holds a value
      (`field.type-in-use`, exit 2);
    - it is not added while variants already hold values under its name that it would not take: refused
      (`field.values-held`, exit 2), naming how many variants and up to three of the values.
  - `kernel.variant_attributes_checked`, a trigger on `kernel.item_variant`, before insert or update of `attributes`,
    so that `item.add`, `variant.add` and whatever else writes a variant is held by it: a live variant field's value
    must fit it (`kernel.field_misfit`, as an item's field value); a retired one's takes no new value; an attribute
    named like a live item field of the business's or a pack's is refused, **"season is a field of the item, not of a
    variant"** (FSH-005, exit 4); any other attribute is free, as before. Only item fields are checked against: a
    party's field `size` (a customer's shoe size) does not stop a variant's `size`.
  - `control.pack_object_use` (0057's): a variant field is used by the variants that hold it, "it holds values in 2
    variants". Attributes are never changed, so such a pack stays until those variants are gone, as an item field's
    pack stays while items hold its values.
  - Triggers, not new versions of `update_field`, `rename_field`, `set_field_status`, `set_field_access`,
    `add_variant` or `add_record`: those stay as they are, and so do the breaks of M2 and M5 on them.
- **The gate:** `record_type` takes `variant` in the dictionary's commands and `field.list`; the registry's version is
  `m8.4` (a choice changed).
- **Reference pack** `packs/reference/ref-variants-1.0.toml`: an item's `season` (choice), a variant's `size` (choice)
  and `colour` (text).
- **Docs:** the `fields` row of `docs/PACKS.md`; "As built, task 8b-2" in section 8.1 of the design.
- The report model reads fields of a party, an item or a line only (`ledger-gate/src/reports.rs`), so a variant field
  is no grouping yet: task 8b-3.

## What it must do

| Promise | Test | Result |
|---|---|---|
| A variant field is a text or a choice, listed by `field.list record_type=variant`; whole, decimal, money, date, yes_no refused; required, a default, class cost or personal refused, at add and by a change | `ledger-gate` `variant_fields::a_variant_field_is_text_or_a_choice_and_nothing_more` | Passed |
| FSH-005: with an item field `season`, a season put on a variant is refused, exit 4, by `variant.add` and through `item.add`'s variants, nothing written; before the item field, it is free; a party field's name is no bar | `…::fsh_005_a_season_put_on_a_variant_is_refused` | Passed |
| A declared attribute's value fits: a choice among its values, a text not blank; an undeclared one is free; a retired field's attribute refused, taken again once restored | `…::a_declared_attribute_s_value_is_checked` | Passed |
| An item field and a variant field never share a live name: at add, rename and restore, either way round; a retired one's name is free | `…::a_variant_field_and_an_item_field_never_share_a_live_name` | Passed |
| A variant field keeps its name; its type stays while a variant holds it, and changes while none does | `…::a_variant_field_keeps_its_name_and_its_type_while_held` | Passed |
| Not added over values variants hold that it would not take: how many variants, up to three of the values; a text field over a blank value; a list taking every value held is added | `…::a_variant_field_is_not_added_over_values_it_would_not_take` | Passed |
| The database alone: a variant inserted or updated straight in its table, and a variant field changed straight in the dictionary, are refused the same way | `…::the_database_keeps_the_attributes_checked` | Passed |
| The plan: a pack's variant field is `field.add` with `record_type` variant, named `variant.<name>`; an unknown record type a fault before anything is written; removed by `field.retire`, in reverse | `ledger-services` `pack_plan::a_pack_s_variant_field_is_a_field_of_the_dictionary` | Passed |
| Through `ledgerd pack` and `tql`: the pack installs its three fields; FSH-005 exit 4 and its words; a size outside the list refused; its removal held back, "it holds values in 2 variants", "1 variant" | `ledgerd` `packs::a_pack_s_variant_fields_check_variants_and_hold_back_its_removal` | Passed |
| Everything before as it was | every test of `ledger-gate` and `ledger-services`; `ledgerd`'s `packs` and `migrate`; `ledger-kernel`'s `schema`; the whole check | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo test -p ledger-gate --test variant_fields
scripts/capped cargo test -p ledger-services --test pack_plan
scripts/capped cargo test -p ledgerd --test packs --test migrate
verification/M8/T8b2-variant-fields-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T8b2-gate.red.log` | Before the code (0058 and the gate's change set aside): all 7 fail. Six at their first `field.add`: the gate's `record_type` is "not one of item, party, line"; FSH-005's because `variant.add` takes the season |
| `evidence/T8b2-pack-plan.red.log` | Before the code: the new test fails (`record_type: variant is not one of item, party, line`); the other 16 pass |
| `evidence/T8b2-ledgerd.red.log` | Before the code: `ledgerd pack install` refuses the file, the same words for `variant.size` and `variant.colour` |
| `evidence/T8b2-gate.green.log` | Every test of `ledger-gate`: 390 passed, 0 failed, in 65 test binaries (`variant_fields` 7, `registry_version` included) |
| `evidence/T8b2-pack-plan.green.log` | Every test of `ledger-services`: 84 passed, 0 failed (`pack_plan` 17) |
| `evidence/T8b2-ledgerd.green.log` | `ledgerd`'s `packs` (21) and `migrate` (3, "applied 58 migrations"): 24 passed, 0 failed |
| `evidence/T8b2-schema.green.log` | `ledger-kernel`'s `schema`: 9 passed, 0 failed (version 58) |
| `evidence/T8b2-variant-fields-mutations.red.log` | 17 breaks, 17 caught, 0 missed |
| `evidence/T8b2-rerun-*.red.log` | M5 T4 16 of 16, M7 T4 15 of 15, M7 T5e 18 of 18, M8 T8b-1 11 of 11: all caught |
| `evidence/T8b2-workspace.green.log` | `scripts/check`, the whole check, on `d41c9fd` with this change: 1156 tests passed, 0 failed, in 160 test binaries (1147 in 159 on T8b-1, counted the same way: 9 new), and 68 tool tests; format, clippy, break anchors, secrets, evidence audit; `check: all passed` |

The gate's red was taken twice: the first time, one test changed afterwards (a type change from choice to text needs
an empty list of values, which the gate refuses before the database sees it; the test now changes a text field held by
a variant). The red kept is the second, on the tests as they stand, the code set aside.

## The tests were tested

Seventeen breaks, `verification/M8/T8b2-variant-fields-mutations.sh`, each caught (`evidence/T8b2-variant-fields-mutations.red.log`):

| Break | Tests that fail |
|---|---|
| a variant field takes any data type | 1 |
| a variant field takes required | 1 |
| a variant field takes a default | 1 |
| a variant field takes class cost or personal | 1 |
| an item field and a variant field share a live name | 1 |
| the name is kept apart at add only, not at rename or restore | 1 |
| a variant field is renamed | 1 |
| a variant field's type changes while variants hold it | 1 |
| a variant field is added over values variants hold that it would not take | 1 |
| every value held that it would not take is named, not up to three | 1 |
| a declared attribute's value is not checked | 3 |
| a retired variant field's attribute is taken | 1 |
| an item field's name is taken as a variant's attribute (FSH-005) | 3 |
| a party field's name is refused as a variant's attribute too | 1 |
| a variant written in its table is checked on update only | 4 |
| a variant field held by variants counts as unused at removal | 1 |
| the gate's record_type has no variant | 8 |

**Breaks of earlier tasks moved** (BLD-013: 0058 replaces two functions):
- `kernel.add_field` (0024's): M5 T4's "a retired field's slot is used again" now breaks 0058's line.
- `control.pack_object_use` (0057's): M7 T4's two, M7 T5e's two and T8b-1's "a pack's own business measures hold back
  its removal" now break 0058's lines.

Each of the four scripts runs again on this change: M5 T4 (`T8b2-rerun-M5-T4-dictionary`) 16 caught, M7 T4 (`T8b2-rerun-M7-T4-remove`) 15 caught, M7 T5e (`T8b2-rerun-M7-T5e-field-measures`) 18 caught, M8 T8b-1 (`T8b2-rerun-M8-T8b1-pack-business-measures`) 11 caught; none missed or not run. `scripts/check-break-anchors`: "break anchors: 1747, each found on exactly one line".

## Open

- **Narrowing a variant choice's list** by `field.update` while variants hold a value it drops is not refused, as it
  is not for an item's field either. `field.add` refuses it (Addition B); a change could too, the same way.
- **The gate does not list a variant's declared attributes** in `variant.add`'s description; the attributes stay one
  input of named texts.
- **Grouping by a variant field** (`variant.size`) and by the item's code: task 8b-3. The fashion pack itself: 8b-4.
