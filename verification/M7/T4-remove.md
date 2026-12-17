# Verification report: M7, task 4: a pack removed

| | |
|---|---|
| Milestone | M7 Shared services |
| Task | T4 of `docs/design/m7-shared-services.md` ("Task 4 in detail", removal) |
| Cases | PCK-011, PCK-012, PCK-017 (taken back), PCK-020, PCK-021 (`docs/design/test-cases/phase-1-first-shop.md`, section 3); DEP-004 |
| Date | 6 December 2026 |
| Verdict | **Verified.** `ledgerd pack remove` retires what a pack made, by the commands the gate already has, in the reverse of the order it was made. A kind with no retiring command yet is kept as it is and released from the pack by an event that says so. Removal is refused, before anything is written, while another pack requires it or anything uses what it made. An install refused part-way is taken back. A removed pack is not installed again |

## What was built

- **Migration 0039:**
  - the installer's functions for `pack.retire`, `pack.release` and `rule.uninstall`; `pack.finish` ends a removal as
    Removed; none is granted to the service's role;
  - a removed pack does not begin again;
  - `control.pack_object_use`: in words, what uses an object a pack made (an account's entry lines, a field's values, a
    role's grants, a calculation's posted values).
- **The gate:** the three new commands (rule `installer.only`); a step whose key says `remove:` takes its object from
  the pack, in its own transaction; `pack.list` gives each pack's objects in the order they were made, each with what
  uses it. The registry is `m7.2`.
- **`ledger_services::packs`:** `Plan::for_remove` (the steps, or every reason it cannot be removed) and `remove`. The
  preview and the round of steps are now one code for install and removal.
- **`ledgerd pack remove <code>`.**

## What retiring means, kind by kind

| Kind | On removal |
|---|---|
| Rule | Retired (`rule.uninstall`) |
| Field | Retired (`field.retire`) |
| Permission | Taken from its role (`permission.set` with `remove`) |
| Unit, dimension, dimension value | `unit.close`, `dimension.retire`, `dimvalue.close` |
| Account, role, rate table, rate row, calculation | Kept as it is, no longer the pack's (`pack.release`). These kinds have no retiring command yet |

## What it must do

| Case | Test | Result |
|---|---|---|
| PCK-011: a pack that another requires, whose account has an entry line and whose field holds a value: exit 4, naming all three; nothing written | `pck_011_removal_is_refused_while_used_or_required` | Passed |
| PCK-012: the trade pack removed: `pack.retire`, `rule.uninstall`, `pack.finish`, by the installer. 4,000.00 is recorded again. The pack is Removed and lists no object. The chain verifies. Again: "already removed". A pack that is not there: exit 4 | `pck_012_and_021_...` | Passed |
| PCK-021: a removed pack is not installed again: exit 4, nothing written | the same | Passed |
| PCK-020: the domain pack removed: 4 retired (rule, two fields, permission), 7 kept (two accounts, role, rate table, two rows, calculation), in the reverse of the order they were made; the fields are gone from `describe`, the rule from `rule list`; the accounts, the role and the rows are still there | `pck_020_what_has_no_retiring_command_is_kept_and_said_so` | Passed |
| PCK-017: an install refused part-way, then removed: 2 kept, Removed | `pck_017_an_install_refused_part_way_stops_and_says_where` | Passed |
| At the gate: an object leaves a pack only while it is being removed; one the pack never made does not leave it; a key that names another object than the release is refused; removed, the pack is not removed again and does not begin again; the installer's rule door does not retire a business rule; the service's gate refuses the three new commands | `the_installer_s_gate_removes_a_pack_and_keeps_its_rules`, `the_service_s_gate_refuses_the_installer_and_its_commands` | Passed |
| Every earlier case | `scripts/check` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo build -p ledgerd -p tql
scripts/capped cargo test -p ledgerd --test packs
scripts/capped cargo test -p ledger-gate --test installer --test holds
CARGO_INCREMENTAL=0 timeout 5400 verification/M7/T4-remove-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T4-remove.red.log` | Before the code: `ledgerd pack` has no word `remove` |
| `evidence/T4-remove.green.log` | After: the packs through `ledgerd` and `tql`, the installer's gate, the registry's version, what the service's role may call, the planner |
| `evidence/T4-remove-mutations.red.log` | Fifteen breaks, fifteen caught |
| `evidence/T4-rerun-*.red.log` | Tasks 2 and 3's break scripts run again (four of task 2's breaks were re-pointed, and the shared code moved lines of both): 17 of 17 and 7 of 7 |

## The tests were tested

Fifteen breaks in `T4-remove-mutations.sh`, each caught:
- a pack that is not installed is removed;
- a removal ends installed;
- a removed pack begins again;
- an object leaves a pack that is not being removed;
- an object the pack never made leaves it;
- the installer's door retires a business rule;
- an account with entry lines counts as unused;
- a field that holds values counts as unused;
- the service's role is given the removal;
- a pack that another requires is removed;
- what is used is removed all the same;
- objects are retired in the order they were made;
- a field is released, not retired;
- a pack already removed is removed again;
- what a step took from a pack is recorded as made.

## What self-verification found

- **Installing a removed pack again answered "installed" and did nothing.** The steps' keys were those of the first
  install, so every command was answered from the record. The pack stayed Removed while the installer said Installed.
  The installer now refuses it before sending anything, and `pack.begin` refuses it in the database.
- **The remover first repeated the installer's preview and its loop of steps,** and the anchor check named three
  breaks whose text was now on two lines. They are one code now (`previewed`, `carried_out`).
- **Five kinds of object have no retiring command.** The first design said removal "retires its fields, roles and
  accounts". There is no command to retire an account, a role, a rate table, a row or a calculation. Removal keeps
  them and says so, rather than deleting what history points to.

## Not covered

- **Bringing a removed pack back.** It needs its kept objects adopted and its retired fields restored; neither is
  built. Until then a removed pack stays removed.
- **Retiring an account, a role, a rate table or a calculation.** Each comes with the package that needs it (accounts
  with the shop track).
- **Upgrade** is task 4b.
