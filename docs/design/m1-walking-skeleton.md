# Milestone M1, Walking Skeleton: Design and Task Plan

| | |
|---|---|
| Status | Design v0.1, by the architect, before any code of the milestone (24 November 2026) |
| Reads with | `phase-0-foundation.md` (the design of the whole foundation), `DEV-PLAN.md` (section 4, M1), `test-cases/phase-0-foundation.md`, `../decisions/0005-m1-technology.md` |

`phase-0-foundation.md` designs the foundation as a whole. This note says which thin slice of it M1 builds, in what
order, with which cases, and settles what the larger design left open for the first slice.

## 1. What M1 is for

The first thing that runs end to end: a person or a script gives one command to `tql`, the service checks it, the
database records it through the kernel functions, an event is written, and the answer comes back in one envelope.

**Exit test.** Case W1-001: the hand-worked first day of the tiny shop, given through `tql` only, leaves the record
equal to the answer key. And the four proofs of `DEV-PLAN.md`: a direct write as the service role fails; an
unbalanced entry fails; a repeated key returns the first result and writes nothing; a dry run writes nothing and
agrees with the commit.

**Checkpoint for the founder at the end:** one command tried by hand (preview, commit, the event, a refusal), and
the decision whether to make the repository public now or at M6.

## 2. In and out

| In M1 | Not in M1, and where it comes |
|---|---|
| Three commands: `account.add`, `item.add`, `journal.post` | The other master-data commands, parties, versions, documents, holds: M2 |
| Two reads: `balance.list`, `state.hash` | The event feed, "as of" reads, the hash chain check: M2 |
| The steps of the gate that need no access and no rules: find, validate, replay check, load, plan, dry run or commit | Authentication, permission, scope and limits: M3. The state token: M4. Rules: M5 |
| One built-in actor, the owner; the service listens on this machine only | Actors, credentials, roles: M3 |
| Kernel functions `append_event`, `add_record`, `post_entry` (posted entries only) | `resolve_hold`, `add_version`, `create_document`, `set_document_status`, `redact_party`: M2 |
| The hash of each event linked to the one before | Checking the chain, reversal: M2 |
| `tql` with flags built from the registry, JSON output, exit codes | `describe`, `apply -f`, tables for people, `--fields`: M4 |

**A change to the plan.** `DEV-PLAN.md` gave M1 one command. A journal needs accounts and items to exist, and the
rule "one door from the first day" forbids loading them behind the gate's back. So M1 has the two smallest
master-data commands as well. They pass through the same steps, which also proves that the registry is not shaped
around one command.

**A gap closed in the design.** The foundation design named seven kernel functions, and none of them first writes a
master record: an account, an item, a variant, a party. There is now an eighth, `kernel.add_record`.

**A second gap, found in task 8.** Nothing in M1 created the business itself: the tests wrote it with SQL. A person
trying the first command by hand (the checkpoint) could not start. `ledgerd init --business <name> --time-zone <zone>`
now creates the business and its owner, once, signed in as the owner of the schema, as `ledgerd migrate` is.

## 3. The tasks, in order

```mermaid
flowchart LR
  T1["T1 Ground: decisions, dev database, crate graph"] --> T2["T2 Contract types"]
  T2 --> T3["T3 Schema, roles, migrations"]
  T3 --> T4["T4 Kernel functions"]
  T4 --> T5["T5 Gate and three commands"]
  T5 --> T6["T6 The service"]
  T6 --> T7["T7 tql"]
  T7 --> T8["T8 The first day through tql"]
  T8 --> T9["T9 Exit, re-estimate, checkpoint"]
```

Each task is built test first and closes with its verification report (`../DEV-RULES.md`).

| Task | Builds | Crate or place | Cases | Proof |
|---|---|---|---|---|
| T1 Ground | Decision record 0005; `scripts/dev-db` (a local PostgreSQL in a container, secrets outside the repository); the crate-graph check | `scripts/` | DEP-001 | A crate that depends where it may not fails the check |
| T2 Contract types | The request, the reply envelope, the error codes and their exit codes | `ledger-api` | GAT-026 and CLI-014, as types | Every error code has one exit code; an envelope without its four fields cannot be built |
| T3 Schema | Roles `ledger_owner` and `ledger_app`; schemas; the tables of section 4; privileges; `ledgerd migrate` | `migrations/`, `ledger-kernel` | KER-004, BYP-001 | A direct write as the service role is refused by the database; migrations apply to an empty database and again without change |
| T4 Kernel functions | `append_event`, `add_record`, `post_entry` | `migrations/`, `ledger-kernel` | KER-001, 002, 003, 005, 006, 007, 008, 029; EVT-001 | Each case at the level of the database function |
| T5 Gate | The registry; the steps of section 5; the handlers of the three commands; the two reads | `ledger-gate` | GAT-001, 002, 003, 004, 005; EVT-002, EVT-003; KER-009 | Dry run and commit agree; a dry run writes nothing; a repeated key writes nothing |
| T6 Service | The HTTP interface of section 6; start, stop, health; this machine only | `ledgerd` | GAT-026 | Every reply is the envelope; a request from another machine cannot connect |
| T7 `tql` | Flags from the registry; JSON out; exit codes; no prompt | `tql` | CLI-001, 002, 004, 015, 022 | The exit code of each outcome; a missing input is named and nothing waits |
| T8 First day | The simulator writes a world as `tql` commands and compares the record with the answer key | `ledger-sim`, `cases/` | W1-001; SIM-006 for the three commands | The record equals the answer key of the hand-worked day |
| T9 Exit | The milestone summary; the plan re-estimated from the real pace; the checkpoint | `verification/M1/` | | |

