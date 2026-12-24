# TensorQuay Ledger: High-Level Architecture

| | |
|---|---|
| Status | Draft v0.1 for the founder's review. No code exists yet. |
| Date | 23 November 2026 |
| Author | The Ledger team |
| Companion | `PRD.md` (what and why). This document is the how, at a high level. |
| Next | Detailed design documents, listed in section 19; the phase designs and the exploration behind them are in `design/` |

Choices marked **(proposal)** are open until recorded as a decision (section 18).

## 1. What drives the design

**Agent-native software:** the agent does the work; deterministic rules, policies and workflows decide what is
allowed and what is true.

| Driver | Consequence for the architecture |
|---|---|
| The agent is the main user | A command-line interface is a first-class citizen. Every capability is a typed command with machine-readable input, output and errors |
| The agent can be wrong | One gate for every write; dry run before commit; refusals that name the rule; reversal instead of edit |
| It holds money and stock | Invariants enforced in the database itself, not only in application code |
| Small businesses differ | A fixed kernel plus a data dictionary, rules as data, and packs |
| Countries differ and change | Policies as dated data in country packs |
| It may run on a small local model | Nothing that must be exact depends on the model |
| Proof is a release condition | The record is deterministic and inspectable, so a simulated business can be replayed and compared with an answer key (`VERIFICATION.md`) |
| A small team builds it | Few moving parts: one service, one database, one command-line tool |

## 2. System context

```mermaid
flowchart TB
  subgraph ways[Ways in]
    P["People: tql, approval buttons in chat, later a counter till"]
    A["TensorQuay Agent: chat, scheduled jobs"]
    S["Scripts and imports"]
  end
  CLI["tql: the command-line interface"]
  API["ledgerd: command gate and query service"]
  DB[("PostgreSQL: kernel, modules, packs as data")]
  X["Connectors: spreadsheets and the entries export, later marketplaces, e-invoice, WhatsApp"]
  A --> CLI
  S --> CLI
  A -. tools over MCP .-> API
  P --> API
  CLI --> API
  API --> DB
  API --> X
  E["TensorQuay Engine or a hosted model"] --- A
```

- **`ledgerd`** is the only process that talks to the database. It is the command gate and the query service.
- **`tql`** is a thin client of `ledgerd`. The agent, scripts and people use it. Version 1 has no screens; the
  counter till, when it arrives, uses the same API.
- **The agent** reaches Ledger from its sandbox through `tql`, and through tools published over the Model Context
  Protocol. Both are generated from the same command registry.
- **No model sits inside Ledger.** Ledger has no dependency on any model or model provider.

## 3. The command-line interface is first class

Agent-native means the CLI comes first: a capability exists when `tql` can do it. Screens come after and add nothing
the CLI cannot do.

```
tql sale record --location LOC-BUGIS --line sku=SHOE-38,quantity=2,unit_price=59.00,tax_code=SR --payment method=cash,amount=118.00 --dry-run
tql stock receive --location LOC-BUGIS --supplier P-SUPPLY --line sku=SHOE-38,quantity=12,unit_cost=26.00 --reason "PO-0031"
tql report query --measures units_sold --group-by variant.size --period 2026-12
tql describe sale record        # inputs, example, rules that apply: for agents and people
tql event reverse --event <its key> --reason "wrong account"
tql rule set --code big-discount --applies-to command:sale.record --effect approval --condition "order_discount > 20" --dry-run
```

| Property | Design |
|---|---|
| Naming | `tql <noun> <verb>`, one-to-one with commands in the registry (`sale.record` is `tql sale record`). `describe`, `commands`, `report` and `apply` are built in. The binary is `tql` (TensorQuay Ledger): `ledger` is already a well-known accounting tool's command |
| Output | JSON when not attached to a terminal or with `--json`; readable tables for people |
| Dry run | `--dry-run` on every writing command: prints what would be written |
| Idempotency | `--key`; generated if absent and printed, so a retry can reuse it |
| Exit codes | 0 done; 1 unexpected error; 2 refused by a rule; 3 waiting for approval; 4 invalid input; 5 not permitted; 6 conflict |
| Errors | A stable error object: rule id, message, the facts needed to correct the request |
| Self-description | `tql describe` and `tql commands --json` give the full contract, generated from the registry |
| Identity | `tql` carries an actor credential. In the agent's sandbox the agent gateway attaches it, so no key enters the sandbox |
| Batch | `tql apply -f file.jsonl` runs many commands with one report |
| Context-efficient | `--fields`, `--limit`, `--cursor`; summaries by default; one reply envelope (`ok`, `type`, `schema_version`) for success and failure |
| State token | A dry run returns a token for the state it read; a commit that carries it is refused with `conflict` if that state changed |
| Plain input only | `tql` takes structured input. Turning the owner's words into a rule or a command is the agent's job; Ledger never calls a model |

