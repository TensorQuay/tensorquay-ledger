# Verification report: M7, task 1: a pack's manifest and its plan

| | |
|---|---|
| Milestone | M7 Shared services |
| Task | T1 of `docs/design/m7-shared-services.md` ("Task 1 in detail"; section 3) |
| Cases | PCK-001, PCK-002 (`docs/design/test-cases/phase-1-first-shop.md`, section 3) |
| Date | 6 December 2026 |
| Verdict | **Verified.** A manifest is read into a plan of ordinary commands, in order, each with its key and what it needs of its own pack. A faulty manifest gives every fault, each with its section and entry, and no plan. A requirement is met only by a pack installed in its range. Nothing here touches the database |

## What was built

- **The crate `ledger-services`** (ring 2, as `DEPENDENCIES.md` section 4 already named it), with the module `packs`.
  The crate graph gains one crate and two edges, both allowed: to `ledger-api` and to `ledger-control`.
- **`packs::Manifest::parse`:** one TOML file; its header checked (code, kind, version, publisher, requires); its
  sections kept; its SHA-512.
- **`packs::Plan::for_install`:** the manifest, what is installed and the registry, into steps or faults.
  - What it knows of a section is one row of a table: its command, what names an entry, what an entry refers to, which
    inputs hold an expression. Eleven sections so far.
  - Each entry is checked against its command's own inputs, as the registry describes them.
  - A reference resolves to this pack (the step then needs it), to a required pack as installed, or to a name of the
    core. Otherwise it is a fault.
  - A rule takes the layer of its pack's kind.
- **`ledger_control::expressions::parses`:** whether a text is an expression at all. Ring 2 asks ring 1C; it does not
  use the evaluator itself.
- **The reference packs** (`packs/reference/`, merged with task 1a): a domain pack in two versions, a country pack, a
  trade pack, and one that would loosen.

## What it must do

| Case | Test | Result |
|---|---|---|
| PCK-001: the reference domain pack into 11 steps in order, each with its command, inputs, key and needs; the digest is SHA-512 of the file | `pck_001_a_manifest_is_read_into_a_plan` | Passed |
| PCK-002: 22 faulty manifests, each named by section and entry: not TOML (with its line); the header; an unknown section; an input the command does not take, one missing, a wrong kind, a choice not offered; an entry named by its place; twice; references to nothing; expressions that do not parse; a layer on a rule; two faults returned as two | `pck_002_a_faulty_manifest_is_named_not_half_read` | Passed |
| A requirement: not installed, still installing, another major, an exact version | `a_requirement_is_met_by_a_pack_installed_in_its_range` | Passed |
| A reference resolves to the pack, a required pack or the core; a pack installed but not required does not count | `a_reference_resolves_to_its_pack_a_required_pack_or_the_core` | Passed |
| Every reference pack plans against the gate's real registry, each input one its command takes; a rule's layer is its pack's | `every_reference_pack_plans_and_takes_the_layer_of_its_kind` | Passed |
| The crate graph | `scripts/check-crate-graph`: 9 crates, 12 edges, all allowed | Passed |
| Every earlier case | `scripts/check` | Passed |

## Run it again

```
scripts/capped cargo test -p ledger-services
CARGO_INCREMENTAL=0 timeout 3500 verification/M7/T1-pack-plan-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T1-pack-plan.red.log` | Before the code: the crate has no `packs` |
| `evidence/T1-pack-plan.green.log` | After: the five tests |
| `evidence/T1-pack-plan-mutations.red.log` | Sixteen breaks, sixteen caught |

## The tests were tested

Sixteen breaks in `T1-pack-plan-mutations.sh`, each caught:
- a step's key does not carry its pack's version;
- an unknown section is let through;
- an input the command does not take is let through;
- a required input may be missing;
- a value of the wrong kind is let through;
- an object may be in a pack twice;
- a reference to nothing is let through;
- a pack that is not required lends its objects;
- a step needs nothing of its own pack;
- an expression is not parsed;
- a requirement not installed is let through;
- a pack still installing meets a requirement;
- a version of another major meets a requirement;
- every rule is a module rule;
- the digest is not of the file;
- a kind that is none of the three is taken for a domain.

## What self-verification found

- **The crate graph check refused the first build.** The planner used the evaluator directly; the design gives ring 2
  the gate and what the gate itself uses, which reaches the evaluator only through `ledger-control`. The planner now
  asks `ledger-control` whether an expression parses.
- **A fault's words said the opposite of what was meant** ("output_scale: it is a whole number"). They now say what
  the input takes.
- **Found before this task, on reading the code for it:** the rule layers' gap (task 1a), and the reference packs'
  inverted conditions.

## Not covered

- **Whether the database accepts each step** is the installer's preview and the install (task 2).
- **Upgrade and removal plans** are task 4.
- **A custom field a calculation reads** (`fields`) is not resolved here: core fields are known only to the service.
  The command checks it at the preview.
