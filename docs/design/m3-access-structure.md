# M3 Access and structure: detailed design and task plan

| | |
|---|---|
| Milestone | M3 Access and structure (`DEV-PLAN.md`, section 4): work packages P0-06 (access) and P0-13 (structure) |
| Builds on | M2 (`m2-kernel.md`, `../../verification/M2/SUMMARY.md`) |
| Re-read for this design | `../PRD.md` (sections 5, 7.1, 7.8, 7.9, 8, 13), `../ARCHITECTURE.md` (sections 4, 5, 8, 14), `phase-0-foundation.md` (sections 4, 5, 8, 9.5, 10, 12, 14), `DEPENDENCIES.md` (sections 3, 4, 7, 9), `test-cases/phase-0-foundation.md` (section 5), `../DEV-RULES.md` |
| Decision record | `../decisions/0006-access-and-structure.md` |
| Estimate | 2 to 3 of the lead's days (`../../verification/M1/RE-ESTIMATE.md` gave 2; this plan has eight build tasks) |
| Status | Design, written and merged before the first test of M3 (the founder, 30 November 2026) |

## 1. What M3 is for

Until now every command ran as one built-in owner, over a service that listened on this machine only. M3 gives
Ledger **who** and **where**: named actors with credentials, roles made of permissions, and the business's own
structure (a tree of organisation units, and dimensions such as channel and project), so that every write is
checked against who asks and where it lands, and every read returns only what the asker may see.

**Exit test.** The can-and-cannot table of the starter roles passes through `tql` (ACC-001, the cells of section 13.1),
and the structure cases pass (ORG-001 to ORG-013). Every earlier case still passes, run as an authenticated owner.

**Checkpoint for the founder.** A hand-check sheet (`verification/M3/HAND-CHECK.md`): five things to try by hand,
with the exact commands and what must come back.

## 2. Requirements this milestone serves

| Requirement (PRD) | What M3 builds | Cases |
|---|---|---|
| F-ID-1 Every person and agent is an actor | Actors of kind person, agent, job; codes unique in the business | ACC-023 |
| F-ID-2 Every change carries its actor | The actor comes from the credential only; events also record `on_behalf_of` | ACC-006 |
| F-RB-1 Permission = command or subject, scope, limits | Permissions on commands or command groups, with scope kinds and limits | ACC-002, ACC-016 |
| F-RB-2 Starter roles; the business adds roles | Six starter roles as data; `role.add`, `permission.set` | ACC-010 to 015, ACC-016 |
| F-RB-4 An agent never has more than its person | Effective permissions are the intersection | ACC-006, ACC-024 |
| F-OR-1 A tree of organisation units; every document in one | The tree; the unit of a document, its lines and its locations | ORG-002, ORG-012 |
| F-OR-2 A grant at a unit covers everything under it | Scope resolved from the tree as it is now | ORG-001, ORG-007 |
| F-OR-3 Dimensions and values on lines | Dimensions, values with dates, one value per dimension on a line | ORG-003, 008, 009, 010 |
| F-OR-9 The seams for a hosted service | `business_id` first in every new key; business from the session; no new table per business | EXT-001 (re-run) |
| F-AG-6 An agent cannot approve | Approval commands refused to agents (the commands arrive in M4) | ACC-007 (M4) |
| F-AG-7 The agent acts for one person | `principal` on the agent; both named in the event | ACC-006 |
| F-CL-4 Exit codes | Not permitted is exit 5, with nothing written | ACC-001 |
| NFR Security, Privacy | Hashed, expiring, revocable credentials; row-level security; personal fields hidden by class; reads of personal data logged | ACC-003, 004, 021, 022 |

## 3. In and out

| In M3 | Not in M3, and where it comes |
|---|---|
| Actors (person, agent, job), disable; credentials issued, revoked, expiring | Single sign-on and one person in several businesses: phase 2 and 3 |
| Roles, permissions, grants with dates and scope; six starter roles | Approvals and held commands: M4. Dimension values as an access scope (F-OR-4): phase 2 |
| Scope enforced twice: the gate on writes, row-level security on reads | Isolation between businesses in one database: M11 (ACC-008) |
| Limits per command (amount, quantity) and per day (count), counted from events | Limits in rules with conditions: M5 |
| Field classes `personal` (core party fields) and `public`; reads of personal data logged | Class `cost` on custom fields: M5, with the data dictionary |
| The organisation tree; unit on accounts that are locations, documents and entry lines | Units as of a past date from versions: later; the move events already allow it |
| Dimensions with own-list values, dated, closable; values on entry and document lines | Values drawn from records (a project as a record): M5/M7 |

**Cases moved, with the reason** (the catalogue is changed in the same pull request):

| Case | From | To | Why |
|---|---|---|---|
| ACC-005 A hidden cost field | M3 | M5 | The `cost` class needs custom fields (P0-08); no core field is a cost |
| ACC-007 An agent cannot approve | M3 | M4 | There is nothing to approve until held commands exist. M3 already refuses approval commands to agents by kind |
| ACC-018 Approval above one's limit | M3 | M4 | The same |
| The approval cells of ACC-010, 011, 014, 015; "fields only" (ACC-011); "propose only" (ACC-015) | M3 | M4, M5 | The commands they test arrive there |
| GAT-021 A repeated key from another actor | M4 | M3 | It needs actors, which arrive here; the gate's replay check gains the actor in task 4 |

## 4. Architecture: modules and their dependencies

### 4.1 Crates

M3 creates the crate `ledger-control`, ring 1C of `DEPENDENCIES.md`, section 4. Its row there already exists; the
graph check (DEP-001) keeps it honest.

```mermaid
flowchart TB
  TQL["tql"] --> API["ledger-api: the contract"]
  D["ledgerd: HTTP, auth middleware, job worker"] --> G["ledger-gate: pipeline, registry"]
  G --> C["ledger-control (NEW, ring 1C): authenticate, authorize, scope, limits, field classes, access cache"]
  G --> K["ledger-kernel (rings 1A, 1B): pools, roles, testing; structure readers"]
  C --> K
  C --> API
  G --> API
  K --> API
  SIM["ledger-sim: drives tql only"] -.-> TQL
```