Cases named here are those of `test-cases/phase-0-foundation.md`. Cases of the same areas that are not named (holds,
versions, the state token, access) belong to later milestones.

## 4. The database in M1

Roles: `ledger_owner` owns every schema, table and function and runs the migrations. `ledger_app` is the role of the
service: it may read, and may execute the kernel functions; it may not insert, update or delete in any table.

```mermaid
erDiagram
  BUSINESS ||--o{ ACTOR : has
  BUSINESS ||--o{ EVENT : records
  ACTOR ||--o{ EVENT : acts
  EVENT ||--o{ ACCOUNT : created
  EVENT ||--o{ ITEM : created
  ITEM ||--|{ ITEM_VARIANT : counted_as
  EVENT ||--o{ ENTRY : wrote
  ENTRY ||--|{ ENTRY_LINE : has
  ACCOUNT ||--o{ ENTRY_LINE : moves
  ITEM_VARIANT ||--o{ ENTRY_LINE : counts
  ACCOUNT ||--o{ BALANCE : holds
  ITEM_VARIANT ||--o{ BALANCE : of
```

| Schema and table | Columns in M1 | Notes |
|---|---|---|
| `foundation.business` | `id`, `name`, `time_zone`, `created_at` | One row. The business of a session is read from the session setting, never from an argument |
| `foundation.actor` | `id`, `business_id`, `code`, `kind`, `created_at` | One row in M1: the owner |
| `kernel.event` | `business_id`, `seq`, `id`, `command`, `inputs`, `result`, `actor_id`, `reason`, `source`, `idempotency_key`, `correlation_id`, `prev_hash`, `hash`, `recorded_at` | Append-only. Unique on (`business_id`, `idempotency_key`) and on (`business_id`, `seq`). Written last in its transaction |
| `kernel.account` | `id`, `business_id`, `kind`, `code`, `name`, `currency`, `allow_negative`, `created_event_id` | Unique on (`business_id`, `code`). A money account has a currency; the others have none |
| `kernel.item` | `id`, `business_id`, `code`, `kind`, `name`, `created_event_id` | `kind` is data: good, day, hour |
| `kernel.item_variant` | `id`, `business_id`, `item_id`, `sku`, `created_event_id` | The thing counted. Unique on (`business_id`, `sku`) |
| `kernel.entry` | `id`, `business_id`, `event_id`, `kind`, `phase`, `effective_at` | Append-only. `phase` is `posted` in M1 |
| `kernel.entry_line` | `entry_id`, `line_no`, `business_id`, `account_id`, `variant_id`, `quantity`, `amount_minor`, `currency` | Signed. Append-only |
| `kernel.balance` | `business_id`, `account_id`, `variant_id`, `currency`, `quantity_posted`, `amount_posted_minor`, `version`, `updated_event_id` | Maintained only by `post_entry` |

Columns that point to tables of later milestones (party, organisation unit, document, dimensions, holds) are added
with those tables. Every unique key begins with `business_id` (case EXT-001, checked from M2).

**Numbers.** A quantity is a decimal with up to four places, held as `numeric` in the database and written as a
string in requests and replies. Money is a whole number of the smallest unit of its currency. The service checks the
form of a number and never computes with it; the database does the arithmetic, exactly.

**The kernel functions of M1**, in PL/pgSQL, owned by `ledger_owner`, run with the owner's rights and a fixed search path:

| Function | Does | Refuses |
|---|---|---|
| `kernel.add_record(kind, record)` | Writes an account, or an item with its variants | A code or SKU already used; a money account with no currency; an item with no variant |
| `kernel.post_entry(entry)` | Writes an entry and its lines; updates the balances under row locks taken in a fixed order (account, then variant) | Lines that do not sum to zero for each item and each currency (`entry.balances`); a balance below zero on an account that may not go below it (`account.no-negative`); an account or a variant that does not exist |
| `kernel.append_event(event)` | Writes the event last, with its result; gives it the next number and the hash that links it to the one before | A key already used; a second event in one transaction |

