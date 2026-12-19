# Verification report: M8, T3: the installer's five new sections

| | |
|---|---|
| Milestone | M8 |
| Task | T3: the installer's five new sections (design `docs/design/m8-shop-track.md`, section 20, with its answers in 20.6) |
| Cases | SGP-010, T3's part: an upgrade that adds a rate row changes a tax code's rate from its date only. Section 20.3's nineteen tests, and four the review asked for |
| Date | 19 December 2026 |
| Base | `703788e` (main, section 20 merged) |
| Verdict | **Done.** Every promise of section 20 and every answer of 20.6 has a test that passes; red first for the nineteen of 20.3, and red against its break for the test the series asked for; 25 T3 breaks caught in one run, and the four older scripts whose anchors moved all caught again; the whole check passes |

## What it is

A pack could name accounts, fields, measures, reports, rate tables and rules, but not the things a shop's documents
need. This task adds five sections to a manifest, each an installer command run as a step of its pack, each with a
retiring command for removal and upgrade:

- `numbering`: a document type, whole (its prefix, the status it starts in, its moves);
- `link_kinds`: which links between document types the business allows;
- `tax_codes`: a tax code whose rate is read from a rate table on a document's date;
- `templates`: a document template as data, drawn by one generic layout;
- `settings`: a business's settings, with their history, set from a date where the setting says so.

It also gives `account.add` task 2b's flag (`values_stock`, `cost_account`), which no command could set until now.

## What was changed