| Crate | M3 adds | May depend on |
|---|---|---|
| `ledger-api` | Error code `forbidden` already exists. *As built, task 4: no `CommandInfo.group`; the groups live in one function of the gate, `group_of`, so the contract did not change; a name in no group is covered only by `group:*`* | Nothing |
| `ledger-kernel` | `structure::OrgTree` (the tree as read from `foundation.org_unit`), session setting names | `ledger-api` |
| `ledger-control` | `Authenticator`, `Authorizer`, `ScopeResolver`, `LimitCounter`, `FieldClasses`, `AccessCache`, `Session` | `ledger-kernel`, `ledger-api` |
| `ledger-gate` | Takes a `Principal` on every run and read; asks control before planning; sets the session | `ledger-control`, `ledger-kernel`, `ledger-api` |
| `ledgerd` | Reads the bearer credential; `init` makes the root unit, the starter roles and the owner's first credential | Everything but `tql` and `ledger-sim` |
| `tql` | Sends the credential from a file or the environment; never prints it | `ledger-api` |
| `ledger-sim` | The shop world gets its units, dimensions and actors, made through `tql` | Nothing |

### 4.2 The rings in the database

| Ring | Schema | M3 tables | Written by |
|---|---|---|---|
| 1A Identity and structure | `foundation` | `actor` (extended), `credential`, `org_unit`, `dimension`, `dimension_value`, `access_epoch` | Kernel functions (they also append the event) |
| 1B Kernel | `kernel` | `account.org_unit_id`; `document.org_unit_id`; `entry.org_unit_id`; `entry_line.org_unit_id`, `entry_line.dims`; `document_line.dims`; `event.on_behalf_of` | Kernel functions |
| 1C Control | `control` (NEW) | `role`, `permission`, `role_grant`, `role_grant_unit`, `access_log` | Control functions |

