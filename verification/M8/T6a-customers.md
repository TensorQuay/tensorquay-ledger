# M8 verification report for T6a customers

| | |
|---|---|
| Scope | [Issue #23](https://github.com/TensorQuay/tensorquay-ledger/issues/23), [section 19](../../docs/design/m8-shop-track.md#19-task-6-in-detail-customers) and decision 0018 |
| Cases | CUS-001 to CUS-008, CUS-010 and DEP-003. CUS-009 belongs to T6b. |
| Date | 19–20 December 2026 UTC |
| Base | `d193611` (task 5b), including sales (`7531699`), the job-order test correction (`049e3e8`), [task 3](https://github.com/TensorQuay/tensorquay-ledger/pull/25), [redaction and merge chains](https://github.com/TensorQuay/tensorquay-ledger/pull/26) and [stock](https://github.com/TensorQuay/tensorquay-ledger/pull/27). Earlier evidence also covers `703788e`, `5ded4da`, `1c9845e`, `b504c9c` and `fcc26de`. |
| Environment | Debian 13 on Linux x86-64, Rust and Cargo 1.100.0, PostgreSQL 18.7 |
| Verdict | **Verified** for the customer cases in scope. 40 service tests and two pack tests passed before and after all 18 breaks were caught. The shop exercise verified the audit chain and three closing events. |

## What was built

The [customers module](../../crates/ledger-mod-customers/src/lib.rs) adds consent, notes, planned contacts,
the customer read, and the pack and import definitions. Its [second migration](../../crates/ledger-mod-customers/migrations/0002_customers.sql)
protects history, handles merges and erasure, and closes tasks in the command's event. The [domain pack](../../packs/domain/customers-1.0.toml)
defines five channels, two reasons and `customers.registry_valid_days` without a default. The process cache
uses the business, installed pack versions, settings epoch and local day. Each command reads current consent
in its own transaction.

The [maintainer’s answers](https://github.com/TensorQuay/tensorquay-ledger/issues/23#issuecomment-7877838810)
settle the [five questions](https://github.com/TensorQuay/tensorquay-ledger/issues/23#issuecomment-7877724692).
A withdrawal takes precedence over a registry check, and a future statement cannot override it.
Registry checks must cover the planning day and appointment. Completion checks again. A trigger on
`control.task` reserves contact task closure for the module and checks the matching closing event.

## What it must do

[The service cases](../../crates/ledgerd/tests/customers.rs) start fresh shops, install the real customers pack,
send requests over HTTP to `ledgerd` and inspect the database as the owner. The [installer cases](../../crates/ledgerd/tests/customer_pack.rs)
also exercise gate permissions. The table reports the results with the merged kernel fix.

| Promise | Test | Result |
|---|---|---|
| CUS-001 adds a customer with SMS consent and opens a contact task due 2 March | `cus_001_consent_then_a_contact` | Passed |
| CUS-002 rechecks consent, stops the contact, closes its task and flags the withdrawal date | `cus_002_withdrawn_before_done` | Passed |
| CUS-003 refuses SMS when only email has consent and names the missing consent | `cus_003_wrong_channel` | Passed |
| CUS-004 keeps the service reason and needs no marketing consent | `cus_004_service_needs_no_consent` | Passed |
| CUS-005 previews a warning per missing evidence column, then imports unknown consent | `cus_005_import_with_no_evidence_column` | Passed |
| Import preserves dated evidence, warns on blank evidence and applies one command per row | `import_with_evidence_column` | Passed |
| CUS-006 keeps all three changes in order and refuses edits and deletes | `cus_006_three_changes_three_rows` | Passed |
| An older form entered later cannot undo a withdrawal | `consent_entered_late_takes_its_place` | Passed |
| Event order breaks ties at the same instant | `consent_at_the_same_instant_uses_event_order` | Passed |
| CUS-007 gives withdrawal priority in either date order and links to the original row | `cus_007_merge_with_a_withdrawal` | Passed |
| Given beats unknown, only changed consent produces a merge row and evidence stays on the original | `merge_given_and_unknown` | Passed |
| A chain reaches its final survivor for reads, writes and completion of an earlier plan | `merge_chain` | Passed |
| CUS-008 blanks personal text, preserves consent facts and stops the contact without another task | `cus_008_redaction` | Passed |
| The database owner cannot edit or delete a note, even after the redaction exception blanks it | `append_only_except_redaction` | Passed |
| CUS-010 applies a refusal rule to the agent and then assigns its task to that agent | `cus_010_the_agent_plans_a_contact` | Passed |
| A phone check needs a configured lifetime, works at 10 days with 21 configured, fails at 21 and 22 and fails on email | `registry_checked_instead_of_consent` | Passed |
| A marketing contact can finish after a valid registry check. A later withdrawal stops the next contact with a flag | `registry_checked_contact_can_finish_and_a_later_withdrawal_stops_it` | Passed |
| A withdrawal blocks a registry check even with the setting unset. Unknown consent allows a current check | `withdrawn_beats_a_registry_check` | Passed |
| A check must be current both today and on the due date. Expiry identifies the last valid date | `registry_check_must_last_until_due_on` | Passed |
| A scheduled change in the lifetime applies on the appointment date | `registry_check_uses_the_setting_effective_on_due_on` | Passed |
| Expiry at completion stops the contact, closes its task in that event and opens a single dated flag | `registry_check_expired_before_done` | Passed |
| Redaction reaches the original note, evidence and contact through two merges | `redaction_reaches_merged_duplicates` | Passed |
| Only the module may close the contact task. A person can still close its follow-up flag | `contact_task_closed_only_by_its_commands` | Passed |
| A future consent statement names the timestamp in a refusal and leaves the previous withdrawal intact | `consent_at_in_the_future_refused` | Passed |
| A preview identifies the future-dated statement on row 2 and accepts the valid row | `future_consent_is_refused_on_its_import_row` | Passed |
| A completed contact refuses either second closure and names its status | `contact_closed_once` | Passed |
| A duplicate cannot accept consent and the refusal names its survivor | `a_merged_party_is_named_by_its_survivor` | Passed |
| Restricted reads show that notes and evidence exist without exposing text. Personal reads are logged | `notes_are_personal` | Passed |
| DEP-003 keeps merge and redaction working without the customers schema | `without_the_module` | Passed with sales and stock |
| Consent alone keeps the pack installed. Notes and contacts also appear in the refusal | `pack_held_while_data` | Passed |
| A cancellation closes the task in the same event. Direct changes to other fields fail | `contact_cancel_and_guard` | Passed |
| Invalid initial consent rolls back the party. Invalid inputs and redacted parties are refused | `invalid_consent_rolls_back_the_party` | Passed |
| The pack supplies the five channels and service flags. Tables have row security and protect personal columns | `the_pack_defines_channels_reasons_and_protected_tables` | Passed |
| Version 2 registers the six commands and one read in the customers group | `version_two_registers_the_customer_commands_and_read` | Passed |
| The module supplies both installer sections, the contact task kind and its import keyed by code | `the_pack_sections_and_import_kind_belong_to_customers` | Passed |
| The module migration list and recorded versions include customers 0002 after 0001 | `migrate_applies_the_modules_after_the_core` | Passed |
| HTTP and the command line serve the new version | `the_registry_is_served`, `describe_status_commands_and_pages_through_the_real_service` | Passed |
| Every command and read reaches the tool list and the command line | `every_command_and_read_is_a_tool_made_from_the_business_as_it_stands`, `cli_010_every_command_and_read_of_the_registry_is_reached_through_tql` | Passed |
| A withdrawal recorded by another service stops a contact in the first service | `another_service_can_withdraw_consent_before_completion` | Passed |
| A service sees a previously unset registry lifetime after another process sets it | `another_service_can_set_the_registry_lifetime` | Passed |
| The service role cannot see rows belonging to a different business in any of the five tables | `customer_rows_are_visible_only_to_their_business` | Passed |
| Customer creation preserves earlier roles and keeps personal fields out of the event | `customer_add_keeps_party_fields_and_existing_roles` | Passed |
| A fixed value cannot supply every row's evidence. Without a date column the upload time is used | `import_evidence_must_come_from_the_row` | Passed |
| The installer can preview its definitions before installation. Other callers cannot write them | `only_the_installer_can_preview_its_own_sections_before_pack_begin` | Passed |
| The pack can be previewed, installed twice and removed before use | `the_customers_pack_can_be_previewed_installed_and_removed_before_use` | Passed |
| A running service sees new channels and reasons after an upgrade in another process | `pack_upgrade_refreshes_the_running_services_channels_and_reasons` | Passed |
| The module version and registry digest match | `the_module_s_version_changes_with_its_commands` | Passed |
| The contact reason and the event reason are separate inputs | `a_reason_input_and_a_change_reason_are_sent_separately` | Passed |
| The CLI keeps one warning per column across preview pages, in JSON and table output | `customer_preview_keeps_each_column_warning_across_pages` | Passed |
| An explicit null assignee defaults to the caller | `null_assignee_defaults_to_the_caller` | Passed |
| An explicit null completion note stores no note and still closes the task | `null_note_finishes_without_a_note` | Passed |

## Run it again

Start a local test database as described in the [setup comment](https://github.com/TensorQuay/tensorquay-ledger/issues/23#issuecomment-7869029198).
Use the repository toolchain with Rustfmt and Clippy. Build `tql` first because the service suite calls it.

```sh
scripts/capped cargo build -p ledgerd -p tql -p ledger-sim
scripts/capped cargo test -p ledgerd --test customers --test customer_pack
scripts/capped cargo test -p ledger-mod-customers -p ledgerd -p ledger-gate --no-fail-fast \
  --test registry_version --test modules --test serve --test mcp --test tql_service --test pack_sections \
  --test stock --test stock_service --test sales --test sales_service --test invoices
scripts/capped cargo test -p ledgerd --features fault-points --quiet --test jobs
scripts/capped cargo test --no-fail-fast -p ledger-gate -p ledgerd -p tql --test tql --test follow_ups \
  --test recheck --test redact_merge --test import_mapping --test import_preview --test import_guards \
  --test import_apply --test imports
scripts/check-break-anchors
# The break runner restores from the index. Stage new files and edits to the module first.
# The break script returns 1 when every mutation was caught. Use a new evidence name for a rerun.
scripts/verify M8 T6a-breaks-rerun red -- verification/M8/T6a-customers-mutations.sh
scripts/capped cargo test -p ledgerd --test customers --test customer_pack
scripts/capped cargo test -p ledger-mod-customers
scripts/capped cargo test -p ledgerd --no-default-features --features mod-sales,mod-stock \
  --test customers --test modules --test serve --test mcp --test tql_service
scripts/capped cargo build -p ledgerd
scripts/capped python3 -I -u verification/M8/T6a-customers-shop.py
scripts/check
```

## Red and green

### Final runs after invoices joined sales

The base includes task 5b and core migration 0065. The only merge conflict was in the evidence
manifest. Regenerating it included both tasks. All 1,954 break anchors matched once.

| Run log | Screenshot | What it shows |
|---|---|---|
| [Customer cases](evidence/T6a-invoices.green.log) | [Terminal](evidence/T6a-invoices.green.png) | Customer and pack tests. 42 passed |
| [All breaks](evidence/T6a-invoices-breaks.red.log) | [Terminal](evidence/T6a-invoices-breaks.red.png) | 18 caught, 0 missed |
| [Restored source](evidence/T6a-invoices-restored.green.log) | [Terminal](evidence/T6a-invoices-restored.green.png) | Same tests without filters. 42 passed |
| [Shop exercise](evidence/T6a-invoices-shop.green.log) | [Terminal](evidence/T6a-invoices-shop.green.png) | Audit and all three contact closures verified |
| [Service integration](evidence/T6a-invoices-service.green.log) | [Terminal](evidence/T6a-invoices-service.green.png) | Invoices, sales and CLI command coverage. 45 passed |

### Runs after task 5a

This base includes sales migration 0064. The customers module still has its own migration 0002.
The customer and pack tests ran without filters, then the break script, then the same tests again.
All 1,922 break anchors matched exactly once.

| Run log | Screenshot | What it shows |
|---|---|---|
| [Before breaks](evidence/T6a-sales.green.log) | [Terminal](evidence/T6a-sales.green.png) | All customer and pack cases. 42 passed |
| [Deliberate breaks](evidence/T6a-sales-breaks.red.log) | [Terminal](evidence/T6a-sales-breaks.red.png) | All 18 caught, none missed |
| [Restored sources](evidence/T6a-sales-restored.green.log) | [Terminal](evidence/T6a-sales-restored.green.png) | All customer and pack cases again. 42 passed |
| [Shop exercise](evidence/T6a-sales-shop.green.log) | [Terminal](evidence/T6a-sales-shop.green.png) | Three closures and the audit chain verified on a fresh shop |
| [Integration](evidence/T6a-sales-wiring.green.log) | [Terminal](evidence/T6a-sales-wiring.green.png) | Registry, service, installer, CLI, stock and sales. 152 passed |
| [Without customers](evidence/T6a-sales-without.green.log) | [Terminal](evidence/T6a-sales-without.green.png) | Sales and stock, including DEP-003. 34 passed |
| [Job order on main](evidence/T6a-sales-jobs.green.log) | [Terminal](evidence/T6a-sales-jobs.green.png) | The upstream test and the other job cases. 7 passed |

### Earlier runs with migrations 0062 and 0063

The [kernel change](https://github.com/TensorQuay/tensorquay-ledger/issues/23#issuecomment-7880272326)
marks each duplicate redacted and flattens merges. The original erasure test now passes. The customer
schema uses its own migration 0002 as specified in issue #23. This work adds no core migration.

| Run log | Screenshot | What it shows |
|---|---|---|
| [After the kernel change](evidence/T6a-merged.green.log) | [Terminal](evidence/T6a-merged.green.png) | Both pack tests and all 40 customer tests passed, including redaction of the original party |
| [One-step lookup](evidence/T6a-legacy-chain.red.log) | [Terminal](evidence/T6a-legacy-chain.red.png) | The strengthened chain test caught the deliberately broken lookup returning C2 instead of C3 |
| [Before the breaks](evidence/T6a-final.green.log) | [Terminal](evidence/T6a-final.green.png) | 42 passed, none filtered |
| [All breaks](evidence/T6a-final-breaks.red.log) | [Terminal](evidence/T6a-final-breaks.red.png) | 18 caught, 0 missed, exit 1 as expected |
| [After restoration](evidence/T6a-final-restored.green.log) | [Terminal](evidence/T6a-final-restored.green.png) | 42 passed again, none filtered |
| [Shop exercise](evidence/T6a-final-shop.green.log) | [Terminal](evidence/T6a-final-shop.green.png) | Migration, pack installation, import, withdrawal, expiry, completion, task closure and audit passed |
| [Integration](evidence/T6a-final-wiring.green.log) | [Terminal](evidence/T6a-final-wiring.green.png) | 104 passed across ten targets including registry, installer, HTTP, CLI and stock |
| [Without customers](evidence/T6a-final-without.green.log) | [Terminal](evidence/T6a-final-without.green.png) | 34 passed with sales and stock only, including DEP-003 |
| [Job order red](evidence/T6a-job-order.red.log) | [Terminal](evidence/T6a-job-order.red.png) | The service test read five out of six jobs after the verification job finished |
| [Job order green](evidence/T6a-job-order.green.log) | [Terminal](evidence/T6a-job-order.green.png) | All seven jobs tests passed, including the exact order of the six jobs |

The final service suite also checks the example from section 19.3. A check made 15 days ago
with a lifetime of 21 days cannot support an appointment in ten days. The refusal names the
last valid day, five days from today.

### Runs after the decisions on issue #23, before the kernel change

The first two runs below exercised the unchanged module before the fixes. The CLI expectation was
also changed and run red first. The unfiltered rerun includes the then-pending kernel case. The independent
runs before and after the breaks omit only that case. No test is marked ignored in the source.

| Run log | Screenshot | What it shows |
|---|---|---|
| [Decisions red](evidence/T6a-decisions.red.log) | [Terminal](evidence/T6a-decisions.red.png) | All seven new cases failed for their stated reason |
| [Scheduled lifetime red](evidence/T6a-scheduled.red.log) | [Terminal](evidence/T6a-scheduled.red.png) | A plan could outlast the lifetime in force on its due date |
| [CLI expiry red](evidence/T6a-shop-expiry.red.log) | [Terminal](evidence/T6a-shop-expiry.red.png) | The expired check returned the wrong refusal code |
| [Unfiltered rerun](evidence/T6a-core-pending.red.log) | [Terminal](evidence/T6a-core-pending.red.png) | Both pack tests and 39 customer tests passed. Redacting the survivor did not reach the original party |
| [Independent cases](evidence/T6a-policy.green.log) | [Terminal](evidence/T6a-policy.green.png) | 41 passed before the updated breaks |
| [Fresh shop](evidence/T6a-shop-policy.green.log) | [Terminal](evidence/T6a-shop-policy.green.png) | Real CLI and PostgreSQL with the new expiry refusal and verified audit chain |
| [Updated breaks](evidence/T6a-policy-breaks.red.log) | [Terminal](evidence/T6a-policy-breaks.red.png) | 18 caught, 0 missed |
| [Restored source](evidence/T6a-policy-restored.green.log) | [Terminal](evidence/T6a-policy-restored.green.png) | The same 41 passed after restoring from the index |
| [Related suites](evidence/T6a-policy-modules.green.log) | [Terminal](evidence/T6a-policy-modules.green.png) | 38 passed in the gate, service and customer module |
| [CLI after restoration](evidence/T6a-shop-closures.green.log) | [Terminal](evidence/T6a-shop-closures.green.png) | Withdrawal and expiry stopped two contacts. SQL verified all three contact and task closures, including successful completion |
| [Build without customers](evidence/T6a-policy-without.green.log) | [Terminal](evidence/T6a-policy-without.green.png) | All 34 tests passed, including the schema, merge, redaction and audit checks without this module |
| [Regression suites](evidence/T6a-policy-regressions.green.log) | [Terminal](evidence/T6a-policy-regressions.green.png) | 114 passed across 13 targets covering imports, task handling, merge, redaction and the CLI |

The lifetime is measured in days from age zero. For a lifetime of 21 days, day 20 is the last valid
day and day 21 is the expiry date. The completion test shortens the setting through `setting.set`
so a check 10 days old expires on the day of completion without moving the database clock.

### Earlier runs after task 3

The maintainer [confirmed the base](https://github.com/TensorQuay/tensorquay-ledger/issues/23#issuecomment-7870527610).
The registry tests had previously failed at the missing command. The first red run below reached the new
command before the customers pack defined its setting. The following runs test the definition, the
service and the database together. No country lifetime is supplied.

| Run log | Screenshot | What it shows |
|---|---|---|
| [First run on the merged base](evidence/T6a-task3.red.log) | [Terminal](evidence/T6a-task3.red.png) | Both registry tests reached the real setting.set and found the missing definition |
| [Installer and registry contract](evidence/T6a-setting-contract.red.log) | [Terminal](evidence/T6a-setting-contract.red.png) | One pack preview and three registry cases failed before adding the setting |
| [After defining the setting](evidence/T6a-registry-age.red.log) | [Terminal](evidence/T6a-registry-age.red.png) | All three registry cases still refused a valid check |
| [First unfiltered green](evidence/T6a-customers.green.log) | [Terminal](evidence/T6a-customers.green.png) | 32 service cases and 2 installer cases passed |
| [Gate, settings, registry and service](evidence/T6a-wiring.green.log) | [Terminal](evidence/T6a-wiring.green.png) | 67 passed in eight targets, including the two registry digest checks |
| [Deliberate breaks](evidence/T6a-breaks.red.log) | [Terminal](evidence/T6a-breaks.red.png) | 13 caught and 0 missed, exit 1 as specified by the script |
| [Restored source](evidence/T6a-restored.green.log) | [Terminal](evidence/T6a-restored.green.png) | All 34 passed a second time after the breaks |
| [Customer module](evidence/T6a-modules.green.log) | [Terminal](evidence/T6a-modules.green.png) | 3 passed including the version 2 registry digest |
| [DEP-003](evidence/T6a-without.green.log) | [Terminal](evidence/T6a-without.green.png) | 34 passed with sales and stock only, including merge, redaction and audit |
| [End-to-end shop](evidence/T6a-shop.green.log) | [Terminal](evidence/T6a-shop.green.png) | Real CLI requests, the audit check and SQL joining both contact outcomes to the task and closing event |

### Earlier test-first runs and local integration

The first service run covered 22 cases. The second added the tied timestamp case and strengthened checks on
import warnings, access logging and redaction. In the expanded run, 20 cases reached missing commands, two
reached the absent import kind and one reached the missing channel table. These are overlapping runs. A separate
run adds three isolation cases. The custom field test was the 27th case against the shell. The fixed
evidence test was added while developing imports. Its first failure was captured locally outside
`scripts/verify`, so the evidence table covers its passing run only. The additional pack upgrade check
passed on its first run. These earlier logs document development on the pre-merge base.

| Run log | Screenshot | What it shows |
|---|---|---|
| [First red](evidence/T6a-customers.red.log) | [Terminal](evidence/T6a-customers.red.png) | 22 failures after the test shops started |
| [Expanded red](evidence/T6a-customers-expanded.red.log) | [Terminal](evidence/T6a-customers-expanded.red.png) | 23 failures with the customers feature enabled |
| [Isolation red](evidence/T6a-isolation.red.log) | [Terminal](evidence/T6a-isolation.red.png) | 3 more failures after the shops and, in two cases, a second process started |
| [Registry and service red](evidence/T6a-registration.red.log) | [Terminal](evidence/T6a-registration.red.png) | 31 passed and 5 failed across the customer registry and four service suites |
| [Module red](evidence/T6a-module.red.log) | [Terminal](evidence/T6a-module.red.png) | 2 registration failures and 1 pass for the old version and digest |
| [DEP-003 baseline](evidence/T6a-without-module-baseline.green.log) | [Terminal](evidence/T6a-without-module-baseline.green.png) | 1 passing merge, redaction and audit case without customers |
| [Feature baseline](evidence/T6a-features-baseline.green.log) | [Terminal](evidence/T6a-features-baseline.green.png) | 34 passed with sales and stock, including DEP-003 again |
| [Gate baseline](evidence/T6a-gate-baseline.green.log) | [Terminal](evidence/T6a-gate-baseline.green.png) | 11 existing module tests passed |
| [Database baseline](evidence/T6a-postgres-baseline.green.log) | [Terminal](evidence/T6a-postgres-baseline.green.png) | All three roles connected on port 5432 with 400 connections and the three test-only durability switches off |
| [Party fields](evidence/T6a-party-fields.red.log) | [Terminal](evidence/T6a-party-fields.red.png) | The new command was missing after defining a personal field |
| [Installer](evidence/T6a-customer-pack.red.log) | [Terminal](evidence/T6a-customer-pack.red.png) | 2 failed on the missing command and the empty plan |
| [Command coverage](evidence/T6a-cli.red.log) | [Terminal](evidence/T6a-cli.red.png) | The CLI consumed the contact reason before it could reach the service |
| [Separate reasons](evidence/T6a-cli-reason.red.log) | [Terminal](evidence/T6a-cli-reason.red.png) | The change reason flag was unknown |
| [Paged preview](evidence/T6a-cli-preview.red.log) | [Terminal](evidence/T6a-cli-preview.red.png) | The combined answer lost all column warnings |
| [First combined service run after fixes](evidence/T6a-settings-pending.red.log) | [Terminal](evidence/T6a-settings-pending.red.png) | 26 passed, 2 failed at the missing settings command |
| [Independent cases](evidence/T6a-independent.green.log) | [Terminal](evidence/T6a-independent.green.png) | 26 customer and 2 installer cases passed with the two settings cases filtered out |
| [Registry, HTTP, tools and CLI](evidence/T6a-registration.green.log) | [Terminal](evidence/T6a-registration.green.png) | 90 passed across six test targets, including 54 CLI cases |
| [CLI including preview](evidence/T6a-cli.green.log) | [Terminal](evidence/T6a-cli.green.png) | 55 passed including the new warning case |
| [Pack upgrade](evidence/T6a-version-refresh.green.log) | [Terminal](evidence/T6a-version-refresh.green.png) | The live service saw both new definitions after the upgrade |
| [DEP-003 after implementation](evidence/T6a-without-module.green.log) | [Terminal](evidence/T6a-without-module.green.png) | 34 passed without customers, including merge, redaction and audit |
| [Customer run with the upgrade case](evidence/T6a-current.red.log) | [Terminal](evidence/T6a-current.red.png) | 27 passed and 2 failed at setting.set, with no cases filtered out |
| [Null options red](evidence/T6a-null-options.red.log) | [Terminal](evidence/T6a-null-options.red.png) | A null assignee and a null note each broke one command |
| [Null options green](evidence/T6a-null-options.green.log) | [Terminal](evidence/T6a-null-options.green.png) | Both cases passed after aligning SQL with the gate |
| [Unfiltered local run](evidence/T6a-service.red.log) | [Terminal](evidence/T6a-service.red.png) | 2 installer tests passed. Of 31 customer tests, 29 passed and the same 2 failed at `setting.set` |
| [Selected local run](evidence/T6a-service-independent.green.log) | [Terminal](evidence/T6a-service-independent.green.png) | 2 installer and 29 customer tests passed, 2 settings cases filtered out |

The [manifest](MANIFEST.sha256) covers the logs and screenshots. Their headers give the exact commands,
times and revisions. The selected passing runs overlap and cannot be summed into a workspace total.

### Other local checks

The [shop exercise](T6a-customers-shop.py) uses Python 3, the PostgreSQL clients on PATH and the local
roles from `.dev/db.env`. It creates and removes its own database. It ran migration, initialisation,
pack installation and the service, then used the real CLI. A withdrawal stopped a planned contact.
Uploading CSV with two consent columns and no evidence
produced two warnings and two unknown statuses. With the setting unset a check alone failed. At 21 days
a 10-day-old check allowed planning and completion and a 22-day-old check failed. The audit chain verified.
The final shop exercise also checked a future grant, a withdrawal with a fresh registry check, a
contact due after expiry, an attempt to close the task directly, and expiry before completion.
SQL confirmed that the stopped SMS contact and both voice contacts closed their tasks in the same
event as their respective contacts.

### Repository check on 19 December before the additional tests

`scripts/check` exited 1. The host lacks a systemd user manager and its cgroup hierarchy is read-only.
`scripts/capped` limited parallel jobs but could not apply the requested memory limit. BLD-006 was the
only failed guard. The remaining checks were run separately.

| Stage | Result |
|---|---|
| Format, workspace Clippy and fault-point Clippy | Passed |
| Fault-point tests | 12 passed |
| Workspace | 1,267 passed, 0 failed. The single ignored test needs a live model and is opt-in in `agent_runner.rs` |
| Module combinations | 4 tests passed in each of four builds, with no modules and each module alone. The default build was restored |
| Crate graph and licences | Passed, including licence checks for 312 packages |
| Guardrails on the host | 73 passed, 1 failed at BLD-006 |
| Guardrails in a local Linux guest with a systemd user scope | All 74 passed, including the 2 GiB memory cap |
| Tool tests with a local init process and Docker | All 68 passed |
| Break anchors | 1,847 anchors each matched one line |
| Secret scans and evidence audit | Both staged and tree scans passed. All evidence matched the manifests |

### Checks after the decisions on 20 December

Formatting, workspace Clippy, dependency and licence checks passed again. All 1,852 break anchors matched.
A local Debian guest with a systemd user manager and its own Docker daemon ran the unchanged guard
and tool suites. All 74 guards passed, including the 2 GiB limit in BLD-006. The first tool run
passed 67 of 68 tests. Installing the missing `ss` utility allowed the free-port test to detect an
existing listener. The rerun passed all 68 tests, including creation and removal of the pinned
PostgreSQL 18 container. The guest had no access to the host Docker socket.

The guest also ran the CLI exercise against a separate native PostgreSQL 18.7 instance configured
as in the setup comment. The first run could not initialise a shop because the system time-zone link
was missing. After configuring UTC, the guest passed the 68 tool tests again, then the shop exercise
under `scripts/capped`. The database reported 400 connections and all three test-only durability
options off. The host-built binaries matched by digest. All three closing events and the audit chain
verified. The temporary database was removed.

The commit hook runs the complete `scripts/check` in the local Debian guest, with its own systemd
user manager, Docker daemon and PostgreSQL instance. The separate host and guest runs above
document the setup failures and how they were resolved.

## Deliberate breaks

[The script](T6a-customers-mutations.sh) ran after the original green run, after the 41 independent cases and after each of the stock, sales and invoice updates, once all 42 cases passed. It changes a single line,
requires failure of each named test and restores the source from the index. Exit 1 means every break
was caught. A missing anchor, a build failure or a surviving break fails the script with exit 2.

| Change | Test expected to fail | Result |
|---|---|---|
| Skip consent at completion | `cus_002_withdrawn_before_done` | Caught |
| Accept consent on any channel | `cus_003_wrong_channel` | Caught |
| Treat absent evidence as given | `cus_005_import_with_no_evidence_column` | Caught |
| Drop the consent append-only trigger | `cus_006_three_changes_three_rows` | Caught |
| Allow blanking without a redaction | `append_only_except_redaction` | Caught |
| Prefer a newer given over withdrawal | `cus_007_merge_with_a_withdrawal` | Caught |
| Order only by event | `consent_entered_late_takes_its_place` | Caught |
| Leave evidence after redaction | `cus_008_redaction` | Caught |
| Follow just one merge | `merge_chain` | Caught |
| Reverse the service exemption for both kinds of reason | `cus_004_service_needs_no_consent`, `cus_003_wrong_channel` | Caught |
| Ignore registry age | `registry_checked_instead_of_consent` | Caught |
| Give an unset setting unlimited validity | `registry_checked_instead_of_consent` | Caught |
| Omit consent from the pack removal check | `pack_held_while_data` | Caught |
| Let a check override withdrawal | `withdrawn_beats_a_registry_check` | Caught |
| Drop the contact task guard | `contact_task_closed_only_by_its_commands` | Caught |
| Omit the appointment date | `registry_check_must_last_until_due_on`, `registry_check_uses_the_setting_effective_on_due_on` | Caught |
| Ignore expiry at completion | `registry_check_expired_before_done` | Caught |
| Allow future statements | `consent_at_in_the_future_refused`, `future_consent_is_refused_on_its_import_row` | Caught |

## Found on the way

- The existing jobs test sometimes inspected the list before `stock.reorder-night` started.
  It waited for `verify`, which was the final job before stock joined the service. The red and
  green job-order logs show the failure in the guest and a local test correction on the host.
  The [upstream correction](https://github.com/TensorQuay/tensorquay-ledger/commit/049e3e8)
  landed during verification. The final branch takes it unchanged and repeats the jobs tests.
- Linking the workspace inside the guest hit the host's memory mapping limit. Building the test
  binaries on the host with the same sources and toolchain allowed the guest to reuse the build.
  The MCP evaluation also needed `curl` in the guest. Its individual rerun passed after installation.
  Seven CLI tests could not resolve `localhost` until the guest's hosts file was readable by the
  test account. The CLI rerun passed all 55 cases.
- With migration 0062, the public merge commands already leave C1 pointing to C3. The one-step
  break then survived the original test. After the public command and read assertions, the test
  now verifies that flat link and recreates C1 → C2 → C3 inside a transaction as the database
  owner. It checks the module lookup independently and rolls back the fixture.
- The two tests for closing a contact task and refusing a future statement have the names in the
  revised section 19.3. The earlier logs keep their original names.

- The issue's original merge example also passes under a faulty latest-date rule. The SMS example reverses the
  date order so a more recent grant cannot hide an older withdrawal on the duplicate.
- DEP-003 already passed before implementation. Its log keeps that result. The owner query checks both the
  merge and the absence of the customers schema, and the service verifies the audit chain.
- The same BLD-006 memory check also failed on the unchanged baseline at `703788e`.
- Optional inputs given as null pass the gate as absent. SQL checked for a key and mistakenly required
  a named assignee or a note body. It now checks for a value instead.
- A backdated withdrawal in the first merge-chain fixture came before the merge row created at the
  current instant. The fixture now records the withdrawal on the database clock after the second merge.
- The CLI treated `--reason` as the reason for the event when a command had an input of the same name.
  For such a command the CLI now takes `--change-reason` for the event. Other commands keep `--reason`.
- The CLI also combined preview pages without preserving column warnings. It now gathers their distinct
  messages and shows them even when the preview contains rejected rows.
- Mapping a fixed proof would apply one value to every row and store it on the mapping. Evidence must
  come from a file column. An absent or blank value yields unknown consent.

## Open

- CUS-009 purchase history remains with task 6b, after sales.
- The customers pack supplies no country-specific registry lifetime. The Singapore pack in task 7a
  will supply its value. No live registry lookup is part of this change.