The MCP tools, the HTTP API, the CLI help and the documentation are all generated from one registry, so they cannot
disagree.

## 4. Layers

```mermaid
flowchart TB
  A["TensorQuay Agent: the face; the model, the chat, people's keys (decision 0019)"]
  W["Interfaces: tql, HTTP API, MCP tools (one per command, or compact), the approval page; later a counter till"]
  G["Command gate: identity, permissions, rules, dry run, approvals"]
  Q["Query service: reporting model, scope, provenance"]
  M["Domain modules: Stock, Sales and invoices, Customers, People; later Purchases, Accounts, Time, Payroll"]
  K["Kernel: parties, items, accounts, documents, entries, events"]
  F["Foundation services: identity and roles, data dictionary, master data, rules engine, calendars, workflow, numbering, attachments"]
  D[("PostgreSQL")]
  A --> W
  W --> G
  W --> Q
  G --> M
  M --> K
  G --> F
  Q --> K
  K --> D
  F --> D
```

Packs (domain, country, trade) and the business's own setup are data loaded into the foundation and the modules.

The diagram shows the parts at run time. The table shows the layers of what is general and what is specific, from
the most general at the top:

| Layer | What is in it | Changed by | What it knows |
|---|---|---|---|
| 1. Core: kernel and foundation | The six kinds of record. Sign-in and identity; roles, permissions and scope; organisation units and dimensions; data dictionary and master data; rules, calculations and rate tables; calendars and working days; workflow and approvals; audit history; security; numbering; attachments | A release | No trade, no country, no business function |
| 2. Shared services | The command gate and `tql`; packs; the reporting model; import and export; pages and documents; connectors; agent tools | A release | The same |
| 3. Domain modules | ERP: Stock, Sales and invoices, Purchases, Accounts. CRM: Customers. HR: People; later Time and Payroll (decision 0020) | A release | One business function, not a trade |
| 4. Country packs | Tax, statutory rates and bands, required fields, public holidays, e-invoice formats, the fields of each government filing; with its country adapters (code, one per filing format) | A pack version | One country |
| 5. Trade packs | Fashion retail first; later, for example, a clinic or a law firm | A pack version | One kind of business |
| 6. The business's own set-up | Its units, dimensions, fields, rules, rate tables and roles | The owner, through commands | One business |

- A layer uses only the layers above it in this table. Nothing in a layer knows what sits below it. The full rules,
  for code, tables, packs and run time, with the checks that enforce them, are in `design/DEPENDENCIES.md`.
- Layers 4 to 6 are data only. Layer 3 is code plus a domain pack of data, so a business installs only the functions
  it needs: a firm can run People alone, with no Stock or Sales.
- Rules follow the same order (section 7): the nearer a layer is to the business, the more it may tighten, and the
  less it may loosen.

## 5. Kernel data model

Six kinds of record are shared by every module.

```mermaid
erDiagram
  ACTOR ||--o{ EVENT : makes
  EVENT ||--o{ DOCUMENT : creates
  DOCUMENT ||--|{ DOCUMENT_LINE : has
  DOCUMENT ||--o{ ENTRY : causes
  ENTRY ||--|{ ENTRY_LINE : has
  ENTRY ||--o| ENTRY : resolves
  ENTRY_LINE }o--|| ACCOUNT : moves
  ENTRY_LINE }o--o| PARTY : sub_ledger
  DOCUMENT }o--|| PARTY : with
  DOCUMENT_LINE }o--o| ITEM_VARIANT : of
  ENTRY_LINE }o--o| ITEM_VARIANT : counts
  ITEM ||--o{ ITEM_VARIANT : has
  PARTY ||--o{ PARTY_ROLE : plays
  ORG_UNIT ||--o{ ORG_UNIT : contains
  ORG_UNIT ||--o{ DOCUMENT : owns
```

