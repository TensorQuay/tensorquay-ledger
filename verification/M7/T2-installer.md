# Verification report: M7, task 2: the installer

| | |
|---|---|
| Milestone | M7 Shared services |
| Task | T2 of `docs/design/m7-shared-services.md` ("Task 2 in detail"; section 3; decision 0012) |
| Cases | PCK-003 to PCK-008, PCK-013, PCK-014 (`docs/design/test-cases/phase-1-first-shop.md`, section 3) |
| Date | 6 December 2026 |
| Verdict | **Verified.** `ledgerd pack install` installs a pack as ordinary commands of the gate, by the built-in actor `installer`, each with its event and its key. The dry run writes nothing. Installing again changes nothing. A missing requirement, a pack that would take a higher layer's rule, a lower version and a changed file are each refused before anything is written. The running service cannot install a pack: the gate refuses it and so does the database |

## What was built

- **Migration 0037:**
  - the actor `installer`, a kind of its own, shipped for every business as `job` is; no credential can name it;
  - `control.pack` (a pack's kind, version, state and the SHA-512 of its manifest) and `control.pack_object` (what it
    made);
  - the installer's functions: `begin_pack`, `finish_pack`, `pack_made`, `install_pack_rule`. None is granted to the
    service's role.
- **The gate:**
  - `Gate::open_as_installer`: over a connection that may call the installer's functions. Over the service's role it
    does not open.
  - A principal of the kind `installer` holds leave for every command, on that gate only. It is not a role: a business
    can neither grant it nor take from it.
  - The commands `pack.begin`, `pack.finish` and `rule.install`: refused to anyone else, rule `installer.only`.
  - A command the installer runs with a source of the kind `pack` records its object as the pack's, in the command's
    own transaction, from the step's key.
  - The read `pack.list`; `status.get` names the packs and their states.
  - The registry is version `m7.1`.
- **`ledger_services::packs::install`:** where the pack stands, the plan, the preview (each step it can, as a dry run),
  then begin, each step, finish. It knows only the gate.
- **`ledgerd pack install <file> [--dry-run]` and `ledgerd pack list`,** signed in as the schema's owner.

## What it must do

| Case | Test | Result |
|---|---|---|
| PCK-003: the dry run prints the plan (11 steps, each with its object, command and key) and writes no event, no pack and no object | `pck_003_the_dry_run_writes_nothing` | Passed |
| PCK-004: 13 events in order (`pack.begin`, the 11 objects, `pack.finish`), each by `installer`, each naming the pack as its source; the pack's row with its SHA-512; 11 objects; the running service lists the pack's fields at once; its module rule is live; `tql pack list` and `status get` show it; the chain verifies | `pck_004_and_005_...` | Passed |
| PCK-005: the same install again: "already installed", no new event | the same | Passed |
| PCK-006: a country pack without the domain pack it requires: exit 4, naming it; nothing written | `pck_006_a_missing_requirement_is_refused` | Passed |
| PCK-007: a trade pack that takes the country rule's code is refused at the preview, naming the rule and its layer; nothing written. One that adds its own rule installs, and 4,000.00 is then held by the trade rule | `pck_007_a_trade_pack_cannot_loosen_a_country_rule` | Passed |
| PCK-008: through the running service, with the owner's own credential, `pack begin`, `pack finish` and `rule install` are refused (exit 5, `installer.only`); the service's role is denied their functions in SQL | `pck_008_the_service_cannot_install_a_pack` | Passed |
| PCK-013: 1.0 over 1.1 is refused; 1.1 over 1.0 is refused and points to `pack upgrade` | `pck_013_...` | Passed |
| PCK-014: a file changed after its dry run is read again at install, and its fault found | `pck_014_the_file_installed_is_the_file_as_it_is` | Passed |
| The service's gate refuses the installer's commands and a principal of the kind `installer`; the installer's gate does not open over the service's role | `the_service_s_gate_refuses_the_installer_and_its_commands` | Passed |
| On the installer's gate: objects recorded as the pack's, a code with a colon in it; one made without a pack's source is not a pack's; the events keep the source. Once installed, the pack does not begin again, finish again or take another object. A key that is not a step's is refused. The rule door refuses a business-layer rule | `the_installer_s_gate_runs_every_command_and_records_what_a_pack_made` | Passed |
| Every earlier case | `scripts/check` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo build -p ledgerd -p tql
scripts/capped cargo test -p ledgerd --test packs
scripts/capped cargo test -p ledger-gate --test installer
CARGO_INCREMENTAL=0 timeout 5400 verification/M7/T2-installer-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T2-installer.red.log` | Before the code: `ledgerd` has no word `pack`; the gate has no `open_as_installer` |
| `evidence/T2-installer.green.log` | After: the packs through `ledgerd` and `tql`, the installer's gate, the registry's version |
| `evidence/T2-installer-mutations.red.log` | Seventeen breaks, seventeen caught |

## The tests were tested

Seventeen breaks in `T2-installer-mutations.sh`, each caught:
- the service's gate gives the installer leave;
- anyone may run the installer's commands;
- the installer's gate opens over any connection;
- what a pack's step made is not recorded;
- a dry run records what it would make;
- a key that is not a step's is guessed;
- a pack's beginning is taken for an object;
- a pack begins again while it is installed;
- a pack is finished with no install under way;
- an object is recorded for a pack not being installed;
- the installer's rule door takes a business rule;
- the service's role is given a pack function;
- a refusal at the preview does not stop the install;
- a pack already installed is installed again;
- a lower version is taken for a higher;
- the installer holds nothing;
- a step does not say which pack it is of.

## What self-verification found

- **The first run of the breaks missed "a key that is not a step's is guessed".** The test sent its odd key after the
  pack was installed, where it is refused for another reason. It now sends it while the install is under way, and
  checks that the refusal names the key and that nothing was written.

- **Three earlier tests counted what this task adds,** and were updated: a new business ships three built-in actors,
  not two; the served registry lists the three new commands; the migrations are 37.
- **A dry run would have tried to record its objects** for a pack not yet begun, and failed. The record is made only on
  a real run.
- **A new line repeated the text an M5 break looks for** (`if !may {`), which would have made that break ambiguous. The
  anchor check named it; the new variable has another name.

## Not covered

- **An install interrupted, two at once, and one refused part-way** are task 3 (PCK-015 to PCK-017).
- **Upgrade and removal** are task 4.
- **The business's own rules judge the installer's commands as anyone's.** A business rule that held `account.add` for
  approval would hold a pack's step. No reference pack meets one; whether the installer should stand above the
  business's rules is left for task 3's design.