**The kernel stays free of policy.** It validates structure (the unit exists and is open; a line's unit is its
document's; a dimension value exists, is open and is in its dates; one value per dimension). It never asks who may
do it. Control decides who may; the kernel decides what is well formed. A fault in control can refuse a good command;
it cannot unbalance an entry or put a line in a closed unit.

**Row-level security without an upward dependency.** The policies on kernel tables read only the session (set by
the gate for one transaction) through functions of `foundation`. They never read `control`. The gate asks control
which units the actor sees, and writes that list into the session.

### 4.3 Classes and traits

```mermaid
classDiagram
  namespace ledger_control {
    class Authenticator {
      +authenticate(bearer, tx) Principal
    }
    class CredentialStore {
      <<interface>>
      +verify(credential_id, digest, tx) ActorRow
    }
    class Principal {
      +actor
      +kind
      +on_behalf_of
      +grants
      +epoch
    }
    class Authorizer {
      +authorize(principal, command, target, now) Decision
      +may_read(principal, read) Decision
    }
    class ScopeResolver {
      <<interface>>
      +units_seen(principal, tree) UnitSet
      +covers(scope, unit) bool
    }
    class LimitCounter {
      +check(principal, command, inputs, tx) Decision
    }
    class FieldClasses {
      +classes(principal) ClassSet
    }
    class AccessCache {
      +get(credential_id, epoch) Principal
      +put(principal)
    }
    class Session {
      +apply(tx, principal, units, classes)
    }
  }
  namespace ledger_kernel {
    class OrgTree {
      +subtree(unit) UnitSet
      +common_ancestor(units) Unit
      +is_open(unit) bool
    }
  }
  namespace ledger_gate {
    class Gate {
      +run(principal, command, request, key, dry_run) Reply
      +read(principal, name, inputs) Reply
    }
    class TargetUnit {
      <<interface>>
      +unit_of(command, inputs, tree, tx) Target
    }
  }
  Gate --> Authorizer
  Gate --> LimitCounter
  Gate --> Session
  Gate --> TargetUnit
  Gate ..> Principal : receives
  Authenticator --> CredentialStore
  Authenticator --> AccessCache
  Authorizer --> ScopeResolver
  ScopeResolver --> OrgTree
  TargetUnit --> OrgTree
  Session --> FieldClasses
```

| Seam (trait) | Implemented now by | Open to, later, without changing the gate |
|---|---|---|
| `CredentialStore` | Bearer credentials in `foundation.credential` | Single sign-on (F-ID-3): a store that trusts a provider's token and maps it to an actor |
| `ScopeResolver` | Scope kinds `all`, `unit`, `location`, `own` | `dimension` (F-OR-4): one more resolver |
| `TargetUnit` | Per command group: the business, a unit named in the inputs, or the unit of a document's locations | A module's own documents (M8) declare their own |
| `LimitCounter` | Amount and quantity per command, count per day | Count per week or month: a new period, not new code paths |

## 5. Data design

### 5.1 Entity relationships

```mermaid
erDiagram
  BUSINESS ||--o{ ACTOR : has
  BUSINESS ||--|| ACCESS_EPOCH : versions_access
  ACTOR ||--o{ CREDENTIAL : signs_in_with
  ACTOR |o--o{ ACTOR : works_for
  ACTOR ||--o{ ROLE_GRANT : holds
  ROLE ||--o{ PERMISSION : has
  ROLE ||--o{ ROLE_GRANT : granted_as
  ROLE_GRANT ||--o{ ROLE_GRANT_UNIT : scoped_to
  ORG_UNIT ||--o{ ROLE_GRANT_UNIT : covers
  ORG_UNIT |o--o{ ORG_UNIT : contains
  ORG_UNIT ||--o{ ACCOUNT : runs_location
  ORG_UNIT ||--o{ DOCUMENT : owns
  ORG_UNIT ||--o{ ENTRY_LINE : booked_to
  DIMENSION ||--o{ DIMENSION_VALUE : has
  DIMENSION_VALUE |o--o{ DIMENSION_VALUE : parent_of
  ACTOR ||--o{ EVENT : makes
  ACTOR |o--o{ EVENT : on_behalf_of
  ACTOR ||--o{ ACCESS_LOG : read_by
  ACTOR {
    uuid business_id PK
    uuid id PK
    text code UK
    text kind "person agent job"
    text display_name
    uuid principal_id FK "agents only"
    text status "active disabled"
  }
  CREDENTIAL {
    uuid business_id PK
    uuid id PK
    uuid actor_id FK
    bytea secret_digest "sha256, never selectable by ledger_app"
    text label
    timestamptz expires_at
    timestamptz revoked_at
  }
  ORG_UNIT {
    uuid business_id PK
    uuid id PK
    text code UK
    text kind
    text name
    uuid parent_id FK "null only for the root"
    text path "ids from the root, slash separated"
    text status "open closed"
  }
  DIMENSION {
    uuid business_id PK
    text code PK
    text name
    text applies_to "documents entries both"
    text status "active retired"
  }
  DIMENSION_VALUE {
    uuid business_id PK
    text dimension_code PK
    text code PK "immutable"
    text name
    text parent_code FK
    date valid_from
    date valid_to
    text status "open closed"
  }
  ROLE {
    uuid business_id PK
    text code PK
    text name
    text origin "core pack business"
  }
  PERMISSION {
    uuid business_id PK
    uuid id PK
    text role_code FK
    text resource "command:x or group:y or read:z"
    text scope_kind "all unit location own"
    jsonb limits
    jsonb allowed_inputs
  }
  ROLE_GRANT {
    uuid business_id PK
    uuid id PK
    uuid actor_id FK
    text role_code FK
    timestamptz valid_from
    timestamptz valid_to
    timestamptz revoked_at
  }
  ROLE_GRANT_UNIT {
    uuid business_id PK
    uuid grant_id PK
    uuid org_unit_id PK
  }
  ACCESS_LOG {
    uuid business_id PK
    bigint seq PK
    uuid actor_id FK "null for a failed sign-in"
    text what "sign-in-failed read-personal"
    text subject
    text field_classes
    timestamptz at
  }
  ACCESS_EPOCH {
    uuid business_id PK
    bigint value
  }
```

### 5.2 Tables, keys and constraints

Every new table carries `business_id` first in its primary key and in every unique key (EXT-001). Tables of
`kernel` and `control` carry `created_event_id` with a deferred foreign key to the event, as the kernel's tables do.
Tables of `foundation` (ring 1A) keep the id of the event that made them **without** a foreign key: ring 1A points to
nothing above it (DEP-002). *(As built, task 1.)*

| Table | Constraints worth naming |
|---|---|
| `foundation.actor` (extended) | `kind in (person, agent, job)`; `principal_id` is set exactly when `kind = agent`, and points to a person; `status in (active, disabled)`, moves only from active to disabled |
| `foundation.credential` | `secret_digest` 32 bytes; `revoked_at` set once; `ledger_app` has no column privilege on `secret_digest`. Verified only by `foundation.verify_credential(id, digest)` |
| `foundation.org_unit` | One root per business (unique partial index on `business_id where parent_id is null`), made by a trigger with the business, with no event; every other unit names its event; `code` unique, upper-case; `path` begins with the parent's path; no cycle (checked by the move function, ORG-006); `status in (open, closed)` |
| `foundation.dimension` | `code` lower-case; `applies_to in (documents, entries, both)`; `status in (active, retired)` |
| `foundation.dimension_value` | Key (`business_id`, `dimension_code`, `code`); `valid_from <= valid_to`; `code` never changes |
| `foundation.access_epoch` | One row per business; `value` rises by one in every transaction that changes an actor, a credential, a role, a permission, a grant or the tree |
| `control.role` | `code` lower-case; `origin in (core, pack, business)`; core roles cannot be removed |
| `control.permission` | `resource` is `command:<name>`, `group:<name>` or `read:<name>`; `scope_kind in (all, unit, location, own)`; `limits` keys `amount_minor`, `currency`, `quantity`, `per_day` only |
| `control.role_grant` (`grant` is a reserved word) | `valid_from < valid_to` when both set; `revoked_at` set once; at least one `role_grant_unit` when the role has a permission of scope `unit` |
| `control.access_log` | Append-only (statement triggers refuse `UPDATE`, `DELETE`, `TRUNCATE`, as for the event); `seq` per business |
| `kernel.account.org_unit_id` | Required for quantity accounts (a location belongs to a unit); null for money and boundary accounts, which belong to the business as a whole |
| `kernel.document.org_unit_id` | Required. The unit must be open when the document is made |
| `kernel.entry.org_unit_id`, `kernel.entry_line.org_unit_id` | Required, and equal to the document's (ORG-012) |
| `kernel.entry_line.dims`, `kernel.document_line.dims` | A JSON object of `dimension_code: value_code`, at most one value per dimension (ORG-009), each value open and valid on the effective date (the business's own day), its dimension active and applying to that kind of line (ORG-003, 008, 010). Checked by the kernel when a new document's lines are written; lines are never changed after. A reversal and the post of a hold take the dims of the lines they answer, by trigger, so a value closed since does not stop a correction *(as built, task 2)* |
| `kernel.event.on_behalf_of` | The person an agent acted for; null otherwise |

**Existing data.** Migration 0011 makes a root unit `ROOT` for a business that has none, and gives every existing
document, entry and line that unit, then makes the columns required. Quantity accounts get `ROOT`.

**The hash chain** gains `on_behalf_of` only where it is set: the hashed text is unchanged for every event without
it, so the chain of every existing database still verifies (EVT-010 re-run on an M2 database).

### 5.3 Row-level security

| Table | Policy for `ledger_app` (all policies also require `business_id = foundation.current_business()`) |
|---|---|
| `kernel.document`, `kernel.entry`, `kernel.entry_line` | `foundation.sees_unit(org_unit_id)`, or the scope is `own` and the record was made by the session's actor |
| `kernel.document_line`, `kernel.document_status` | Through their document |
| `kernel.balance` | The account belongs to no unit, or `foundation.sees_unit` of the account's unit |
| Parties, items, variants, accounts | No row filter: master data belongs to the whole business. Personal columns are hidden by class (5.4) |
| `kernel.event` | No row filter; reading the event feed and the audit is a permission of its own (Owner, Accountant) |
| `foundation.*`, `control.*` | Readable to `ledger_app`, except `credential.secret_digest` |

`foundation.sees_unit(unit)` is true when the session's scope is `all`, or the unit is in the session's list of
units. The list is set by the gate for the transaction: every unit under any unit of the actor's live grants, as
the tree is now (ORG-007). **When nothing is set, nothing is seen.**

*As built, task 5:* what a session sees comes from the permissions that let it read the record (`group:*`,
`journal-read`, `master-data-read`, `audit`, `read:<name>`): everything if one is scoped `all`; its own records where
one is scoped `own`; else the units of those grants and everything under them; for an agent, only what it and its
person both see. The policies read the session through three small functions the service role may run, and the
business test never fails (an unset session sees nothing instead of raising). Where a command landed is read before
the commit by `kernel.units_written()` (the units of the entries and status moves of this transaction's event) and
checked against where the permission that let it run reaches; `own` limits what is read, not where one may write.
The job worker's own search for due holds uses a session that sees every unit.

**One sight for every kind of record** (found in M8): it is the widest of the read permissions, so `master-data-read` at
`all` beside `journal-read` at a location shows every unit's documents. Master data has no row filter, so its scope gives
nothing and can only widen the rest: both are given at the same scope. No role shipped breaks this (a test reads them all),
and `permission.set` warns of one that does. **Later:** a sight per kind of record, so that the two can't meet.

The kernel functions run as `ledger_owner`, the tables' owner, so they see every row: an invariant (the last pair on
the shelf) must be judged on the whole truth, never on the part one actor may see.

*As built, M8 (a fix after task 8b-4):* a document a command names is the exception. The landing is checked only once
the command is done, so a command refused before it wrote could tell of a document its actor may not see, and a role
scoped `own` could act on another actor's. The lookups by number or key of a sale, an invoice, a quote, a refund and a
payment, and the stock module's of a transfer and a count, now find a document only where the session sees it
(`kernel.in_reach`, migration 0070: the document policy's own test), and answer otherwise word for word as for a
document that does not exist. So to refund, exchange or pay against a document one must be able to read it: a role with
a write permission at a unit and no read permission there finds nothing. A transfer is also in reach at the unit it
goes to, whose work its arrival is.

The journal's commands do the same since migration 0071. `document.move` finds a document by the same test. `hold.post`
and `hold.void` find a hold by its unit, or as its actor's own; the built-in job finds every hold to void it (it voids
those past their time, and the core gives it no read), not to post it. `event.reverse` finds an event when the session
sees **every** unit it touched: its entries', its documents', and the locations' its lines move, since a move from one
shop to another is the sending shop's document and undoing it changes both. The transit location does not count: goods on
their way belong to the shop that sent them. An event that touched no unit belongs to no shop and answers as before.
`kernel.in_reach` says no unless it is yes: an unknown is not in reach.

**Where a command lands is asked first** (migration 0072). A location is named by its code, and a refusal could tell
what it holds. The gate asks a handler for the units its inputs alone name (`Handler::lands_first`), before anything
there is locked or read, and answers as it does after the command, where it asks again of what was written:
- a location: the module's own rule (`mod_stock.landing`, `mod_sales.landing`); an entry's accounts and unit:
  `kernel.entry_lands`, which `kernel.unit_for_entry` uses too; a unit named by the tree's commands: that unit;
- never the document a command names: its lookup says that it does not exist, and the early answer would tell it apart.

Every path runs commands through the one function that asks: a preview, a file of commands, an import's rows, a
follow-up, and a held command when it is approved. `variant.close` names a location that still holds the variant only
if the session sees it.

**A request is found** by who proposed it, by the person it was proposed for, and by whoever's permission for the
command they use (`approval.get`, `.approve`, `.reject`) reaches every unit it lands in; one that lands in no unit, by
whoever holds that permission. **A task is found** (`task.list`, `task.close`) by who sees the locations it names and
reaches the event that caused it; one that names neither belongs to the whole business (`control.task_in_reach`).

**What row-level security is for, and what it is not.** It makes a wrong query in the service return only what the
actor may see (ACC-004). It does not defend against a service that is itself taken over: `ledger_app` sets its own
session. That attack is answered by the kernel's invariants, the hash chain and the absence of write privileges
(`phase-0-foundation.md`, section 14), and between businesses by M11's forced isolation.

### 5.4 Field classes

| Class | Fields in M3 | Who holds it (starter roles) |
|---|---|---|
| `public` | Everything not classed | Everyone |
| `personal` | `party_version.name`, `phone`, `email` | Owner, Manager, Staff, and agents as their person |
| `cost` | None until custom fields (M5) | Owner, Manager, Accountant |

`ledger_app` loses its column privilege on the personal columns. Reads go through the view
`kernel.party_version_seen`, owned by `ledger_owner`, which returns them only when `foundation.holds_class('personal')`
is true for the session, and nulls otherwise. When the gate returns a personal value, it writes one `access_log` row
(who, which record, which classes, when) in the same transaction (ACC-021).

*As built, task 7:* a role holds a class by a permission `class:<name>` (`public`, `internal`, `personal`, `cost`),
and `group:*` holds every class; the starter roles get theirs from the table above, and a business may give or take
them with `permission.set`. The session carries the classes (`ledger.classes`); for an agent, only those its person
holds too. `record.get` reads in the reader's session and logs a read that returns a personal value through
`control.log_read`, which takes the actor from the session.

## 6. Service layer

### 6.1 The pipeline of a command, with access

Steps marked **new** are M3's; the rest are M1's and M2's.

1. **new: Authenticate.** `ledgerd` reads `Authorization: Bearer <credential>`. No header, a malformed one, an
   unknown, revoked or expired credential, or a disabled actor: `forbidden`, exit 5, with the same message for each
   and no facts (ACC-009). A failed attempt writes an `access_log` row (ACC-022).
2. Find the command in the registry.
3. **new: Authorize the command.** The principal holds a permission whose resource is this command, its group or
   `group:*`, in a live grant. For an agent, its person must hold it too. Approval commands are refused to agents by
   kind. A refusal says only that the actor may not run the command: nothing about its inputs (GAT-020).
4. Validate the inputs.
5. Replay check: the same key **from the same actor** with the same inputs returns the stored result; from another
   actor, `conflict` (GAT-021, moved here).
6. **new: Find the target unit** (`TargetUnit`). For a command about the tree, the unit it names. For a journal, the
   kernel chooses (`kernel.unit_for_entry`): the unit in the inputs, else the nearest unit holding every location the
   lines touch, else the root (ORG-002); the gate reads the chosen unit from the plan, before the commit, and
   authorizes it there, so the rule lives in one place. *(As built, task 1; the scope check itself is task 5.)*
   Business-wide commands (master data) have no unit.
7. **new: Authorize scope**: some grant holding the permission covers the target unit. **Limits**: amount and
   quantity of this command, and the count of this actor's commands of this permission today, counted from events,
   reversed ones included (ACC-002). The count takes a transaction lock per actor and permission first, so two
   commands at once cannot both be the tenth.
8. Open the transaction; **new: set the session**: business, actor, scope (`all` or the unit list), `own`, classes.
9. The handler calls the kernel functions, passing the target unit; the kernel validates structure and writes.
10. Dry run: undo and show. Commit: write the event last, with `actor` and `on_behalf_of`, and commit.

### 6.2 Caching

| Cache | Where | Key | Kept fresh by |
|---|---|---|---|
| The registry | Inside `ledgerd`, built at start | The registry version | Code: it changes only with a release |
| Principals: actor, kind, person, status, credential expiry, live grants with their windows and limits, the resolved unit list, the classes. *As built, task 3: not cached yet; each request checks its credential with one query. The cache comes with the grants (task 4), when a principal costs more than one row to build. As built, task 9: not built in M3. Each request asks the database: one query to sign in, one to authorize, and row-level security resolves the units in the same transaction. The epoch is raised by every change and tested, so the cache can be added without changing any answer; it is M4's first task, behind a test that a revoke takes effect on the next request with the cache on* | Inside `ledgerd`, at most 1,000 entries, least recently used out | The credential id | **The access epoch.** Each command and read reads `foundation.access_epoch` inside its own transaction; an entry made under another epoch is rebuilt before use. Every change to access or to the tree raises the epoch in the change's own transaction, so a revoke takes effect on the very next command (ACC-016) |
| Time windows | Evaluated on every request against the database clock | | A credential past `expires_at`, a grant before `valid_from` or after `valid_to` fails at once without any change to the epoch (ACC-003, ACC-020) |
| The organisation tree | Inside `ledgerd`, with the principals | The business | The same epoch |
| Dimensions | Not cached | | Checked by the kernel at write time |
| Failed credentials | Never cached | | So that a credential issued a moment later works at once |

No cache outside the process: there is one `ledgerd`. A hosted service later may add a shared cache (DEPENDENCIES.md,
section 8); the epoch is what it would key on.

### 6.3 Transactions and concurrency

| Situation | What happens |
|---|---|
| A grant is revoked while the actor's command runs | The command read the epoch at its start; it finishes under the old grant. The next command sees the new epoch |
| Two commands of one actor race for the tenth journal of the day | The count takes `pg_advisory_xact_lock(business, actor, permission)`: the second waits, then counts ten and is refused |
| A unit is moved while a document is posted into it | The document keeps the unit it was posted in (ORG-004); the move and the post are ordered by the unit row's lock |
| A unit is closed while a document is posted into it | `unit.close` locks the unit row and checks for open documents; `create_document` takes a share lock on the unit row and checks it is open. One waits for the other |
| A credential is revoked between authentication and the transaction | The epoch read inside the transaction differs; the principal is rebuilt and the revoked credential fails |

### 6.4 The API

**HTTP.** Every path under `/v1` except `/v1/health` needs `Authorization: Bearer <credential>`. A refusal for
access is HTTP 403 with error code `forbidden`, as every other refusal keeps its own code. `ledgerd` still listens
on this machine only: until TLS arrives (phase 1, with the installer), a credential must not cross a network.

**The credential.** `tqk1_<credential id, 32 hex>_<secret, 64 hex>`: 256 random bits of secret, from the operating
system (`ledger-control`). The database keeps SHA-256 of the secret only, and computes it itself: the service sends
the secret to `foundation.verify_credential` and never handles a digest *(as built, task 3)*. The full credential is
shown once, in the reply of `credential.issue` (never in the event, never replayed, never in a preview, never logged).
`scripts/scan-secrets` learns the pattern, so one can never be committed.

**`tql`** reads the credential from `LEDGER_CREDENTIAL`, else from the file named by `LEDGER_CREDENTIAL_FILE`, else
from `~/.config/tql/credential`, which must not be readable by others. It never prints it.

**`ledgerd init`** makes the business, its root unit `ROOT`, the starter roles, the actors `owner` and `job`, the
owner's grant of role `owner` at the root, and the owner's first credential, written to the file named by
`--credential-file` with mode 0600, and never to the output. *As built, task 3:* the credential is issued through the
gate (an event of the owner) and only when `--credential-file` names a file that does not exist yet; `ledgerd
credential reset-owner --credential-file <path>`, run with the database owner's settings, issues a new one for an
owner who lost theirs. In the same process, `Gate::run` acts as the built-in owner (the service's own work, and
tests); everything from outside is authenticated and runs as its principal (`Gate::run_as`).

**Commands added** (all through the gate, each one event)

| Command | Inputs | Group | Target unit |
|---|---|---|---|
| `unit.add` | `code`, `name`, `kind`, `under` | configuration | `under` |
| `unit.update` | `unit`, `name`, `kind` | configuration | `unit` |
| `unit.move` | `unit`, `under` | configuration | both the unit and `under` |
| `unit.close` | `unit` | configuration | `unit` |
| `unit.open` (M8) | `unit` | configuration | `unit` |
| `dimension.define` | `code`, `name`, `applies_to` | configuration | business |
| `dimension.retire` | `dimension` | configuration | business |
| `dimvalue.add` | `dimension`, `code`, `name`, `under`, `valid_from`, `valid_to` | configuration | business |
| `dimvalue.update` | `dimension`, `code`, `name`, `valid_from`, `valid_to` | configuration | business |
| `dimvalue.close` | `dimension`, `code` | configuration | business |
| `actor.add` | `code`, `kind`, `display_name`, `for` (an agent's person) | access | business |
| `actor.disable` | `actor` | access | business |
| `credential.issue` | `actor`, `label`, `expires_at` | access | business |
| `credential.revoke` | `credential` | access | business |
| `role.add` | `code`, `name` | access | business |
| `permission.set` | `role`, `resource`, `scope`, `limits`, `allowed_inputs`, or `remove` | access | business |
| `role.grant` | `actor`, `role`, `units`, `valid_from`, `valid_to` | access | business |
| `role.revoke` | `grant` | access | business |

**Changed:** `account.add` takes `unit` (quantity accounts; default `ROOT`); `journal.post` takes `unit`, and
`dims` on each line.

**Reads added:** `actor.me` (who am I, for whom, which roles where, which classes: the first thing an agent should
ask), `unit.list` (the tree, as the actor may see it) and `dimension.list` (every dimension and its values).
`document.get` also shows the document's lines, each with its dims. *(As built, task 2.)*

**The contract gains a kind of input, `date`**: a calendar day such as 2026-12-01, for the days a dimension value
may be used. A time would have needed a moment and an offset for what is only a day. *(As built, task 2.)*

**Errors and rule names**

| Case | Code, exit | Rule |
|---|---|---|
| No or bad credential, disabled actor, dead grant | `forbidden`, 5 | none, no facts |
| May not run the command, or not at that unit | `forbidden`, 5 | `access.not-permitted` |
| Over a limit | `forbidden`, 5 | `access.limit-amount`, `access.limit-quantity`, `access.limit-per-day` |
| Unit moved under itself or below | `refused`, 2 | `unit.no-cycle` |
| A unit closed with an open unit under it | `refused`, 2 | `unit.open-children` |
| The root closed or moved | `refused`, 2 | `unit.root` |
| A unit closed with open documents, or a hold on one of its locations | `refused`, 2 | `unit.open-documents` |
| A unit closed with goods in it (M8) | `refused`, 2 | `unit.goods` |
| A unit closed while counted, or with goods on their way to it (M8, the stock module) | `refused`, 2 | `unit.open-count`, `unit.goods-coming` |
| A document in a closed unit; any entry touching a location of a closed unit, a reversal too (M8); goods sent to one; a unit or a location added under a closed unit | `refused`, 2 | `unit.closed` |
| A unit given that does not hold every location the lines touch; a money or boundary account given a unit | `invalid`, 4 | none |
| An unknown, closed, out-of-date or retired dimension value; two values of one dimension; a line's unit not its document's | `invalid`, 4 | none; `facts.field` names the line and dimension |

An open document, until documents of trade bring statuses of their own (M8), is one that holds a hold not yet
resolved. *(As built, task 1: every posted journal can still move to `reversed`, so "a status with a move out of it"
would have counted every journal as open.)*

## 7. Sequences

### 7.1 A command, authenticated and scoped

```mermaid
sequenceDiagram
  participant T as tql (mgr)
  participant D as ledgerd
  participant A as Authenticator
  participant Z as Authorizer and limits
  participant G as Gate
  participant P as PostgreSQL
  T->>D: POST /v1/commands/journal.post, Bearer tqk1_...
  D->>A: authenticate(credential)
  A->>P: access epoch, verify_credential(id, sha256(secret)) if not cached
  P-->>A: actor mgr, active, epoch 41
  A-->>D: Principal(mgr, grants: manager at RETAIL)
  D->>G: run(principal, journal.post, inputs, key)
  G->>Z: may mgr run journal.post at all
  Z-->>G: yes
  G->>G: validate, replay check by key and actor
  G->>G: target unit: LOC-BUGIS is in SHOP-BUGIS
  G->>Z: does a grant cover SHOP-BUGIS, within the limits today
  Z->>P: count today's journals of mgr, under an advisory lock
  Z-->>G: yes, 3 of 10, 450.00 of 2,000.00
  G->>P: begin, set business, actor, units RETAIL and below, classes
  G->>P: kernel.post_entry with unit SHOP-BUGIS and dims
  P-->>G: written, the kernel checked the unit is open and the dims valid
  G->>P: append_event(actor mgr), commit
  G-->>T: ok, exit 0
```

### 7.2 An agent acting for its person

```mermaid
sequenceDiagram
  participant AG as Agent gateway (agent-a for staff)
  participant D as ledgerd
  participant Z as Authorizer
  participant P as PostgreSQL
  AG->>D: party.add, Bearer of agent-a
  D->>Z: agent-a may add customers, and staff, its person, may too
  Z-->>D: yes: the intersection allows party.add with roles [customer]
  D->>P: kernel.add_record, append_event(actor agent-a, on_behalf_of staff)
  D-->>AG: ok
  AG->>D: journal.post, Bearer of agent-a
  D->>Z: agent-a may not post journals
  Z-->>D: no
  D-->>AG: forbidden, exit 5, nothing written
```

### 7.3 A read under row-level security, with a personal field

```mermaid
sequenceDiagram
  participant S as tql (acct)
  participant G as Gate
  participant P as PostgreSQL
  S->>G: record.get party P-ALICE
  G->>P: begin read only, set business, actor acct, scope all, classes public and cost
  G->>P: select from kernel.party_version_seen
  P-->>G: name, phone, email are null: acct holds no personal class
  G-->>S: P-ALICE without her name and phone
  Note over G,P: mgr asks the same: the values come back, and one access_log row is written in the same transaction
```

### 7.4 A unit moves, and a grant follows the tree

```mermaid
sequenceDiagram
  participant O as tql (owner)
  participant G as Gate
  participant K as Kernel functions
  participant P as PostgreSQL
  O->>G: unit move SHOP-BUGIS --under WHOLESALE
  G->>K: kernel.move_unit
  K->>P: lock the unit, refuse if WHOLESALE is SHOP-BUGIS or under it
  K->>P: rewrite the path of SHOP-BUGIS and everything under it, raise the access epoch
  G->>P: append_event, commit
  Note over P: documents keep org_unit_id SHOP-BUGIS: their unit did not change, only where it sits
  Note over G: next request by mgr (RETAIL): new epoch, units re-resolved, SHOP-BUGIS is no longer under RETAIL
```

### 7.5 A credential, issued and first used

```mermaid
sequenceDiagram
  participant O as tql (owner)
  participant G as Gate
  participant P as PostgreSQL
  participant S as tql (staff)
  O->>G: credential issue --actor staff --expires 2027-03-01
  G->>G: 256 random bits, digest = sha256(secret)
  G->>P: foundation.add_credential(staff, digest, expiry), raise the epoch, event without the secret
  G-->>O: tqk1_<id>_<secret>, shown once
  O-->>S: handed over outside Ledger
  S->>G: any command, Bearer tqk1_<id>_<secret>
  G->>P: verify_credential(id, sha256(secret)): staff, active, not expired
```

## 8. States

```mermaid
stateDiagram-v2
  direction LR
  state Actor {
    [*] --> Active : actor.add
    Active --> Disabled : actor.disable
    Disabled --> [*]
  }
  state Credential {
    [*] --> Issued : credential.issue
    Issued --> Revoked : credential.revoke
    Issued --> Expired : past expires_at
    Revoked --> [*]
    Expired --> [*]
  }
```

```mermaid
stateDiagram-v2
  direction LR
  state Grant {
    [*] --> NotYet : role.grant from a later date
    [*] --> Live : role.grant from now
    NotYet --> Live : valid_from reached
    Live --> Ended : valid_to passed
    Live --> Revoked : role.revoke
    NotYet --> Revoked : role.revoke
    Ended --> [*]
    Revoked --> [*]
  }
```

```mermaid
stateDiagram-v2
  direction LR
  state OrgUnit {
    [*] --> Open : unit.add
    Open --> Open : unit.update, unit.move
    Open --> Closed : unit.close, with no open documents
    Closed --> [*]
  }
  state DimensionValue {
    [*] --> OpenValue : dimvalue.add
    OpenValue --> OpenValue : dimvalue.update, name and dates
    OpenValue --> ClosedValue : dimvalue.close
    ClosedValue --> [*]
  }
```

- A disabled actor's earlier events still name it (ACC-023). An agent whose person is disabled is refused too
  (ACC-024): the intersection with a disabled person is empty.
- The root unit is never closed or moved (ORG-013). A closed unit keeps its history and takes no new document.
- A value is usable on a line only while it is open, its dimension is active, and the line's effective date is
  inside its dates (ORG-008). A retired dimension still shows on old lines (ORG-010).

## 9. Design principles, applied

| Principle | How M3 keeps it |
|---|---|
| **Modular** | Access and structure are their own crate and their own schema; the gate asks them through four small traits |
| **Decoupled by rings** | Kernel (1B) knows the tree and the dimensions (1A) but never a role (1C). Row-level policies read the session, not `control`. A fault in control can only refuse |
| **Open for extension, closed for change** | Roles, permissions, units, unit kinds, dimensions and values are data, added by commands. A new command needs no new permission rows when its group is granted. New scope kinds, credential stores and limit periods are new implementations of existing traits. Rules about who (approvals, separation of duties) arrive in M4 and M5 as data on the same permissions |
| **One door** | Every change to access and structure is a command with an event; nothing is configured by SQL |
| **Least privilege** | Starter roles grant groups narrowly; agents get the intersection; `ledger_app` cannot read credential digests or personal columns |
| **Fail closed** | No session, no rows. No credential, nothing. A cache entry from another epoch is not used |
| **Exact and repeatable** | Limits count committed events, so the same history gives the same answer on every run |

## 10. Starter roles and permission groups

**Groups** (*as built, task 4:* one function of the gate, `group_of`, says each command's group; a name in no group
is covered only by `group:*`)

| Group | Commands and reads |
|---|---|
| `master-data` | `account.add`, `item.add`, `item.update`, `variant.add`, `variant.close`, `party.add`, `party.update`, `party.merge`, `externalid.map` |
| `master-data-read` | `record.get`, `unit.list` |
| `journal` | `journal.post`, `hold.post`, `hold.void`, `event.reverse`, `document.move` |
| `journal-read` | `balance.list`, `document.get`, `state.hash` |
| `configuration` | `unit.*`, `dimension.*`, `dimvalue.*` (fields join in M5) |
| `access` | `actor.*`, `credential.*`, `role.*`, `permission.set` |
| `audit` | `event.list`, `audit.verify` |
| `privacy` | `party.redact` |
| `self` | `actor.me` (every role) |

**The six starter roles** (origin `core`)

| Role | Permissions |
|---|---|
| `owner` | `group:*`, scope all |
| `manager` | `master-data`, `master-data-read`, `journal-read` at its units; `journal` at its units with limits per grant; classes public, personal |
| `staff` | `master-data-read`; `command:party.add` with `allowed_inputs: {roles: [customer]}`; classes public, personal |
| `accountant` | `master-data-read`, `journal-read`, `audit`, scope all; classes public, cost |
| `assistant-agent` | As `staff`; kind agent only |
| `back-office-agent` | `master-data`, `master-data-read`, `journal`, `journal-read` at its units, with limits; kind agent only; the intersection with its person applies |

The ACC table's limits for `mgr` (SGD 2,000.00 a journal, 10 a day) are set on the shop world's grant, not on the
starter role: a starter role ships without limits, and the business sets them.

*As built, task 6:* limits live on the permission, not on the grant: a business that wants one person limited apart
gives that person a role of its own. `permission.set` takes them as text (`amount_minor` with `currency`,
`quantity`, `per_day`) and refuses any other name. A holder with any matching permission without limits is not
limited; an agent's commands count against its person's daily limit too. The same text form serves `allowed_inputs`:
a word or words separated by commas, as well as the starter roles' lists (found while writing task 6's tests: a
narrowing set by a command could not match before).

*Changed in M8:* which limit counts is asked where the command lands. Of one role the most exact permission that reaches the unit counts (the
command, its group, everything), and one that only proposes says nothing where another runs; between a person's roles permissions add up. Each
unit it lands in needs one that stands, and a day's number counts what touched the units where the permission reaches, or none.

*As built, task 4:* the starter roles are shipped by a trigger with every business, with a seventh, `job`, holding
`command:hold.void`, so the job worker is authorized like anyone else. A role says who may hold it (`for_kind`:
person, agent, any; `job`). The built-in owner holds `owner` at the root, and the job worker `job`, from the moment
they are made; neither grant can be revoked (`grant.built-in`), and the roles `owner` and `job` keep their
permissions (`role.built-in`). A permission may narrow the inputs (`allowed_inputs`): staff add parties only with the
role `customer`. An input it narrows that is not given is not allowed.

## 11. The shop world gains its people and its structure

`shop-tiny`'s fixtures (`test-cases/phase-0-foundation.md`, section 2.1) are made through `tql` at the start of the
replay, as the owner: units `RETAIL`, `SHOP-BUGIS`, `WHOLESALE`; `LOC-BUGIS` in `SHOP-BUGIS`, `LOC-WH` in
`WHOLESALE`; dimensions `channel` and `project`; actors `mgr`, `staff`, `acct`, `agent-a`, `agent-b` with their grants
and credentials. The answer key does not change: who did a thing never changes what the books hold. W1-001 and KER-017
run as the authenticated owner and must still pass unchanged.

*As built, task 8:* the simulator's world already held the shop's units and which unit runs each location; its setup
now gives them through `tql` (the tree first, then each location with its unit), so the whole month lands in the
shop's units. The people and their grants are made by the can-and-cannot test itself (`ledgerd/tests/access_table.rs`),
through `tql`, each actor signed in with its own credential: the simulator replays the books, which no actor changes.
The dimensions are proven by task 2's cases and are not yet used by the simulator's world.

## 12. Verification and the task plan

Each task: tests first and their failing run kept; the code; the passing run; deliberate breaks with their script;
the whole check; a report; one pull request, rebase-merged.

| Task | Builds | Cases | Proof, end to end |
|---|---|---|---|
| T0 Design | This document; decision 0006; the case moves in the catalogue | | Merged before any test |
| T1 The tree | `foundation.org_unit`; `unit.add/update/move/close`; unit on quantity accounts, documents, entries and lines; the target unit of a journal | ORG-002, 004, 005, 006, 012, 013 | Through `tql`, on the shop's units |
| T2 Dimensions | `dimension.*`, `dimvalue.*`; `dims` on lines, checked by the kernel | ORG-003, 008, 009, 010 | `POPUP-DEC` dated lines through `tql` |
| T3 Actors and credentials | Actors extended; `credential.issue/revoke`; bearer authentication in `ledgerd`; `tql` sends it; `init`'s owner credential; failed sign-ins logged | ACC-003, 009, 022, 023 | Every earlier test now runs authenticated |
| T4 Roles, permissions, grants, agents | Roles, permissions, grants (the `control` schema began in task 3, with the access log); starter roles; `role.*`, `permission.set`; the gate's authorize step; agents' intersection; `on_behalf_of` in the event and the chain; the replay check by actor | ACC-006, 016, 017, 020; GAT-021 (ACC-024 was proven in task 3: an agent whose person is disabled cannot sign in) | `agent-a` refused a journal, allowed a customer |
| T5 Scope | The session; row-level security on documents, entries, lines, balances; `own`; grants follow the tree | ACC-004, 019; ORG-001, 007 | A wrong query as `staff` returns only Bugis |
| T6 Limits | Amount, quantity, per day from events, under an advisory lock | ACC-002 | The tenth and the eleventh journal; a reversed one still counts |
| T7 Field classes and the access log | Personal columns hidden by class; `kernel.party_version_seen`; the access log of personal reads | ACC-021 | `acct` sees no phone; `mgr`'s read is logged |
| T8 The world and the table | `shop-tiny` with units, dimensions and actors through `tql`; the can-and-cannot table; W1-001 and KER-017 as the owner | ACC-001, ACC-010 to 015 (the cells of M3) | The table through `tql`, every cell |
| T9 Exit | Summary; the hand-check sheet; the pace | | |

**Breaks that the tests must catch**, at least: the gate skipping authentication; an agent's intersection made a
union; a revoked grant still honoured (the epoch not raised); a policy that lets every unit through; a limit that
ignores reversed commands; a personal column readable by `ledger_app`; a unit moved under its own child; a line's unit
allowed to differ from its document's; a closed dimension value accepted.

## 13. Open points and risks

| Point | Plan |
|---|---|
| TLS | Not in M3. `ledgerd` stays on this machine; TLS comes with the installer (phase 1) before any network use |
| Rate of failed sign-ins | Logged now (ACC-022); throttling comes with the bypass tests (M6) |
| A lost owner credential | `ledgerd credential reset-owner`, run on the machine with the database owner's rights, issues a new one and records an event; designed now, built in T3 |
| The size of M3 | Eight build tasks against an estimate of two days: the first real test of the re-estimate after M2. The summary says how it went |
| Every existing test now needs a credential | `TestDb` and the test services issue one per test; done once in T3, in the helpers |

### 13.1 The can-and-cannot table, as M3 proves it

| Role | Master data | Journals | Configuration | Audit trail | Personal fields | Proved in M4 or M5 |
|---|---|---|---|---|---|---|
| Owner | Change | Post | Change | Read | See | Approvals; cost fields |
| Manager | Change | Post, limit | No (fields: M5) | No | See | Approvals; cost fields |
| Staff | Read; add customers | No | No | No | See | |
| Accountant | Read | Read | No | Read | No | Cost fields |
| Assistant agent | Read; add customers | No | No | No | As its person | Never approves |
| Back-office agent | As its person | As its person, limit | No | No | As its person | Propose only; never approves |
