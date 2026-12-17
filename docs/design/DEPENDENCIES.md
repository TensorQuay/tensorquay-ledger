# TensorQuay Ledger: Layers and Dependencies

| | |
|---|---|
| Status | Design v0.1, by the architect at the founder's request (24 November 2026) |
| Date | 24 November 2026 |
| Reads with | `../ARCHITECTURE.md`, section 4 (the six layers); `EXPLORATION.md`, E10, E20 and E22 |

The layers say what is general and what is specific. This document says what may depend on what, in the code, in
the database, at run time and at install, and how each rule is enforced.

## 1. The one rule

**A part may depend only on what is below it. Nothing depends upward, and parts of the same layer do not depend on
each other.** The few exceptions are listed here by name. There are no cycles.

"Depend" means any of: code that imports code; a table that points to a table; a pack that needs another pack; a
process that needs another process to run.

## 2. The picture

```mermaid
flowchart TB
  WAYS["Ways in: tql, agent tools, later the counter till"]
  API["The API contract: commands, reads, events"]
  L6["6. The business's own set-up (data)"]
  L5["5. Trade packs (data)"]
  L4["4. Country packs (data)"]
  L3["3. Domain modules: Stock, Sales and invoices, Customers, Purchases, Accounts, People"]
  L2["2. Shared services: gate, packs, reporting, import and export, pages, connector frame, agent tools"]
  C["1C. Control: access, rules, calculations, approvals, jobs"]
  B["1B. Kernel: the record and its functions"]
  A["1A. Identity and structure"]
  PG[("PostgreSQL")]
  SIM["Simulator and suite: outside, drives tql only"]
  WAYS --> API --> L2
  L6 --> L5 --> L4 --> L3
  L3 --> L2 --> C --> B --> A --> PG
  SIM -.-> WAYS
```

Layers 4 to 6 are data. They are loaded by the pack loader of layer 2 and extend what layer 3 defines; they contain
no code.

## 3. The core has three rings

| Ring | Schema | Holds | Depends on | Knows nothing of |
|---|---|---|---|---|
| 1A. Identity and structure | `foundation` | The business; actors, credentials and identities; organisation units; dimensions and their values; record types and field definitions; attachments | Nothing | The record; policy |
| 1B. Kernel | `kernel` | Parties; items and variants; accounts; documents with their lines, statuses and links; entries and lines; balances; events; outside ids; numbering; workflow moves; the period lock. The kernel functions | 1A | Roles, rules, calculations, modules |
| 1C. Control | `control` | Roles, permissions and grants; rules; rate tables, calculations and derivations; held commands and approvals; the access log; jobs | 1A, 1B | Modules |

**Why this order.** The kernel must be provable alone: its invariants hold whatever any role, rule or calculation
says. So the kernel knows nothing of control. Policy changes often; the shape of the record seldom.

**What this means for the gate.** The kernel functions never check a permission or a rule. The gate (layer 2) asks
control, then calls the kernel. A fault in control can refuse a good command; it cannot unbalance an entry.

## 4. Code: what each crate may use

| Crate | Layer | May depend on, within the workspace |
|---|---|---|
| `ledger-api` | Contract | Nothing. The types of a request, a reply, an error and an event |
| `ledger-expr` | 1C | Nothing. The expression evaluator: no input, no output, no database |
| `ledger-kernel` | 1A, 1B | `ledger-api` |
| `ledger-control` | 1C | `ledger-kernel`, `ledger-expr`, `ledger-api`. It holds the rules, the calculations and the report builder (decision 0013), and the pure planners of an import and of the guided set-up (M7) |
| `ledger-gate` | 2 | `ledger-control`, `ledger-kernel`, `ledger-api`. It defines the interface a module implements |
| `ledger-services` | 2 | `ledger-gate` and below: packs (with their measures and saved reports), import and export, pages, the connector frame, the tool adapter |
| `ledger-mod-<name>` | 3 | `ledger-gate`, `ledger-control`, `ledger-kernel`, `ledger-api`. **Never another module** |
| `ledgerd` | The root | Everything except `ledger-sim` and `tql`. The only place where the modules are listed and wired together |
| `tql` | Way in | `ledger-api` only. It learns the commands from the running service, not from code |
| `ledger-sim` | Outside | Nothing. It drives the `tql` program, so it can disagree with the service |

Crates are created when their milestone starts (`DEV-PLAN.md`).

**Enforced by:** the build tool, which refuses a cycle; and `scripts/check-crate-graph`, run by `scripts/check`, which
reads this very table, compares it with the real crate graph and fails on any edge that is not listed, and on a
crate that has no row (case DEP-001, written before the second crate). A dependency of the tests counts too.

## 5. Domain modules do not depend on each other

A business installs only the functions it needs. That holds only if no module needs another module's code or tables.
Modules work together through what is below them:

| Need | How it is met, without a dependency | Example |
|---|---|---|
| A sale takes goods off the shelf | The kernel. Sales posts a quantity entry for an item that is kept in stock. It does not call Stock | A services firm installs Sales without Stock; its items are simply not kept in stock |
| Stock runs low after sales | Events. Stock's job reads `ledger.sale.record` from the feed | A reorder task |
| The books see every movement of money | The kernel. Every module posts money entries; Accounts classifies the accounts and closes the periods | Accounts is installed later and finds the earlier entries already there |
| Hours worked become invoice lines | The reporting model. People publishes hours as a subject; Sales reads any subject marked as billable | A firm that bills time |
| A customer's history shows their purchases | The kernel. Documents carry the party; Customers reads them | |