| Record | Key content | Notes |
|---|---|---|
| Party | Identity, contacts, roles (customer, supplier, employee, own business; a pack can add more), custom fields | One party can play several roles |
| Item, variant | Name, kind, unit, attributes, barcodes, custom fields | Anything counted or sold: a good, a service, an hour of work, a day of leave. A variant is the thing counted; an item with no attributes has one |
| Account | Kind (money, quantity or boundary), code, name, parent | Money accounts form the chart of accounts. Quantity accounts hold counts of items: a stockroom holds goods, a leave account holds days. Boundary accounts stand for the outside world |
| Document, line | Type, number, status, party, dates, lines, custom fields, attachments | The paper people recognise; status changes only by commands |
| Entry, line | Posted or pending. Per line: account, item variant (for quantities), party (optional), quantity or amount, direction | Each entry balances per currency and per item variant |
| Event | Command name, inputs, actor, time, reason, source, idempotency key, what it wrote | Append-only; the audit trail and the basis of undo |

Design rules:

- **One model for money and stock.** Money moves between money accounts (double entry). Stock moves between
  location accounts. Stock enters and leaves the business through boundary accounts (suppliers, customers,
  adjustments), so stock entries balance too. A sale writes both in one transaction.
- **Append-only.** Entries and events are never updated or deleted. Master records and documents are versioned: a
  change adds a version; the current one is a view.
- **Holds.** An entry may be pending: it reserves stock or money without posting it, and is resolved once, by a new
  entry that posts or voids it. Balances keep three figures: posted, pending out, and available.
- **Sub-ledger.** An entry line may name a party, so "who owes us" and "whom we owe" are balances, not searches.
- **Structure inside a business.** Every document and entry line belongs to an organisation unit (a tree: division,
  branch, department, shop) and may carry dimensions the business defines (project, cost centre, channel). Entries
  balance for the business as a whole; a unit's or a project's result is a report, not a separate set of books. A
  unit that needs its own books is a separate business in a group.
- **Personal data sits outside the history.** Events and entries carry record ids; personal fields live in party
  records and can be erased by one audited function without breaking the hash chain.
- **The chain covers the event and the books.** An event's hash covers every part of it, each with its name and length, and a
  digest of every row it wrote: entries, lines, documents, links and statuses. A reason and the inputs' digest are covered
  through a salt, so that an erasure can take them away. The event is the last thing its transaction writes.
- **Entries are the truth; derived figures are caches.** Stock on hand, balances and "who owes" are derived from
  entries. For speed they are kept in balance tables that the posting function maintains (section 14), and a
  scheduled check proves they equal the entries.
- **Exact numbers.** Money is an integer of minor units with a currency. Quantities are decimals with a unit.
- **Two times.** Effective time (when it happened) and recorded time (when Ledger learned it).
- **Identifiers.** An internal unique id, a human-readable number per document type, and outside ids in a mapping table.

## 6. The command model

```mermaid
sequenceDiagram
  participant C as Caller (tql, agent, till)
  participant G as Gate (ledgerd)
  participant R as Rules engine
  participant D as PostgreSQL
  C->>G: command + inputs + key + reason + source
  G->>G: validate shape against the registry and the data dictionary
  G->>G: who is asking, with which role and scope
  G->>R: invariants, module rules, country and trade rules, business rules
  R-->>G: allow, refuse (rule id), or needs approval
  alt dry run
    G-->>C: what would be written, nothing stored
  else commit
    G->>D: one transaction: document, entries, event
    D-->>G: committed, or refused by a constraint
    G-->>C: result, or a refusal with the rule and the facts
  end
```

- **A command definition** holds its name, typed inputs, required permission, the rules that apply, the handler that
  turns inputs into documents and entries, and examples. Definitions live in a registry; modules and packs add to it.
