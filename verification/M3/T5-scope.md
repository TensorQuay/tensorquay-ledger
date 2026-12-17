# Verification report: M3, task 5: scope

| | |
|---|---|
| Milestone | M3 Access and structure |
| Task | T5 of `docs/design/m3-access-structure.md` |
| Date | 30 November 2026 |
| Verdict | **Verified**: the database shows each actor only the units its grants reach (and its own records where a role says so); a command cannot land outside the units its permission reaches |

## What was built

- **Row-level security** (`migrations/0015_scope.sql`) on documents, entries, entry lines, document lines, status
  moves and balances, for the service role: a row is seen when its unit is in the session's units, or the session
  sees everything, or, for an `own` scope, its event was the session's actor's. A location's balance follows its
  unit; money and boundary accounts belong to the whole business. The policies read only the session; with no session,
  nothing is seen. `kernel.units_written()` says where this transaction's command landed.
- **`ledger-control`**: `sight` (what a principal may see, from the permissions that let it read: everything, units
  with everything under them as the tree is now, or its own) and `authorize` now gives the `Reach` of the permission
  that let a command run; for an agent, both intersect with its person's.
- **The gate**: `Gate::session(principal)`, the transaction every command and every read of the record runs in;
  before a commit (and a preview), where the command landed must be within its reach, or `forbidden`,
  `access.not-permitted`, and nothing is written; `document.get`, `balance.list` and `state.hash` read in the reader's
  session; the job worker's search for due holds sees every unit.

## What it must do

| Case | Test (`crates/ledger-gate/tests/scope.rs`) | Result |
|---|---|---|
| ORG-001 | `org_001_a_grant_at_a_unit_reaches_everything_under_it_and_nothing_else` (and balances: a location of another unit is not there, the business's accounts are) | Passed |
| ORG-007 | `org_007_a_grant_follows_the_tree_as_it_is_now` | Passed |
| ACC-004 | `acc_004_a_wrong_query_returns_only_what_the_actor_may_see` (straight SQL in staff's session: only Bugis documents and lines; with no session, no document) | Passed |
| ACC-019 | `acc_019_own_records_only` | Passed |
| Writes | `a_command_cannot_land_outside_its_grants` (in RETAIL yes; in WHOLESALE no, nothing written; a transfer that lands at the root no; a preview no) | Passed |
| Moved on by this task | `roles.rs`: the manager's cash journal now names RETAIL, since a journal with no location lands at the root; the kernel tests' helper sets the service's own all-seeing session; the doors (`kernel.units_written` and the three readers of the session); fifteen migrations | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo test -p ledger-gate --test scope --test roles --test holds -p ledger-kernel --test functions --test schema -p ledgerd --test migrate
timeout 2400 verification/M3/T5-scope-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T5-scope.red.log` | Before the code: the tests do not build (no `Gate::session`) |
| `evidence/T5-scope.green.log` | All pass |
| `evidence/T5-check.green.log` | The whole check: 309 Rust tests (W1-001 and KER-017 among them), 44 guardrail tests, 33 tool tests, the secret scan, the evidence audit; and no test database left behind |

## The tests were tested

| Evidence | What it shows |
|---|---|
| `evidence/T5-scope-mutation.red.log` | Eight breaks, eight caught, on the first run: every unit seen; every location's balance seen; "own" meaning anyone's; a line seen whatever its entry; a command landing anywhere; every session seeing everything; what is seen stopping at a grant's own unit; where a command may land stopping there too |

## What self-verification found

- **A fault of the migration, found by the first run:** the policies run as the service role, which may run no
  function unless granted; the three readers of the session are granted (they read the session only).
- **Two tests of task 4 met the new rule and were right to:** a cash journal touches no location, so it lands at the
  root, which the manager's grant does not reach. They now name RETAIL.
- **The design was corrected where the build settled it** (marked "as built, task 5"): what a session sees comes from
  read permissions; `own` limits reading, not writing; where a command landed is read after the kernel writes and
  before the commit, so the rule of a journal's unit stays in one place, the kernel.

## Not covered

- Limits (task 6) and field classes (task 7).
- A dimension value as a scope (F-OR-4): phase 2.
- `record.get` of parties and items is not filtered by unit: master data belongs to the whole business (design, 5.3).

## Screenshots

| Image | What it shows |
|---|---|
| `evidence/T5-scope.red.png`, `evidence/T5-scope.green.png` | Failing, then passing |
| `evidence/T5-scope-mutation.red.png` | The eight breaks, each caught |
| `evidence/T5-check.green.png` | The whole check, all passed |