A refusal by a kernel function carries the rule's id and its facts, so the gate can return them as they are.
A constraint trigger, deferred to the commit, checks again that every entry written in the transaction balances and
that an event was written.

## 5. The gate in M1

The nine steps of `phase-0-foundation.md`, section 5, with the ones M1 has:

| Step | In M1 |
|---|---|
| 1 Authenticate | The built-in owner. No credential yet |
| 2 Find the command, check permission to run it | Find only. An unknown command is refused |
| 3 Validate | Against the command's schema: required inputs, kinds, the form of numbers and of times |
| 4 Replay check | Yes: the same key and inputs return the stored result, marked as replayed; the same key with other inputs is a conflict |
| 5 Scope and limits | No |
| 6 Open a transaction, set the business and the actor, load | Yes |
| 7 Plan | Yes. Handlers do not write |
| 8 Rules | No rule engine yet. The kernel's two invariants refuse through the kernel functions |
| 9 Dry run or commit | Yes. A dry run runs the same writes in the same transaction and rolls back. No state token yet |

A dry run in M1 is "do it, look, undo": the plan is applied through the kernel functions in a transaction that is
rolled back. So a dry run and a commit cannot disagree, and a dry run shows a refusal of the kernel exactly as the
commit would (case GAT-005).

```mermaid
sequenceDiagram
  participant C as tql
  participant S as ledgerd (gate)
  participant D as PostgreSQL
  C->>S: POST /v1/commands/journal.post?dry_run=true
  S->>S: find, validate
  S->>D: begin; set business and actor
  S->>D: kernel.post_entry(...)
  D-->>S: balances after, or a refusal with its rule
  S->>D: rollback
  S-->>C: envelope: preview, or error
  C->>S: POST /v1/commands/journal.post (Idempotency-Key)
  S->>S: find, validate
  S->>D: is the key known?
  alt known, same inputs
    D-->>S: the stored result
    S-->>C: envelope: result, replayed
  else new
    S->>D: begin; set business and actor
    S->>D: kernel.post_entry(...)
    S->>D: kernel.append_event(...)
    S->>D: commit (the database checks the invariants again)
    S-->>C: envelope: result
  end
```

## 6. The service and the command line in M1

| | |
|---|---|
| `POST /v1/commands/{name}` | A command. `?dry_run=true` for a preview. The header `Idempotency-Key` is required for a commit |
| `GET /v1/reads/{name}` | A read: `balance.list`, `state.hash` |
| `GET /v1/commands` | The registry: each command's name and input schema, and the registry's version |
| `GET /v1/health` | Whether the service and its database are there |
| `ledgerd init` | Not HTTP: creates the one business and its owner, once, as the owner of the schema |
| Listening | On this machine only (the loopback address). Until there are credentials (M3), any other address is refused at start |
| Settings | From the environment at run time: the address of the database for the service role, and for the owner role when migrating. Nothing secret is in the repository |

`tql` builds its commands from the registry. A command `journal.post` is `tql journal post`. Its inputs are flags:

```
tql journal post --kind quantity --effective-at 2026-12-01T10:15:00+08:00 \
    --line account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=-2 \
    --line account=BND-CUSTOMERS,sku=SHOE-38-BLK,quantity=2 \
    --key shop-tiny-7-00001 [--dry-run] [--reason "walk-in sale"]
```

- A plain input is `--name value`. A list of records is the same flag given again, each time as `name=value` pairs
  separated by commas. `--json '<inputs>'` gives all the inputs at once instead.
- `--key` is the idempotency key. Without it `tql` makes one and shows it in the reply.
- The output is the service's envelope, as JSON, on standard output. The exit code follows the outcome: 0 done,
  1 unexpected error or the service away, 2 refused by a rule, 4 invalid input, 6 conflict. Codes 3 and 5 come with
  approvals and access.
- `tql` never asks a question. A missing input is an error that names it.

## 7. The development database and the tests

- `scripts/dev-db up` starts PostgreSQL in a container of the developer's own, listening on this machine only, with
  passwords it makes itself and keeps in a file that git ignores. `scripts/check` reads that file. If the database
  is not there, the check fails and says how to start it; it never skips the tests that need it.
- Each test that needs a database gets its own, made from a template to which the migrations were applied once, and
  dropped afterwards. Tests do not share state and can run side by side.
- Tests of level 1 call the kernel functions as `ledger_app` and try direct writes as `ledger_app`. Tests of level 2
  start the real `ledgerd` on a free port and drive the real `tql`.

## 8. What M1 leaves open on purpose

- No one is authenticated. That is safe only because the service listens on this machine alone; the service refuses
  to start otherwise.
- The state token is absent, so two people working at once could each commit on a preview the other has made stale.
  M4 closes this; M1 is for one person.
- Entries and events are not partitioned by month yet; that is tuning for M6.
- Migrations may be rewritten until the first release. From the first release they are forward-only.