- **Handlers are deterministic.** The same inputs on the same state produce the same writes.
- **Composite commands** are built from kernel steps (create document, post entry, change status), so a pack can
  define new commands without new low-level code.
- **Approvals** hold a validated command as a pending document until a named actor approves or rejects it.
- **Reversal** is generated from the event: the entries reversed, the document status moved, a new event linked to
  the original.

## 7. Rules

| Layer | Examples | Stored as | Changed by |
|---|---|---|---|
| Invariants | Entries balance; append-only; stock not sold twice | Database constraints and kernel code | A release |
| Module rules | An invoice needs a party and a tax code per line | Module definition | A release |
| Country rules | Tax rates and codes, required invoice fields, retention | Country pack, with effective dates | A pack version |
| Trade rules | Exchange within 14 days needs a receipt | Trade pack | A pack version |
| Business rules | Discount over 20% needs the owner; reorder below 5 | Rows in the rules table, with effective dates | The owner, through commands |

- A rule is **condition plus effect**. Effects: refuse, require approval, warn, start a follow-up command.
- Conditions are written in a small, side-effect-free subset of a CEL-style expression language over the command's
  inputs and a fixed set of read-only facts, and evaluated by our own small evaluator (a fixed menu of rule shapes
  can sit on top for owners).
- **Stricter wins.** Precedence, strictest first, is the order of the table: invariants, module, country, trade,
  business. A lower layer may add restrictions, never remove one.
- **Dated.** A rule applies by the document's effective date, so old documents stay valid under old rules.
- The agent may draft a rule from the owner's words. The stored rule is the structured form, shown back to the owner
  before it takes effect. The model plays no part in evaluating it.

**Rules judge; calculations compute.** A value that depends on other data (a tax, a leave entitlement, a statutory
contribution) is never worked out by a model or hidden in code for one customer:

| Part | Where it lives | Example: annual leave |
|---|---|---|
| The facts | Fields of a record, defined in the data dictionary, versioned with dates | The employee's grade and join date |
| The figures | A dated rate table, filled by a pack or the business | Days by grade and years of service |
| The formula | A calculation: named, versioned, dated, with declared inputs; the same expression syntax as rules | Look up the days, pro-rate the first year |
| The result | An entry or a document line, with the calculation, its version and its inputs recorded | Days credited to the employee's leave balance |
| A later change | The calculation's stated policy: post the difference, leave history as it is, or flag it | A promotion in July credits the extra days, linked to the promotion |

Layers apply as for rules: the country pack carries what the law requires, the trade or domain pack the usual
practice, the business its own tables. A rule can require that a business table never falls below the country's.

## 8. Identity and access

- **Actors** are people and agents. An agent actor is bound to the person or role it works for.
- **A permission** is (command or report subject, scope, limits). Scopes: all, an organisation unit and everything
  under it, a location, own records; later, named dimension values. Limits: amount, quantity, count per period.
- **Levels.** A group links businesses. A business is one legal entity and the unit of isolation. Inside it are
  organisation units, then locations. A role granted at a level applies below it; a rule set at a unit applies
  below it and can only tighten.
- **Sign-in.** Ledger keeps its own actors and roles. A business may connect its own identity provider for single
  sign-on: the provider proves who someone is, Ledger decides what they may do. One person can be an actor in
  several businesses. Agents and services never sign in through a provider; they use their own credentials.
- **Roles** are sets of permissions. Starter roles ship with the foundation; businesses add their own.
- **Separation of duties** is a rule: the raiser of a document cannot approve it.
- **Enforcement at two levels:** the gate checks permissions per command; PostgreSQL row-level security and column
  privileges enforce scope and hidden fields on every read.
- **Field visibility** comes from the data dictionary (for example cost price hidden from Staff).

## 9. Data dictionary and master data

- **Data dictionary.** Every field is a row: owner (core, pack or business), record type, name, type, required,
  default, allowed values, visibility, editability, personal-data flag, usable for grouping.
- **Storage.** Core fields are columns. Custom fields are stored in a typed JSON column validated against the
  dictionary on every command. A custom field can be promoted to a generated, indexed column without changing its
  meaning.
