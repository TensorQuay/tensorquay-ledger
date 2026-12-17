# Verification report: M3, task 1: the organisation tree

| | |
|---|---|
| Milestone | M3 Access and structure |
| Task | T1 of `docs/design/m3-access-structure.md` |
| Date | 30 November 2026 |
| Verdict | **Verified**: the tree, the unit of every location, document, entry and line, and the six structure cases of the task |

## What was built

- **The tree** (`migrations/0011_org_units.sql`): `foundation.org_unit`, with one root made by a trigger together with
  the business, a path of ids from the root, and statuses open and closed; `foundation.access_epoch`, raised by
  every change to the tree. Four doors for the service: `kernel.add_unit`, `update_unit`, `move_unit`, `close_unit`.
- **Units on the record.** A location (a quantity account) belongs to a unit, the root when none is given; money and
  boundary accounts belong to the whole business. Every document has a unit; its entries and lines take the same unit
  by trigger, whatever an insert says. Existing rows were given the root.
- **The unit of a journal** (`kernel.unit_for_entry`): the one given, else the nearest unit holding every location the
  lines touch, else the root. A unit given must hold every location; a line that names a unit must name its
  document's; a closed unit, or a location of one, takes no new document.
- **The gate**: `unit.add`, `unit.update`, `unit.move`, `unit.close`; `unit` on `account.add`, on `journal.post` and
  on its lines; the read `unit.list`; `document.get` and the journal's reply show the unit. Registry version `m3.1`.

## What it must do

| Case | Test (`crates/ledger-gate/tests/structure.rs`) | Result |
|---|---|---|
| The root comes with the business; units build a tree | `a_business_is_born_with_its_root_and_units_build_a_tree` (also: a code is never reused; an unknown parent and a malformed code are invalid; a rename keeps the code) | Passed |
| Locations and money | `a_location_belongs_to_a_unit_and_money_to_the_whole_business` | Passed |
| ORG-002 | `org_002_a_document_takes_the_unit_of_its_locations_or_the_root` (one location; none; two units, so their nearest common unit; a unit given; every entry and line in its document's unit) | Passed |
| ORG-004 | `org_004_a_unit_moves_and_its_documents_keep_their_unit` (the move is an event; every path begins with its parent's; a unit moves with what is under it) | Passed |
| ORG-005 | `org_005_a_unit_with_an_open_document_cannot_close_and_a_closed_one_takes_nothing_new` (open hold, then none; a closed unit takes no journal, no unit under it, no document through a parent unit, no document without a location; its history stays; an open unit under it stops the close) | Passed |
| ORG-006 | `org_006_a_unit_cannot_move_under_itself_or_below` | Passed |
| ORG-012 | `org_012_a_line_belongs_to_its_documents_unit` (a line naming another unit; a unit given that does not hold a location) | Passed |
| ORG-013 | `org_013_the_root_stays` | Passed |
| The cache's freshness | `every_change_to_the_tree_raises_the_access_epoch` | Passed |
| Moved on by this task | The doors of the service role (`holds.rs`, now seventeen), the migrations and tables (`migrate.rs`, `schema.rs`: eleven migrations, twenty-two tables), the registry (`serve.rs`), the table checks (`schema.rs`: a location without a unit and money with one are refused by the table itself) | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo test -p ledger-gate --test structure --test holds -p ledgerd --test migrate --test serve -p ledger-kernel --test schema
timeout 1800 verification/M3/T1-tree-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T1-tree.red.log` (30 Nov) | Before the code: no unit command or read exists; the counts of doors, migrations and commands are short |
| `evidence/T1-tree.green.log` (30 Nov) | All pass: structure 9, holds 13, schema 9, migrate 3, serve 10 |
| `evidence/T1-check.green.log` (30 Nov) | The whole check: 273 Rust tests (the 28-day month and the 2,000 random commands among them), the crate graph, 43 guardrail tests, 33 tool tests, the secret scan, the evidence audit |

## The tests were tested

| Evidence | What it shows |
|---|---|
| `evidence/T1-tree-mutation.red.log` (30 Nov) | Fourteen breaks of the migration, each one line that keeps it valid, fourteen caught: a move under itself; the root moved; the root closed; a close with open documents; a close with open units under it; a closed unit taking a document; a location of a closed unit taking one; a line naming another unit; a unit given that does not hold the locations; the farthest unit chosen instead of the nearest; a move leaving what is under the unit behind; a line forgetting its document's unit; the access epoch not raised; money given a unit |

## What self-verification found

- **A red run thrown away.** The first capture failed because the test called a method the reply does not have, not
  because the code was missing. It was deleted with its manifest lines; the second fails for the right reason.
- **A fault in my migration, found by the older tests.** `account.add` read a field of an empty record for every
  account that is not a location: every test that adds a boundary account failed with "the record could not be read
  or written". Fixed before the green run.
- **Defence in depth, again.** A journal into a closed shop is refused twice over: by the location's unit and by the
  document's. Either check could have been switched off unseen, so before the first break run each got a case of
  its own (a document through the parent unit; a document with no location).
- **One gap, found by the breaks.** The first run caught 13 of 14: the move test moved a unit with nothing under it,
  so a move that left its children behind passed. A case was added first (a unit holding another moves); second run,
  14 of 14.
- **The design was corrected where the build settled it** (`m3-access-structure.md`, marked "as built, task 1"):
  foundation tables name their event without a foreign key, because ring 1A points to nothing above it; the kernel
  chooses a journal's unit and the gate will authorize it from the plan; `unit.open-children` and the other refusals
  of the tree; an open document is one holding an unresolved hold, because every posted journal can still move to
  `reversed`.

## Not covered

- Who may change the tree, or work in a unit: tasks 4 and 5. Every command still runs as the built-in owner.
- Units "as of" a past date: the move events allow it; no read does it yet.
- The shop world's simulator does not make its units yet (task 8); W1-001 and KER-017 run with every document at the
  root, and still pass.

## Screenshots

| Image | What it shows |
|---|---|
| `evidence/T1-tree.red.png`, `evidence/T1-tree.green.png` | The tests failing, then passing |
| `evidence/T1-tree-mutation.red.png` | The fourteen breaks, each caught |
| `evidence/T1-check.green.png` | The whole check, all passed |
