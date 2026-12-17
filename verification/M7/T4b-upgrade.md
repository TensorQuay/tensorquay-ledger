# Verification report: M7, task 4b: a pack upgraded

| | |
|---|---|
| Milestone | M7 Shared services |
| Task | T4b of `docs/design/m7-shared-services.md` ("Task 4 in detail", upgrade) |
| Cases | PCK-009, PCK-010, PCK-019, PCK-022 (`docs/design/test-cases/phase-1-first-shop.md`, section 3) |
| Date | 6 December 2026 |
| Verdict | **Verified.** `ledgerd pack upgrade` takes an installed pack to a higher version by the difference alone: what is new is made, a rule, a calculation or a permission that changed is set again, a rule or a permission that is gone is retired, and what is the same is left alone. Nothing is rewritten. An upgrade that would change a field, an account, a role, a table or a row in place, or drop a field in use, is refused before anything is written. Stopped part-way, it is finished by running it again |

## What was built

- **`Plan::for_upgrade`:** the new manifest against what the pack made, object by object, from each object's inputs as
  its event keeps them.

| The object is | Kind | The step |
|---|---|---|
| New | Any | As an install's, under the new version's key |
| The same | Any | None |
| Changed | Rule, calculation, permission | Its own command again |
| Changed | Any other | A fault: not in place |
| Dropped | Rule, permission | Retired (`rule.uninstall`, `permission.set` with `remove`) |
| Dropped | Field | Retired; a fault if it holds values, saying how many |
| Dropped | Any other | A fault: an upgrade does not drop it |

- **Refused as well:** a version that is not higher; a pack that is not installed; a pack that requires this one and
  would no longer be satisfied.
- **Migration 0040:** `pack.begin` takes an installed pack to Upgrading at a higher version of the same kind; an object
  set again by a later version is the pack's under that version.
- **`pack.list`** gives each object's inputs. **`ledger_services::packs::upgrade`** and
  **`ledgerd pack upgrade <file> [--dry-run]`.**

## What it must do

| Case | Test | Result |
|---|---|---|
| PCK-009: 1.0 to 1.1 with a party's grade stored: five events (`pack.begin`, `field.add`, `raterow.set`, `rule.install`, `pack.finish`), by the installer, under the new version's keys; every earlier event as it was; the pack Installed at 1.1 from the new file; 11 objects of 1.0 and 3 of 1.1; the grade still there; the running service lists the new field; the chain verifies. Again: "already installed" | `pck_009_an_upgrade_adds_and_never_rewrites` | Passed |
| PCK-010: a version without a field that holds a value: exit 4, naming the field and "1 record"; nothing written; still Installed at 1.0. A pack that is not installed is not upgraded | `pck_010_an_upgrade_that_would_drop_a_field_in_use_is_refused` | Passed |
| PCK-019: one rule changed, one gone: `pack.begin`, `rule.install`, `rule.uninstall`, `pack.finish`. The changed rule's old version is retired by the event that wrote the new one; the dropped rule is retired and no longer the pack's | `pck_019_an_upgrade_changes_a_rule_and_drops_one` | Passed |
| PCK-022: a version that changes a field's type: refused before anything is written, naming the field | `pck_022_an_upgrade_in_place_is_refused_before_anything_is_written` | Passed |
| PCK-022: stopped after its first step: Upgrading at 1.1, one object of 1.1. Another file of that version is refused, naming the digest. The same upgrade again: Installed, 14 objects, five events of 1.1 in all | `pck_022_an_upgrade_interrupted_is_finished_by_running_it_again` (with `fault-points`) | Passed |
| The planner: the difference; what changes and what does not in place; what is dropped; the packs that require it | four tests of `pack_plan.rs` | Passed |
| At the gate: another kind does not begin this pack's upgrade; a higher version begins it; a rule set again is the pack's under the new version; one dropped leaves it; the list gives the inputs last sent; a lower version does not begin | `the_installer_s_gate_upgrades_a_pack_to_a_higher_version`, and task 2's | Passed |
| Every earlier case | `scripts/check` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo build -p ledgerd -p tql
scripts/capped cargo test -p ledger-services
scripts/capped cargo test -p ledgerd --test packs
scripts/capped cargo test -p ledgerd --features fault-points --test packs_interrupted
scripts/capped cargo test -p ledger-gate --test installer
CARGO_INCREMENTAL=0 timeout 5400 verification/M7/T4b-upgrade-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T4b-upgrade.red.log` | Before the code: the planner has no `for_upgrade` |
| `evidence/T4b-upgrade-ledgerd.red.log` | Before the code: `ledgerd pack` has no word `upgrade` |
| `evidence/T4b-upgrade.green.log` | After: the planner, the packs through `ledgerd` and `tql`, the interrupted upgrade, the installer's gate |
| `evidence/T4b-upgrade-mutations.red.log` | Twelve breaks, twelve caught |
| `evidence/T4b-rerun-*.red.log` | Tasks 2 and 4's break scripts run again (three of their breaks pointed at functions this task replaced): 17 of 17 and 15 of 15 |

## The tests were tested

Twelve breaks in `T4b-upgrade-mutations.sh`, each caught:
- a lower version begins an upgrade;
- a pack of another kind begins this one's upgrade;
- an object set again stays under its old version;
- what is the same is sent again;
- a field, an account or a table changes in place;
- a version that is not higher is an upgrade;
- a pack that requires it is left unsatisfied;
- a field in use is dropped;
- a dropped rule stops the upgrade;
- an upgrade from the same file is run again;
- another file takes over an upgrade under way;
- the list leaves out what an object was made with.

## What self-verification found

- **A gate test of task 2 said an installed pack never begins again.** A higher version now begins its upgrade. The
  test says what still holds: its own version or a lower one does not begin again.
- **Three breaks of tasks 2 and 4 pointed at functions this task replaced** (`pack.begin`, the record of what a step
  made). The anchor check named them; they point at migration 0040 now, and both scripts were run again.

## Not covered

- **A changed field, account, role or table.** The dictionary can change some of a field in place (`field.update`); an
  upgrade does not use it yet, and refuses. A pack that needs it adds a new object under another code.
- **An upgrade taken back.** There is no downgrade: a version does not step back. What an upgrade made is retired by a
  later version that drops it, or by removing the pack.