- **Custom record and document types** are declared by packs and stored in the same kernel tables.
- **Master data rules** per record type: match keys for duplicates, which source wins on conflict, required
  fields, changes that need approval. Merge is a command; the merged records remain in history.
- **Company profile.** The business's whole setup (packs, fields, roles, rules, numbering, locations, tax
  registration) can be exported as one file and applied elsewhere.

## 10. Packs

A pack is a versioned bundle of data, installed and removed through commands:

| Part of a pack | Example |
|---|---|
| Record and document types, fields | A tailoring order; a season field on items |
| Commands composed from kernel steps | `exchange.record` |
| Rules, with effective dates | Return windows; required invoice fields |
| Rate tables and calculations | Tax rates; leave entitlement by grade; contribution bands |
| Party roles and item kinds | Employee; patient; a billable hour |
| Reporting subjects and measures | Sell-through by season |
| Templates and labels | Invoice layout; Chinese labels |
| Agent instructions | When and how to use the pack's commands |

Kinds: **domain modules** (the standard model of a business function), **country packs** (policies), **trade packs**
(one kind of business). The core names no trade: a new industry is a trade pack, sometimes a domain module, and a
simulated world to prove it (`design/EXPLORATION.md`, E20). Precedence follows section 7. A pack cannot loosen an invariant, and cannot contain code
that runs inside the kernel. Code extensions (connectors, custom handlers) run outside, under their own actor, and
write only through commands.

## 11. Reporting model

- **Subjects** are read-only views over the kernel (sales lines, stock on hand, stock moves, receivables, customers,
  tax), already filtered by row-level security.
- **Measures** are named expressions with one definition and a version (revenue, units sold, gross margin, stock
  value). **Groupings** and **filters** are typed.
- **The query contract** is structured: measure, groupings, filters, period. `ledgerd` builds the SQL. Callers never
  send SQL.
- **Provenance** comes back with every result: definitions and versions, as-of time, filters, row count, and a way
  to list the source documents.
- **New measures** are data: defined from existing measures and fields, approved, versioned.
- **Starter reports** are saved queries, not code.

## 12. Agent integration

- **TensorQuay Agent is the face (decision 0019).** Its install sets up the model; people talk to it on the web. The
  Ledger is its business plugin, installed in one step: a connector, a skill, a profile, an environment with `tql`.
  The Ledger holds no model and has no screen but the approval page.
- **Tools on demand.** Besides one MCP tool per command, a compact MCP offers three tools (list, describe, run), and
  the skill carries a reference generated from the installed Ledger. The prompt stays small whatever the Ledger holds.
- **Who is who.** The person who installs the Ledger from their Agent account is its owner. Each person collects their
  own agent's key from the approval page and keeps it in their own Agent keys; nobody holds another's.
- **Two paths, one gate.** The agent's first path is `tql`, run in its sandbox shell. Each command and the report
  query are also published as tools over MCP, with inputs, an example and the applicable rules. Both are generated
  from one registry and hit the same gate.
- **Three things hold on either path.** The agent has its own identity and never more access than the person it is
  working for, and every change records both. Its credential never enters its sandbox: the agent's gateway attaches
  it on the way out and states whose conversation it is. And the agent cannot approve.
- **Loop.** Describe, propose with dry run, compare the dry-run result with the request, commit or ask a person.
- **Refusals are instructions.** The error object says which rule failed and what would satisfy it.
- **Memory.** The agent reads facts from Ledger. It does not rely on recalled conversation for stock, money or
  promises.
- **Containment.** Text from customers and files is data. It cannot grant permissions; the worst it can do is make
  the agent propose a command the gate then judges like any other.
- **Approvals come from people, outside the model.** A person approves in `tql`, or on the Ledger's approval page with
  their authenticator, reached by the link the chat shows (decision 0014). An agent actor cannot hold an approval
  permission.
- **Without a model,** `tql` does everything.

## 13. Connectors and events

- **Outbox.** Every committed event is available on an ordered feed. Connectors and extensions read it; they never
  read tables directly.
- **Inbound.** A connector turns outside data (a spreadsheet row, a marketplace order) into commands with a stable
  key, so re-imports are safe.
