# Verification report: M7, task 7a: the company profile

| | |
|---|---|
| Milestone | M7 Shared services |
| Task | T7a of `docs/design/m7-shared-services.md` ("Task 7 in detail") |
| Cases | P1-08 ("a second branch is set up from an exported profile"); F-IN-5; SET-001 to SET-006 |
| Date | 7 December 2026 |
| Verdict | Passed. 799 tests pass; 33 breaks of 33 caught, and 223 of 223 in five earlier scripts run again. A second business is set up from the first's exported profile |

## What was built

- **`profile.export`** (read, group `configuration`): the business's own set-up as the sections of a company profile
  (units, dimensions and their values, roles, permissions, accounts, fields, measures, saved reports, rate tables and
  rows, calculations, rules), each object as the command that makes it takes it; the packs installed as its
  requirements. Nothing the core or a pack made; no person, party, item or entry. Through `control.profile_of()`
  (migration 0052).
- **`profile.apply`** (`ledger-services::profiles::apply`): the profile read (`Profile::parse`) and planned for the
  business's own layer (`Plan::for_profile`, the packs' planner); then each step the person's own command, in order,
  with the key `profile:<digest>:<kind>:<code>`. A dry run plans and makes nothing. A step refused stops the apply,
  naming the step. The gate's `profile.apply` records it (name and digest). Registry `m7.13`.
- **The packs' planner is one function for a pack and a profile** (`steps_of`); each section names the business's
  own command (`rule.set`, `measure.define`).
- **`tql profile export --file <path>`** writes the profile as TOML; **`tql profile apply <file>`** sends it.
- **Task 7 is three parts:** the profile (this), the guided set-up with the opening balances (7b), install (7c).

## What it must do