- **Migration 0061** (`0061_installer_sections.sql`):
  - `kernel.numbering.first_status`; `kernel.tax_code`; `control.template`; `control.setting_def`;
    `control.setting_value` (append-only: a trigger refuses update and delete); `control.setting_epoch`. Row
    security lets the service read each table for its own business only.
  - `kernel.define_doc_type`: refuses the core's type (`doctype.core`); an upgrade changes the prefix and the first
    status and never `next_no`; a move no longer named goes, refused while a document is in its from status.
  - `kernel.define_link_kind`, `kernel.define_tax_code`, `control.define_template`, `control.define_setting` (a
    changed shape refused while a value is set).
  - Each kind's retiring function refuses while the object is used: a type with documents (`doctype.in-use`), a
    link kind with links, a tax code on a line (`taxcode.in-use`), a setting the business has set (`setting.in-use`).
  - `kernel.tax_rate_on(code, date)`: a code's rate from its table on a date (`control.find_rate_row`, 0028).
  - `control.set_setting`: the value checked against the shape (an account of that kind, a location, one of the
    choices, a flag, a date, an amount); a setting that changes from a date needs `valid_from`, never before
    today in the business's time zone (`setting.backdated`). `control.setting_on(code, date)`: the latest value
    from that day or before, or the default.
  - The settings epoch: `setting.define`, `setting.retire` and `setting.set` each raise it.
  - The managers get `group:settings` (a trigger on a new business, and a backfill); the owner has `group:*`.
  - `control.pack_object_use` (0058's, unchanged) with the five new kinds, so the plan refuses a removal in words.
  - `kernel.add_account`: `kernel.add_record` and then, with `values_stock`, task 2b's flag and cost account.
- **`ledger-control::templates`**: the names a template may use (section 7.5's lists), a condition's facts and its
  check, `choose` (the first whose condition holds; one that can't be evaluated is an error, never passed over), and
  the text layout.
- **Gate:**
  - `handlers/sections.rs`: `doctype.define/.retire`, `linkkind.define/.retire`, `taxcode.define/.retire`,
    `template.define/.retire` (the names and the condition checked in words first), `setting.define/.retire`, all
    in `INSTALLER_ONLY`; `setting.set` (group `settings`); the reads `setting.get` and `setting.list` (with the
    epoch).
  - `document.render` takes `format` (`pdf`, `text`). For a type with templates it chooses one; none holding is
    refused, `template.none`, naming the type. As text, the answer is the document drawn by it.
  - `account.add` takes `values_stock` and `cost_account`, refused in words on anything but a money account.
  - `CORE_SECTIONS` has the five sections after `rules`; `CORE_DOC_TYPES`, `RESERVED_SETTING_PREFIX`,
    `SETUP_ANSWERS` and `setting_refused`. `REGISTRY_VERSION` is `m8.5`.
- **Services:**
  - `exports/printed.rs`: the generic page, the document's text set on A4 with M7's geometry.
  - The plan: a template's unknown name, a setting named `business.*`, and a setting that repeats a set-up answer
    are refused at the plan, naming the entry. An upgrade changes a type, a tax code, a template or a setting in
    place, and drops any of the five kinds by its retiring command.
- `packs/reference/ref-sections-1.0.toml`: all five sections in one pack.
- `docs/PACKS.md`: the five sections, what a template may name, the settings' rules, and the upgrade and removal
  rules. Section 20.2.3's example shows the flattened tax-code inputs.

## What it must do

| Test | Where | Promise |
|---|---|---|
| `numbering_section_installs_a_type` | gate `pack_sections` | the type, its moves; its first document is `GR-000001` |
| `numbering_upgrade_keeps_the_counter` | gate | an upgrade to `RCV-`: the next is `RCV-000004`; the first three read back as they were |
| `numbering_removal_refused_while_used` | gate | refused, naming the type and how many |
| `a_pack_cannot_define_a_core_type` | gate | `doctype.core` |
| `link_kind_section_allows_the_link` | gate | `link_documents` refused before, made after |
| `tax_code_rate_on_a_date` | gate | `SR`: 8 on 31 Dec 2023, 9 on 1 Jan 2024 |
| `sgp_010_upgrade_adds_a_rate_row` | gate | a row from 1 Jul 2027: 9 on 30 Jun, 10 from 1 Jul |
| `tax_code_removal_refused_while_used` | gate | refused, naming the code |
| `template_first_whose_condition_holds` | gate | S$999.99 simplified, S$1,000.01 full |
| `document_render_by_template` | gate | the text: title, header, columns, totals, text, in the template's order |
| `template_none_holds` | gate | `template.none`, naming the type |
| `setting_shape_checked` | gate | an account of the wrong kind, a choice not listed: refused, naming the value |
| `setting_from_a_date_never_backwards` | gate | a past `valid_from` refused; none refused; tomorrow kept; the value on each date |
| `a_setting_from_a_date_needs_its_date` | gate | no `valid_from`: refused, naming the setting and `valid_from`; the value on each date unchanged |
| `setting_upgrade_keeps_the_business_value` | gate | the default changed by an upgrade; the business's value stays |
| `setting_removal_refused_while_set` | gate | refused, naming the setting |
| `account_add_values_stock` | gate | the flag and cost account set; on a quantity account refused, saying money |
| `setting_list_and_its_epoch` | gate | the list with values; the epoch moved by an install, by `setting.set`, by a define |
| `a_manager_sets_a_setting_and_staff_cannot` | gate | a manager's `setting.set` done; staff's `Forbidden` |
| `sections_in_plan_order` | services `pack_plan_sections` | the five commands; each after what it names |
| `template_names_only_known_fields` | services | `cost` refused at the plan, naming it |
| `a_pack_cannot_define_a_business_setting` | services | `business.vat` refused at the plan |
| `a_pack_cannot_repeat_a_setup_answer` | services | `stock.currency` and `timezone` refused, naming currency and time zone |
| `a_templated_document_prints_its_title_and_columns` | services `printed` (unit) | the PDF reads back: title, header, column heads, row, total, text, foot |
| `a_pack_s_sections_hold_back_its_removal_while_used` | ledgerd `packs` | `ledgerd pack remove` refused, exit 4: the type with 1 document, `SR` on 1 line |

## Run it again

```
scripts/verify M8 T3-gate green -- scripts/capped cargo test -p ledger-gate --test pack_sections --no-fail-fast
scripts/verify M8 T3-plan green -- scripts/capped cargo test -p ledger-services --test pack_plan_sections --no-fail-fast
scripts/verify M8 T3-printed green -- scripts/capped cargo test -p ledger-services --lib --no-fail-fast -- printed
scripts/verify M8 T3-removal green -- scripts/capped cargo test -p ledgerd --test packs --no-fail-fast -- a_pack_s_sections
verification/M8/T3-sections-mutations.sh
scripts/check
```

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red, gate | `evidence/T3-gate.red.log` | before any code: 16 of 16 fail, each on a command that did not exist (`doctype.define`, `setting.define`, `taxcode.define`) or `account.add`'s "cost_account: not an input" |
| Red, plan | `evidence/T3-plan.red.log` | 4 of 4 fail: "there is no section of that name" for each of the five |
| Green, gate | `evidence/T3-gate.green.log` | 19 of 19 |
| Green, plan | `evidence/T3-plan.green.log` | 4 of 4 |
| Green, the page | `evidence/T3-printed.green.log` | 1 of 1 |
| Green, removal | `evidence/T3-removal.green.log` | 1 of 1 |
| The whole check | `evidence/T3-workspace.green.log` | `scripts/check`: all passed; 1257 tests, lint, format, the modules alone, the tool tests (68), break anchors (1834), the evidence audit |

**`a_setting_from_a_date_needs_its_date` is red against the break it was written for** (`evidence/T3-needs-date.red.log`:
under it, the reply is the database's "could not be read or written", not a refusal naming the setting), and green on
the code (in `T3-gate.green`).

**The four tests the review asked for were written after the code** (it was green when they were asked for), and
so was the settings epoch, the same evening. They have no red capture. Each has a break in the series instead, so
each is shown to catch the fault it is about (below). One of them found a bug on its first run (Found on the way 1).

**The tests changed after the red run.** The code didn't exist yet; each change fixed how a test set things up, not
what it checks:

1. The document helper writes its line in the same event: the kernel refuses a document with a total and no lines
   (`document_has_lines`). The two tests that inserted lines by hand use it now.
2. The link test makes the return and its link in one event: a link starts at a document of the current event
   (`document.link-in-own-event`).
3. A tax code's rate is three inputs, `rate_table`, `rate_keys`, `rate_value`: a nested `rate = {table, keys}` fits
   no input kind of the registry, and the plan's references read a top-level input. 20.2.3's example is changed to
   match.
4. A type with no moves leaves `moves` out: a `Records` input takes at least one record.
5. The upgrade tests finish 1.0 (`pack.finish`) before they begin 1.1, as an upgrade must.

## The tests were tested

**T3's own breaks** (`T3-sections-mutations.sh`, `evidence/T3-sections-mutations.red.log`): **25 of 25 caught** in one
run, after the test for the one the first run missed (Found on the way 7). The tests pass again on the restored code.

| Break | Caught by |
|---|---|
| the counter reset by an upgrade | `numbering_upgrade_keeps_the_counter` |
| a document's number worked out again from the current prefix | `numbering_upgrade_keeps_the_counter` |
| the core's type definable by a pack | `a_pack_cannot_define_a_core_type` |
| a type retired while it has documents | `numbering_removal_refused_while_used` |
| a link kind written the wrong way round | `link_kind_section_allows_the_link` |
| a tax code's rate read on one day, not the document's | `sgp_010_upgrade_adds_a_rate_row`, `tax_code_rate_on_a_date` |
| a tax code retired while a line carries it | `tax_code_removal_refused_while_used` |
| the first template drawn whether its condition holds or not | `template_first_whose_condition_holds`, `template_none_holds` |
| a template's unknown name let through at the plan | `template_names_only_known_fields` |
| amounts drawn in minor units | `document_render_by_template`, `a_templated_document_prints_its_title_and_columns` |
| a setting's account shape not checked | `setting_shape_checked` |
| a setting's choice not checked | `setting_shape_checked` |
| a setting set backwards | `setting_from_a_date_never_backwards` |
| a setting from a date taken without its date | `a_setting_from_a_date_needs_its_date` |
| the default read over the business's own value | `setting_from_a_date_never_backwards`, `setting_upgrade_keeps_the_business_value` |
| a setting retired while the business has set it | `setting_removal_refused_while_set` |
| setting.set leaves the settings epoch where it was | `setting_list_and_its_epoch` |
| an install leaves the settings epoch where it was | `setting_list_and_its_epoch` |
| the group settings given to staff, not the managers | `a_manager_sets_a_setting_and_staff_cannot` |
| the prefix business. let through | `a_pack_cannot_define_a_business_setting` |
| a set-up answer repeated under a module's name | `a_pack_cannot_repeat_a_setup_answer` |
| a document type with documents counts as unused at removal | `a_pack_s_sections_hold_back_its_removal_while_used` |
| a tax code on a line counts as unused at removal | `a_pack_s_sections_hold_back_its_removal_while_used` |
| the page leaves out all but the title | `a_templated_document_prints_its_title_and_columns` |
| account.add's flag not set | `account_add_values_stock` |

**The older scripts whose anchors moved to 0061**, each run again (own build-lock call):

| Script | Evidence | Caught |
|---|---|---|
| M7 T4-remove | `evidence/T3-rerun-M7-T4-remove.red.log` | 15 of 15 |
| M7 T5e-field-measures | `evidence/T3-rerun-M7-T5e-field-measures.red.log` | 18 of 18 |
| M8 T8b-1 pack business measures | `evidence/T3-rerun-M8-T8b1-pack-business-measures.red.log` | 11 of 11 |
| M8 T8b-2 variant fields | `evidence/T3-rerun-M8-T8b2-variant-fields.red.log` | 17 of 17 |

Break anchors: 1834, each found on exactly one line.

## Found on the way

1. **`pack_object_use`'s link-kind count named a table `f`, which is the function's own field variable.** PL/pgSQL
   read `f.doc_type` as the variable's field and every removal check failed ("record f has no field doc_type").
   Found by `a_pack_s_sections_hold_back_its_removal_while_used` on its first run; the aliases are `fd` and `td`.
2. **`#variable_conflict use_variable` turns `on conflict (business_id, code)` into the variable.** Each upsert names
   its constraint (`on conflict on constraint ..._pkey`).
3. **In an SQL function a column wins over a parameter of the same name:** `setting_on`'s `s.code = code` matched
   every setting. It says `setting_on.code`.
4. **`foundation.current_business()` is not granted to the service:** the setting reads use the session's
   `ledger.business_id`.
5. **`document.render`'s answer is finished in `ledger-services`,** which the gate's tests can't reach. The template
   is chosen and the text drawn at the gate (through `ledger-control`), and services draws the page from that text.
   Section 20.2.4 placed the rendering in `ledger-services::exports::document`; the page is there, the text is not.
6. **Older breaks that 0061 moved:** seven anchored `pack_object_use` in 0058, which 0061 replaces. Their scripts
   (M7 T4-remove, M7 T5e, M8 T8b-1, M8 T8b-2) point at 0061 now and say why; each was run again (below). The
   `plan.rs` lines M7's breaks anchor are kept exactly, and the new kinds have arms of their own. My query's
   business day was written as `to_char(...)` so the voucher's break keeps its one line.

7. **A break the series missed:** "a setting from a date taken without its date". `setting_from_a_date_never_backwards`
   asked only that a `setting.set` with no `valid_from` gave some error, and under the break the database's
   not-null refusal gave one. The new test `a_setting_from_a_date_needs_its_date` asks for the refusal in words,
   naming the setting and `valid_from`, and the value unchanged on each date. Red against the break, green on the
   code; the series was then run again in full, so the evidence is one run with every break caught.

## Open

1. **A document's first status:** `kernel.numbering.first_status` holds it, but `kernel.make_document` doesn't read
   it yet; T5's `record_*` functions will; it is on the follow-up list.
2. **The check of a line's tax code against the business's codes is T5a's** (answer 5; section 12's T5a row and the
   follow-ups).
3. **A template's `business_gst_no`, `customer` and `customer_uen` have no source yet:** they're left out of the
   header when empty, until T5b and the customers module give them.
4. **The registry version in sections 17 and 18 of the design** is `m8.4`, as an example from T2c's time; the
   constant is `m8.5` now.