- **Version 1:** spreadsheet import and export; an entries export for accounting packages; PDF receipts and invoices.
- **Later:** marketplaces, e-invoice networks, accounting sync, WhatsApp. Each is a separate process with its own
  actor and permissions.
- **Country adapters (decision 0020).** A government filing (Singapore's IR8A for the Auto-Inclusion Scheme, the CPF
  contribution file, the GST return) is an adapter: one format, made from the Ledger's records with the country
  pack's field mapping. It makes a file first; sending through a government's API comes later. Each filing is
  approved by a person and kept as a document.

## 14. PostgreSQL design

- **One database.** A `kernel` schema, a `foundation` schema, one schema per module, a `reporting` schema of views.
- **Privileges.** `ledgerd` connects with a role that cannot insert, update or delete on kernel tables. It writes
  through a small set of database functions (post an entry, resolve a hold, add a master record, add a version, create
  a document, move a status, append an event, redact a party) that enforce the invariants **(proposal)**. Command logic stays in the service, where it is easy to test.
- **Constraints.** Deferred constraint triggers check that each entry balances at commit. Update and delete are
  revoked on entries and events. Foreign keys throughout.
- **Stock safety.** Selling takes a row lock on the variant's balance row for the location and checks what is
  available (posted, less what is held), so two sales cannot take the same last pair. Locks are always taken in the
  same order, so they cannot deadlock.
- **Row-level security** for scope: unit, location, own records. Column privileges and views for hidden fields. The
  service's role does not own the tables.
- **One business in one database, for now.** Every table still carries the business, every key begins with it, and
  the kernel functions read the business from the session, never from an argument. Those seams keep the way open to
  a hosted service, where row-level security by business is added (`design/DEPENDENCIES.md`, section 9).
- **Balances** are maintained tables updated inside the posting function, with a reconciliation job against the
  entries.
- **Growth.** Entries and events are partitioned by month. A small shop needs no tuning.
- **Migrations.** Forward-only, versioned, tested against a copy of real-shaped data.

## 15. Deployment

| Mode | What runs | When |
|---|---|---|
| Single box | `ledgerd` and PostgreSQL in containers, beside TensorQuay Agent; `tql` as one binary on any machine that may reach `ledgerd` | Version 1 |
| Hosted, in the cloud | The same service and the same schema for many businesses (tenants). A business lives in a shared database, isolated by row-level security, or in a database of its own; it can move between them. Businesses of one owner can be linked in a group | Later (phase 3). The foundation keeps the seams; isolation between businesses is built and tested with the hosted service |

One-command install. Backups are standard PostgreSQL dumps plus write-ahead logs; restore is documented and tested.
It runs without internet after install.

## 16. Quality strategy

The full plan is in `VERIFICATION.md`: levels of proof from unit tests to real use, a seeded business simulator (first world: a shop) with an independent answer
key, real data, and what a green run means. In short:

- **Invariant tests.** Property tests generate random command sequences and assert that entries balance, stock never
  goes negative without permission, and history is never altered.
- **Bypass tests.** Attempts to write around the gate (direct SQL as the service role, malformed commands, replayed
  keys) must fail.
- **Golden data sets.** Fictional shops with known answers. Our existing invoice-matching and bank-to-ledger
  sample sets become the first accounting fixtures.
- **Determinism tests.** The same commands on the same state give byte-identical results and reports.
- **Agent evaluations.** Scripted tasks ("record this sale", "what sold best?") run against a local model and a
  hosted one; pass means the right commands were committed, judged from the record.
- **Every change** runs the full suite before merge.

## 17. Technology

| Part | Choice | Why |
|---|---|---|
| Service and CLI | Rust; one static binary each for `ledgerd` and `tql` | Decided by the founder. Correctness and type safety for money and stock; same stack as TensorQuay Agent's gateway |
| Database access | Compile-time checked SQL | Queries verified against the schema at build time, as the agent does |
| Database | PostgreSQL, a currently supported major version | Constraints, row-level security, JSON, partitions, mature backup |
| API | HTTP with JSON; MCP adapter generated from the registry | Simple for `tql`, the agent and any later screen |
| Screens | React with TypeScript, only where a screen is needed: the counter till, and sign-up for the hosted service | Decided by the founder. Version 1 has no screens |
| Rule conditions | Our own small evaluator; the syntax is a subset of a well-known expression language | Exact numbers with no floating point; a rule can be type-checked when saved and shown back in words (`design/EXPLORATION.md`, E6) |
| Licence | Apache-2.0, open source | The founder's decision of 23 November 2026 |