| Case | Test | Result |
|---|---|---|
| SET-001: a profile is read with its name, format and requirements; its digest is the same exported at another time and differs for another set-up; a pack's manifest and an unknown format are refused | `set_001_a_profile_is_read_with_what_it_requires` | Passed |
| SET-002: a profile is planned for the business's own layer: `unit.add`, `role.add`, `permission.set` (on its own role and on a pack's), `field.add`, `measure.define` (not the installer's), `rule.set` without a pack's layer; each step with the profile's key | `set_002_a_profile_is_planned_for_the_business_s_own_layer` | Passed |
| SET-003: a profile whose pack is not installed, which names a role that is nowhere, or whose entry its command would not take, is refused before any step | `set_003_a_profile_whose_packs_are_not_there_or_whose_references_are_not_is_refused` | Passed |
| SET-004: the export of a business set up by hand holds each object as it is now (a unit renamed, a permission set again, a field renamed, a saved report's latest version), and leaves out what is closed, retired or replaced, what the core made, every person and every party; a profile sent to the gate without its digest is refused; who may not read the set-up may not export it | `set_004_the_export_holds_the_business_s_own_set_up_as_it_is_now` | Passed |
| SET-005 (P1-08): through `tql` and the running service, a business with the reference pack set up by hand and exported to a file; a second business, with the pack, applies the file: its set-up is the first's; each step is an event with the profile's key; applied again, every step a replay | `set_005_a_second_business_is_set_up_from_the_first_s_profile` | Passed |
| SET-006: a dry run makes nothing; a business without the pack is refused before any step, naming it; a business with a role of the same code stops at that step, naming it, the units before it made | `set_006_a_profile_applied_as_a_dry_run_without_its_pack_or_refused_part_way` | Passed |
| The packs' own planner, unchanged by the shared function; every command reached through `tql` (CLI-010); the schema, functions, registry (`m7.13`) and served commands | `pack_plan.rs`, `tql_service.rs`, `schema.rs`, `holds.rs`, `registry_version.rs`, `serve.rs` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo build -p ledgerd -p tql
scripts/capped cargo test -p ledger-services --test profile_plan --test pack_plan
scripts/capped cargo test -p ledger-gate --test profile_export
scripts/capped cargo test -p ledgerd --test profiles
CARGO_INCREMENTAL=0 timeout 14000 verification/M7/T7a-profile-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T7a-pure.red.log` | Before the reader and the planner: the three pure tests fail |
| `evidence/T7a-gate.red.log` | Before the export: "there is no read profile.export" (every set-up command of the test ran) |
| `evidence/T7a-service.red.log` | Before `tql`'s words: "--file is not an input of profile.export" |
| `evidence/T7a-profile.green.log` | After: the whole workspace, 799 passed, 0 failed |
| `evidence/T7a-profile-mutations.red.log` | Thirty-three breaks, thirty-three caught (the second run; the first missed one, see below) |
| `evidence/T7a-rerun-*.red.log` | Five earlier break scripts run again: 223 breaks, all caught (16:14 to 17:53) |

## The tests were tested

Thirty-three breaks in `T7a-profile-mutations.sh`, each caught by a test that fails (none by a build that fails):

- **The profile, read (3):** a pack's manifest read as a profile; a format this build does not know read; the digest
  holds when it was exported.
- **The profile, planned (6):** planned with the installer's commands; its steps share one key; its requirements not
  looked at; a requirement's fault the pack's; a business's rule, or measure, the installer's.
- **The export (16):** it does not name its business; a closed unit exported; a unit under itself; units before the
  units they are under; a retired dimension, a closed dimension value, a retired field, measure or rule exported; a
  pack's role or account exported; a permission as first set; an empty list exported; every version of a saved report
  exported; the packs installed not required; an empty section exported; a profile recorded without its digest.
- **The service's steps (5):** `ledgerd` gives the profile straight to the gate; a dry run makes the steps; a step run
  without its key; a replayed step counted as made; a step refused does not say which.
- **`tql` (2):** writes no file; sends the file's name, not the file.

**Five earlier scripts were run again,** each because this task changed what it breaks:

| Script | Caught | Why again |
|---|---|---|
| M7 `T1-pack-plan` | 16 of 16 | The planner is one function for a pack and a profile (eight of its breaks re-pointed) |
| M7 `T5f-saved-reports` | 14 of 14 | The planner's sections gained the business's command |
| M7 `T6d-import-apply` | 43 of 43 | `ledger_services::run_as` gained the profile's line |
| M7 `T6b-import-mapping` | 53 of 53 | The same |
| M7 `T6c-import-preview` | 97 of 97 | The same |

- **After each run:** no file left broken, no service left running, no stray file.
- **The anchor check:** 1,125 anchors, each on exactly one line.

## What self-verification found

- **A role a pack adds has the business's origin.** The export filtered roles by origin alone, and the first
  end-to-end run exported the reference pack's role, which the second business, holding the pack, refused. What a pack
  made is now left out in every section, by `control.pack_object`.
- **An empty list is not a list a command takes:** the export gave a field's `editable_by` as `[]`, and the planner
  refused the step. An empty list is no list.
- **A dry run cannot run each step alone:** a permission on a role the profile adds would be refused. The design was
  corrected: a dry run plans the profile and makes nothing.
- **My test guessed a permission's name in the planner** (`role:resource`); the planner names it `role/resource`, as
  it always has. The test was corrected.
- **Two checks of the export could not be broken alone** (the root is left out by its parentless join, and a field's
  class `public` is the default): the first was removed, the second gives the class as it is.
- **The first break run missed one break,** "the core's roles are exported": the core's roles were made by no event,
  so the join on the making event leaves them out whatever their origin, and the origin filter did nothing a test
  could see. It was removed, and the script run again.
- **Writing the breaks found filters no test reached** (a retired dimension, a closed value, a retired measure and
  rule, a profile sent to the gate without its digest): tests added before the break run.
- **The shared planner moved eight of the packs' planner breaks** by four spaces: re-pointed, and its script run again.

## Not covered

- **A closed rate row and a calculation's earlier version** are left out of the export by their filters; no test
  closes a rate row or defines a calculation twice here.
- **A request without a key** is refused before any step (`profile.apply`'s service); `tql` always sends one, and no
  test sends one by hand.
- **The guided set-up and install:** parts 7b and 7c. The tax registration and the shop's packs: M8.