What a module **requires** at install is declared in its domain pack and checked by the pack loader:

| Module | Requires | Uses, if installed |
|---|---|---|
| Stock | The core | Sales, Purchases |
| Sales and invoices | The core | Stock, Customers, People |
| Customers | The core | Sales |
| Purchases | The core | Stock, Accounts |
| Accounts | The core | Every module that posts money |
| People | The core | |
| Payroll (later) | People, Accounts | |

"Requires" means it cannot be installed without it. "Uses, if installed" is always through the kernel, events or the
reporting model, never through code.

**Enforced by:** the crate rule above; a test that builds each module and runs its cases with every other module
absent (case DEP-003); and the rule for tables in section 7.

## 6. Packs

| Pack | May require | Rule |
|---|---|---|
| Domain pack (the data of a module) | The core at a version; other domain packs only as listed in section 5 | Installed with its module |
| Country pack | The core at a version | It has one section for each module. A section is loaded only if that module is installed, so one country pack serves a shop and an office |
| Trade pack | Named domain packs; optionally one country pack | It can add and tighten, never loosen |
| The business's own set-up | Anything installed | Applied last |

- Install and upgrade go upward: core, domain, country, trade, business. Removal goes downward.
- A pack whose requirement is not met is refused. A pack cannot be removed while another installed pack requires it
  (case DEP-004).
- Rules follow the same order: a layer nearer the business may tighten what is below it, never loosen it.

## 7. The database

- A foreign key points to its own schema or to a lower one: `kernel` to `foundation`; `control` to `kernel` and
  `foundation`; `mod_<name>` to `control`, `kernel` and `foundation`. **Never from one module's schema to another's.**
- The `reporting` schema holds views only. A view may read any schema; nothing points to a view.
- The kernel functions read and write `kernel` and `foundation` only.
- Every table in every schema carries `business_id`, although there is one business for now (section 9).

**Enforced by:** a test that reads the database catalog after the migrations and fails on any foreign key that
breaks the rule (case DEP-002).

## 8. At run time

| Part | Needed to record a command | If it is down |
|---|---|---|
| PostgreSQL | Yes | Nothing can be recorded; nothing is queued silently |
| The file store | Only for attachments and rendered documents | Commands still commit; rendering waits |
| The agent and its gateway | No | `tql` does everything; an approval can be given in `tql` |
| A connector, or the system behind it | No | It resumes from its cursor |
| The identity provider (phase 2) | No | Open sessions continue; the local Owner credential always works |
| Redis (hosted service) | No | Slower; nothing is lost |
| The control plane (hosted service) | No, for a business already running | New sign-ups wait |

The rule: only PostgreSQL can stop the record. Every other part is optional at run time.

## 9. Tenants: one business and one database now, a hosted service later

**The order (the founder, 24 November 2026).** Now: one business, one account, one database. The database design for
a hosted service with many tenants comes later. The architecture must stay open to it.

**What "open to it" means.** Five things are built into the foundation now, because each costs almost nothing today
and would mean rewriting every table or every function later:

| Seam, built now | Why it cannot wait |
|---|---|
| Every table carries `business_id` | Adding a column to every table of a running system, and to every key, is a migration of everything |
| Every unique key and index begins with `business_id` | A key that is unique for one business is wrong the day a second one arrives |
| The business comes from the session; no function takes it as an argument | Every kernel function and every query would have to change |
| No table belongs to one business: custom fields, record types and rules are data | Per-business tables would make a shared database impossible |
| The event sequence, the hash chain and the numbering are kept per business | They are the audit trail; they cannot be re-cut later |

A check keeps these true as the code grows (case EXT-001).

**What waits for the hosting phase (phase 3).** None of this is built or tested now:

| Later | What it is |
|---|---|
| Isolation between businesses in one database | Forced row-level security by business on every table; a service role that cannot bypass it; tests with two businesses in one database (cases ACC-008, BYP-004) |
| Placement | A business in a shared database by default, or in one of its own; moving between them |
| The control plane | Sign-up, one person in several businesses, groups, limits for each business |

The design for it is recorded (`EXPLORATION.md`, E10; phase 3), so it is a later build, not a later invention. A
shared database will cost what E10 says: a slower restore of one tenant, and deleted data that stays in old backups
until they expire.

## 10. The checks

| Case | Proves | From |
|---|---|---|
| DEP-001 | The crate graph has only the edges of section 4 | M1 |
| DEP-002 | No foreign key points upward or across modules | M2 |
| DEP-003 | Each module builds and passes its cases with every other module absent | M8 |
| DEP-004 | A pack with an unmet requirement is refused; a required pack cannot be removed | M7 |
| EXT-001 | Every table carries the business, every unique key begins with it, and no kernel function takes a business as an argument | M2 |
| ACC-008 | Two businesses in one database: neither reads nor writes the other | M11, with the hosted service |
| BYP-004 | A kernel function cannot be made to act on another business | M11, with the hosted service |