Alternatives considered: building on an existing open-source ERP's data model (large, screen-first, hard to make
agent-first); pure event sourcing with no relational model (harder reporting and constraints); enforcing rules only
in application code (one bug away from broken books).

## 18. Decisions to record

Each becomes a short decision record before the related code is written.

1. Decided (the founder, 23 November 2026): a separate product with its own repository, open source under Apache-2.0.
2. Decided (the founder, 23 November 2026): the command-line interface is first class; PostgreSQL is the store;
   end-to-end verification is a release condition.
3. Decided (the founder, 23 November 2026): the command is named `tql`.
4. Our own kernel (assumed) versus adopting an existing open model.
5. Decided (the founder, 23 November 2026): Rust for the service and the command line; React with TypeScript for
   any screen.
6. Writes through database functions versus service-only privileges.
7. Decided (the architect, at the founder's request): rule conditions are evaluated by our own small evaluator,
   with a subset of a well-known expression syntax. A fixed menu of rule shapes can sit on top for owners.
8. Custom fields: typed JSON with promotion (assumed) versus a column per field.
9. Decided (the founder, 24 November 2026): Ledger can run as a hosted service with isolated tenants. Designed: one
   code base; a shared database with row-level isolation by default, a database of its own for a business that
   needs it.
10. Offline till: none in version 1 (assumed) versus local-first sync.
11. Costing method for stock in version 1: average cost (assumed).
12. Decided (decision 0019, 17 December 2026): each person's agent has its own Ledger key, held by the Agent's
    gateway, which swaps it in for a stand-in on the way out; the owner is bound at install from their Agent account.
13. Decided (the founder, 24 November 2026): no web application in version 1; one screen, the counter till, when a
    shop runs live.
14. Decided (the founder, 24 November 2026): the structure of group, business, organisation units, locations and
    dimensions; single sign-on through the business's own identity provider.
15. Decided (decision 0014, 8 December 2026): a person approves on the Ledger's approval page with their
    authenticator; the chat shows the link (decision 0019).
16. Decided (the founder, 24 November 2026): the architect designs the layers and their dependencies
    (`design/DEPENDENCIES.md`). The core knows no trade; industries are tracks of packs and modules on shared
    services.

## 19. Detailed design documents

The detailed design is organised by phase in `design/`, with the exploration behind it and a review against this
document and the PRD.

| Topic | Where it is designed |
|---|---|
| What proven systems do, options and choices | `design/EXPLORATION.md` |
| Verification: simulator, answer key, case format, suite runner | `design/phase-0-foundation.md`, sections 2, 5 and 16 |
| Kernel schema, functions, privileges | `design/phase-0-foundation.md`, section 4 |
| Command registry, gate, `tql` | `design/phase-0-foundation.md`, sections 5, 6 and 11 |
| Rules engine and approvals | `design/phase-0-foundation.md`, sections 5, 9 and 10 |
| Identity and access | `design/phase-0-foundation.md`, section 8, extended in each phase |
| Data dictionary and master data | `design/phase-0-foundation.md`, section 4; import in `design/phase-1-first-shop.md` |
| Packs | `design/phase-1-first-shop.md`, section 4.3; the registry in `design/phase-3-platform.md` |
| Reporting model | `design/phase-1-first-shop.md`, sections 4, 5 and 11 |
| Modules: Stock, Sales and invoices, Customers | `design/phase-1-first-shop.md` |
| Singapore pack and fashion pack | `design/phase-1-first-shop.md`, sections 2 and 4 |
| Agent integration | `design/phase-1-first-shop.md`, sections 5, 6 and 9 |
| Purchases, Accounts, connectors, e-invoice | `design/phase-2-connected.md` |
| Hosted service, pack registry, People | `design/phase-3-platform.md` |
| Operations | Section 15 of each phase document |
| Second pass against the PRD and this document | `design/DESIGN-REVIEW.md` |
