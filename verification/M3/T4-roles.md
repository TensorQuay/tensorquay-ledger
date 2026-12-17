# Verification report: M3, task 4: roles, permissions and grants

| | |
|---|---|
| Milestone | M3 Access and structure |
| Task | T4 of `docs/design/m3-access-structure.md` |
| Date | 30 November 2026 |
| Verdict | **Verified**: every command and read is authorized by a live grant's permission; an agent may do only what it and its person both may; the event and the chain name the person an agent acted for |

## What was built

- **Roles, permissions and grants** (`migrations/0014_roles.sql`, ring 1C): `control.role` (who may hold it: a
  person, an agent, any, or the job worker), `control.permission` (a command, a read, a group or everything; a scope;
  limits; the inputs it allows), `control.role_grant` with its units and dates, `control.role_grant_unit`. Six
  starter roles and `job` are shipped with every business by a trigger; the owner holds `owner` at the root and the job
  worker `job` from the moment they are made. Four doors: `control.add_role`, `set_permission`, `grant_role`,
  `revoke_grant`; every change raises the access epoch.
- **The person an agent acted for**: `kernel.event.on_behalf_of`; the hash covers it where it is set, so every
  earlier event keeps its hash.
- **`ledger-control::authorize`**: one query for the live grants of the actor and its person; a permission must name
  the command (or read, its group, or everything) and allow the inputs it narrows; for an agent, both must hold one.
  A refusal: `forbidden`, exit 5, rule `access.not-permitted`, nothing about the inputs.
- **The gate** authorizes before it looks at the inputs, for commands and reads (`read_as`); a key replays only to
  the actor who used it (GAT-021); the event names the agent and its person; `role.add`, `permission.set`,
  `role.grant`, `role.revoke`; the read `actor.me`. Registry version `m3.4`.

## What it must do

| Case | Test (`crates/ledger-gate/tests/roles.rs`) | Result |
|---|---|---|
| The starter roles | `the_starter_roles_ship_with_every_business_and_the_owner_holds_owner` | Passed |
| ACC-017 | `acc_017_who_may_change_access` (the manager refused, nothing written; the owner's change an event) | Passed |
| ACC-016 | `acc_016_a_role_of_the_business_own_is_granted_used_revoked` (only what it allows; refused after the revoke) | Passed |
| ACC-020 | `acc_020_a_grant_has_dates` (one from tomorrow, one that ended yesterday) | Passed |
| ACC-006 | `acc_006_an_agent_has_no_more_than_its_person` (no journal; a customer, named with its person in the event; no supplier; more roles for the agent are still no more than its person; the person's own role works through its agent) | Passed |
| Who may hold a role | `a_role_for_people_is_not_granted_to_an_agent_nor_the_reverse_and_the_owner_keeps_owner` (and the built-in roles keep their permissions) | Passed |
| Reads | `reads_are_permitted_too` (staff may not read the audit trail; the accountant may; anyone may ask who they are) | Passed |
| GAT-021 (moved here from M4) | `gat_021_a_key_belongs_to_its_actor` | Passed |
| The chain | `the_chain_covers_the_person_an_agent_acted_for` (a changed `on_behalf_of` is found) | Passed |
| The cache's freshness | `every_change_to_roles_and_grants_raises_the_access_epoch` | Passed |
| Moved on by this task | `actors.rs`, ACC-023: `staff` is given a role before it acts, since an actor now does only what a role allows; the doors (`holds.rs`, now with the four of `control`), migrations (fourteen), the registry | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo test -p ledger-gate --test roles --test actors --test holds -p ledger-control
scripts/capped cargo test -p ledgerd --test migrate --test serve -p ledger-kernel --test schema
timeout 2400 verification/M3/T4-roles-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T4-roles.red.log` | Before the code: the tests do not build (no `Gate::read_as`) |
| `evidence/T4-counts.red.log` | Before the code: the doors, migrations and registry are short |
| `evidence/T4-roles.green.log`, `evidence/T4-counts.green.log` | All pass |
| `evidence/T4-check.green.log` | The whole check: 303 Rust tests (W1-001 and KER-017 among them, through `tql`, as the owner), 44 guardrail tests, 33 tool tests, the secret scan, the evidence audit |

## The tests were tested

| Evidence | What it shows |
|---|---|
| `evidence/T4-roles-mutation.red.log` | Twelve breaks, twelve caught, on the first run: an agent doing more than its person; the inputs a permission allows ignored; `group:*` naming nothing; a grant before its start counted; a revoked grant counted; a key answering another actor; changing access taken for master data; the event forgetting the agent's person; the chain check leaving the person out; a role for people granted to an agent; the owner's grant revoked; the built-in roles' permissions changed |

## What self-verification found

- **A fault in the migration, found by the first run.** Triggers on one table fire in the order of their names: the
  job worker (made by `business_ships_job_actor`) was given `job` before the roles existed. The trigger that ships
  the roles is named to fire first (`business_ships_access_roles`).
- **Two faults in my tests.** An empty list of units is not a list of codes, and PostgreSQL's own text of a time is
  not the contract's. Both corrected in the tests.
- **One check without a test, seen before the breaks**: the built-in roles keeping their permissions. A case was
  added first; the breaks then caught it.
- **A branch mistake from task 3 had left `main` tracking a deleted remote branch**, which made the first pull of this
  task refuse. Set back to `origin/main` before the task branch was made.
- **The design was corrected where the build settled it** (marked "as built, task 4"): the groups in one function
  of the gate, not in the contract; the job worker's role; who may hold a role; the built-in grants and roles.

## Not covered

- Where: a grant's units are kept, but who sees which rows, and in which unit a command may land, is task 5.
- Limits (amount, quantity, per day): task 6. Field classes: task 7.
- The cache of principals: each request still asks the database (one query to sign in, one to authorize).
- Approvals and "propose only": M4.

## Screenshots

| Image | What it shows |
|---|---|
| `evidence/T4-*.red.png`, `evidence/T4-*.green.png` | Failing, then passing |
| `evidence/T4-roles-mutation.red.png` | The twelve breaks, each caught |
| `evidence/T4-check.green.png` | The whole check, all passed |
