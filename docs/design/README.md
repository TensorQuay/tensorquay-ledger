# TensorQuay Ledger: Detailed Design

| | |
|---|---|
| Status | Draft v0.1 for the founder's review. No code exists yet. |
| Date | 23 November 2026 |
| Author | The Ledger team |
| Parents | `../PRD.md`, `../ARCHITECTURE.md`, `../VERIFICATION.md` |

This folder holds the detailed design, one document per phase of the PRD (section 11), plus the review that checks
the designs against the PRD and the architecture.

| Document | Phase | What ships | Exit test (PRD) |
|---|---|---|---|
| `phase-0-foundation.md` | 0. Foundation | Simulator and answer key; kernel; command gate; `tql`; roles; organisation units and dimensions; data dictionary; rules, calculations and approvals; event history; dry run | Invariant tests pass; no write path outside the gate; the simulator runs end to end |
| `phase-1-first-shop.md` | 1. First shop | Stock; Sales and invoices; Customers; packs; reporting model; install and import; exports; agent tools; approvals in chat; reports and records as pages | Scenario suite green; our own books in Ledger; a pilot completes two weeks of shadow mode |
| `phase-2-connected.md` | 2. Connected | Purchases; Accounts; connectors; accounting sync; first marketplace; e-invoice submission; the counter till; single sign-on | A pilot runs four weeks live; its month end is accepted by its accountant |
| `phase-3-platform.md` | 3. Platform | Hosted service; partner packs; Malaysia pack; People (employees, leave, hours); groups of businesses | A partner ships a pack without our help; a business runs on the hosted service |
| `DEV-PLAN.md` | All | The order of work: twelve milestones by layer, the foundation task by task, checkpoints for the founder. The rules of the build are in `../DEV-RULES.md` | |
| `test-cases/phase-0-foundation.md` | 0. Foundation | The test cases of the phase: 233 cases with given, when and then; fixtures; coverage of every requirement, command, role and state | |
| `test-cases/phase-1-first-shop.md` | 1. First shop | The test cases of the phase, written package by package with M7's design: packs, the reporting model and import so far | |
| `test-cases/` for phases 1 to 3 | 1 to 3 | To be written in the same form, each before its phase is built | |
| `DEPENDENCIES.md` | All | What may depend on what: the three rings of the core, crates, modules, packs, tables, run time, tenants; and the checks that enforce it | |
| `EXPLORATION.md` | All | What proven systems do, the options weighed, the choices and what would change them. Read first | |
| `DESIGN-REVIEW.md` | All | Second pass: every PRD requirement traced to a design section; alignment checks; open points | |

Version 1 is phases 0 and 1 plus the People module (HR basics) of phase 3: milestones M0 to M9 of `DEV-PLAN.md`. The
goal is free, agent-native ERP, CRM and HR; one business in one database for now.

## 1. How each phase document is organised

The design was explored before it was drawn: `EXPLORATION.md` records, for twenty-two hard questions, what proven
systems do, the options, the choice and what would change it.

A milestone that needs choices the phase design left open has a design of its own, written before its first test:
`m1-walking-skeleton.md`, `m2-kernel.md`, `m3-access-structure.md`, `m4-gate-tql.md`,
`m5-dictionary-rules-calculations.md`, `m6-foundation-exit.md` and `m7-shared-services.md`.

Every phase document has the same seventeen sections, so they can be compared:

1. Scope and exit test
2. Development plan (work packages, order, size, test for each)
3. Design overview (components, and the commands the phase adds)
4. Database design, with an entity-relationship diagram
5. Services design, with a class diagram
6. Messages and communication
7. Audit
8. Roles, permissions and data access control
9. Sequence diagrams
10. State diagrams
11. API and command contracts (request, reply and error examples)
12. Concurrency, transactions and failure modes
13. Performance and capacity budgets
14. Security and privacy (threats and responses)
15. Operations (configuration, deployment, migration, backup, observability)
16. Verification for the phase
17. Requirements covered, risks and open points

Work package sizes are estimates of focused development effort: **S** one to two days, **M** three to five days,
**L** six to ten days. They will be revised at the end of each phase from what the previous phase actually took.

## 2. Decisions that hold across all phases

### 2.1 Stores

The founder allowed PostgreSQL, MongoDB and Redis where needed. The design uses the fewest stores that do the job,
because every store added to a shop's own machine is one more thing to install, back up and keep consistent.

| Store | Role | From | Rule |
|---|---|---|---|
| PostgreSQL | The record: kernel, foundation, modules, events, queues, reporting views | Phase 0 | The only source of truth. Everything that must be consistent with the books lives here, in one transaction |
| File store (local directory, later S3-compatible) | Attachments, imported files, generated receipts and invoices | Phase 0 | Content-addressed by SHA-256; the database holds the reference and the hash |
| Redis | Cache of the registry and permissions, rate limits, live push to tills, job wake-ups | Phase 3 (hosted) | Never holds truth. Losing Redis loses speed, not data. On a single box, PostgreSQL `LISTEN/NOTIFY` does this job |
| MongoDB | Not used for the record; allowed by the founder as a second store if needed | Phase 3 at the earliest | Flexible data (custom fields, dimensions, pack-defined record types, raw connector payloads) is held in PostgreSQL `jsonb`, inside the same transaction as the books; a second database cannot join that transaction, so the two could disagree. A document store may hold only what can be rebuilt or is never the truth: an archive of raw outside payloads, rendered pages, a search or read copy. It sits behind one interface (`ArchiveStore`, PostgreSQL first), and is added when the hosted service's volume outgrows partitioned `jsonb` |

### 2.2 Identity of data

