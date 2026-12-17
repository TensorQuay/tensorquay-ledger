# Verification report: M3, task 7: field classes and the access log

| | |
|---|---|
| Milestone | M3 Access and structure |
| Task | T7 of `docs/design/m3-access-structure.md` |
| Date | 30 November 2026 |
| Verdict | **Verified**: personal fields reach only a session that holds the class, even for a wrong query; every read that returns one is logged |

## What was built

- **Classes as permissions** (`migrations/0017_field_classes.sql`): a permission may be `class:<name>` (`public`,
  `internal`, `personal`, `cost`); `group:*` holds every class. The starter roles hold theirs (manager: personal and
  cost; staff: personal; accountant: cost; assistant agent: personal; back-office agent: personal and cost).
- **The personal columns are locked**: the service role cannot read `name`, `phone` or `email` of
  `kernel.party_version`; it reads `kernel.party_version_seen`, which gives them only to a session that holds
  `personal` (`foundation.holds_class`), and nulls otherwise.
- **`control.log_read`**: a read of personal data, by the session's actor, with the classes and the time.
- **`ledger-control`**: the sight carries the classes; an agent holds only those its person holds too.
- **The gate**: the session carries the classes; `record.get` reads parties in the reader's session and logs a read
  that returns a personal value.

## What it must do

| Case | Test (`crates/ledger-gate/tests/classes.rs`) | Result |
|---|---|---|
| The personal-fields cells of ACC-010 to ACC-015 | `the_personal_fields_cells_of_the_table` (owner, manager, staff see; the accountant does not, but sees the record; an assistant agent as its person; and no more than its person) | Passed |
| ACC-021 | `acc_021_sensitive_reads_are_logged` (who, which record, which classes, when; a read that returns none is not logged) | Passed |
| A wrong query | `a_wrong_query_cannot_read_a_personal_column` (the column refused to the service role; the view null for the accountant's session, the phone for the manager's) | Passed |
| Classes by permission | `a_class_is_held_by_permission` (given, taken away; an unknown class refused) | Passed |
| Moved on | The doors (`control.log_read`, `foundation.holds_class`); seventeen migrations; the party tests read through the new view, as the owner, unchanged | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo test -p ledger-gate --test classes --test parties --test holds -p ledgerd --test migrate -p ledger-kernel --test schema
timeout 2400 verification/M3/T7-classes-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T7-classes.red.log` | Before the code: the accountant sees Alice's name and phone; no read is logged; the service role reads the column; `class:` is not a permission |
| `evidence/T7-classes.green.log` | All pass |
| `evidence/T7-check.green.log` | The whole check: 318 Rust tests, 44 guardrail tests, 33 tool tests, the secret scan, the evidence audit |

## The tests were tested

| Evidence | What it shows |
|---|---|
| `evidence/T7-classes-mutation.red.log` | Eight breaks, eight caught, on the first run: the view showing the phone to anyone; every session holding every class; the service role reading the columns; a personal read logged without who; an agent holding classes its person does not; `group:*` holding no class; the session holding no class; a personal read not logged |

## What self-verification found

- **One case missing, seen before the breaks**: no test had an agent whose person lacks the class, so the rule "no
  more than its person" would have gone unchecked for classes. A case was added first (the accountant's assistant
  agent); the breaks then caught it.
- **Two edits of mine missed their anchors** after the formatter rewrapped lines; nothing was half-applied, because
  each edit writes only when all its anchors are found.
- **The design was corrected** (marked "as built, task 7"): classes are permissions; the session carries them.

## Not covered

- The `cost` class guards no field until custom fields arrive (M5; ACC-005 moved there).
- Reads of personal data through `document.get` lines (they carry the party's code, not its name) and exports
  (phase 1) are not logged: they return no personal value.

## Screenshots

| Image | What it shows |
|---|---|
| `evidence/T7-classes.red.png`, `evidence/T7-classes.green.png` | Failing, then passing |
| `evidence/T7-classes-mutation.red.png` | The eight breaks, each caught |
| `evidence/T7-check.green.png` | The whole check, all passed |