- **One business in one database, for now.** Every table still carries `business_id`, every key begins with it, and
  the business is read from the session. Those seams keep the way open to a hosted service with many businesses,
  designed in `EXPLORATION.md`, E10, and built later (`DEPENDENCIES.md`, section 9).
- **Structure** (`EXPLORATION.md`, E17): a group links businesses; inside a business is a tree of organisation
  units, then locations. Every document and entry line carries its `org_unit_id`, and may carry `dims`, one value
  per dimension the business defines (project, cost centre, channel). A grant or a rule at a unit applies below it.
- **Identity** (`EXPLORATION.md`, E18): an actor lives in one business; an identity is how the person is known
  outside (a local credential, a chat account, the business's identity provider).
- **Ids** are UUID version 7 (time-ordered). Documents also have a human-readable number per type (`INV-000123`).
- **Time** is `timestamptz` in UTC. Every fact has `effective_at` (when it happened) and `recorded_at` (when Ledger
  learned it).
- **Money** is `bigint` minor units with a three-letter currency. **Quantities** are `numeric(18,4)` with a unit.
- **Append-only:** `event`, `entry`, `entry_line` are never updated or deleted. Master records and draft documents
  change by adding versions.
- **Holds:** an entry may be pending. It reserves without posting, and is resolved once by a new entry
  (`EXPLORATION.md`, E2). Balances keep three figures: posted, pending out, available.
- **Personal data** lives only in party records, outside the hash chain, and can be erased by one audited function
  (`EXPLORATION.md`, E8).

### 2.3 Naming

- Commands are `noun.verb` (`sale.record`); on the command line `tql sale record`.
- A committed command is an **event**. Event topics for consumers are `ledger.<noun>.<verb>`.
- Schemas: `kernel`, `foundation`, `reporting`, and `mod_<name>` where a module needs its own tables.
- Database roles: `ledger_owner` (owns objects, used only for migrations), `ledger_app` (the service; cannot write
  kernel tables except through kernel functions), `ledger_read` (reporting queries).

### 2.4 The message envelope

Every event and every asynchronous message uses one envelope:

| Field | Meaning |
|---|---|
| `seq` | Order within the business; consumers resume from it |
| `id` | Unique id; consumers use it to ignore repeats |
| `type`, `version` | For example `ledger.sale.record`, `1` |
| `business_id` | The business |
| `actor`, `on_behalf_of` | Who did it, and for whom when an agent acts |
| `occurred_at`, `recorded_at` | The two times |
| `correlation_id`, `causation_id` | The request it belongs to; the event that caused it |
| `subject` | The records it touched (type and id) |
| `payload` | The command inputs and results. Personal values are never in it: events carry record ids (`EXPLORATION.md`, E8) |

Delivery is **at least once, in order per business**. Consumers must be idempotent on `id`.

### 2.5 Errors

Every reply, success or failure, has one envelope: `ok`, `type`, `schema_version`, `correlation_id`, then `result`
or `error`. One error object everywhere (HTTP, `tql`, tools):

| Field | Meaning |
|---|---|
| `code` | `refused`, `needs_approval`, `invalid`, `forbidden`, `conflict`, `error` |
| `rule` | The rule id and its layer, when a rule refused |
| `message` | One plain sentence |
| `facts` | What would satisfy the rule (for example the limit and the amount asked) |
| `retry` | Whether the same request may succeed later |

`tql` exit codes follow `ARCHITECTURE.md`, section 3: 0 done, 1 unexpected error, 2 refused, 3 waiting for
approval, 4 invalid input, 5 not permitted, 6 conflict.

### 2.6 Technology

As in `ARCHITECTURE.md`, section 17: Rust for `ledgerd` and `tql` and React with TypeScript for any screen (both
decided by the founder), compile-time checked SQL, PostgreSQL, HTTP with JSON, and our own small evaluator for rule
conditions. Version 1 has no screen; the counter till arrives in phase 2 (`EXPLORATION.md`, E19). "Class" diagrams show Rust structs and traits; an `<<interface>>` is a
trait.

## 3. Effort at a glance

| Phase | Work packages | Estimated effort |
|---|---|---|
| 0. Foundation | 15 | About 71 working days |
| 1. First shop | 15 | About 84 working days, and about 6 for P1-15 (the Agent as the face, added 17 December 2026) |
| 2. Connected | 12 | About 72 working days |
| 3. Platform | 15 | About 56 working days, and about 36 for P3-11 to P3-15 (People in depth, added 17 December 2026) |

The phases follow the first niche. Underneath them the design has layers (`ARCHITECTURE.md`, section 4): the core
and the shared services serve every industry; domain modules, country packs and trade packs are added in tracks.

| Track | Needs | Where it is designed |
|---|---|---|
| Core and shared services | Nothing | Phase 0; the shared packages of phase 1 (P1-01, P1-07 to P1-12) |
| Shop: ERP and CRM modules, the Singapore and fashion packs | Core and shared services | Phase 1 (P1-02 to P1-06, P1-13, P1-14) and phase 2 |
| People (HR): employees, leave, hours, with calendars in the foundation | Core and shared services only | Phase 3 (P3-07); can be pulled forward |
| Time and attendance; payroll, per country; government filings | People, a reviewed country pack and its adapters | Phase 3 (P3-11 to P3-15, milestone M12); decision 0020; how payroll fits is in phase 3, section 17 |
| Another industry | A trade pack, sometimes a module, and a simulator world | `EXPLORATION.md`, E20 |

These are estimates of focused development time, before any real measurement. Calendar time depends on how much of
each day goes to Ledger. The first reliable figure comes at the end of phase 0.
