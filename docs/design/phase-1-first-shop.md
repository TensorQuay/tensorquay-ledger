# Phase 1: First Shop. Detailed Design

| | |
|---|---|
| Status | Draft v0.1. No code exists yet. |
| Date | 23 November 2026 |
| Parents | `../PRD.md`, `../ARCHITECTURE.md`, `../VERIFICATION.md`, `README.md`, `phase-0-foundation.md` |

## 1. Scope and exit test

Phase 1 turns the foundation into something a shop can run. With phase 0 it makes version 1.

| In | Out (later phases) |
|---|---|
| Packs: format, install, upgrade, remove | Purchases, Accounts, bank matching, closed periods: phase 2 |
| Modules: Stock; Sales and invoices; Customers | Marketplace connectors, e-invoice submission, accounting sync: phase 2 |
| Singapore country pack; fashion retail trade pack | Hosted service, partner packs, People: phase 3 |
| The reporting model and eight starter reports | |
| Install, guided setup, company profile, import from spreadsheets | |
| Exports; receipts and invoices as PDF | |
| Agent tools over the Model Context Protocol; agent evaluations | |
| Ways in without a web application: `tql`, the agent in chat, approval by a button in chat, reports and records as pages (files) | The counter till and single sign-on: phase 2 |
| The full simulator: scenarios, planted cases, profiles | |

**Exit test:** the scenario suite is green; our own company books run in Ledger; one pilot shop completes two weeks
in shadow mode with matching counts.

## 2. Development plan

| No. | Work package | Size | Depends on | Done when |
|---|---|---|---|---|
| P1-01 | Packs: manifest format, install, upgrade, remove | L | Phase 0 | A pack installs and removes cleanly; it cannot loosen an invariant |
| P1-02 | Stock module | L | P1-01 | Receive, move, count, adjust and reorder cases pass; average cost matches the answer key |
| P1-03 | Sales and invoices module | L | P1-02 | Sale, invoice, payment, refund and exchange cases pass to the cent |
| P1-04 | Customers module | M | P1-01 | History, follow-ups and consent cases pass |
| P1-05 | Singapore pack | M | P1-03 | Tax cases pass, including a rate change on a date; each rule quotes the tax authority's page (decision 0021) |
| P1-06 | Fashion retail pack | M | P1-02, P1-04 | Variants, seasons, exchanges and sell-through work from pack data alone |
| P1-07 | Reporting model and starter reports, with roll-up by organisation unit and grouping by dimension | L | P1-03 | Every starter report equals the answer key under every role's scope |
| P1-08 | Install, guided setup, company profile | M | P1-05, P1-06 | A second branch is set up from an exported profile |
| P1-09 | Import with proposed mapping and dry run | L | P1-08 | Messy spreadsheets import twice with the same result; duplicates are flagged |
| P1-10 | Exports; receipts and invoices as PDF | M | P1-03 | The entries export balances; documents render with gap-free numbers |
| P1-11 | Agent tools, agent instructions, agent evaluation harness | L | P1-07 | Agent runs are scored from the record on a local and a hosted model |
| P1-12 | Ways in without screens: report and record pages as files, table output in `tql`, approval by a button in chat | M | P1-07, P1-11 | A person can read any report and approve a held command without `tql` and without a model in the path |
| P1-13 | Simulator: full scenarios, planted cases, three profiles | L | P1-03 | Two years of the busy-shop profile run and match |
| P1-14 | Our own books; pilot shadow mode; phase exit | M | all | The exit test above |

Estimated effort: 7 M, 7 L, about 84 working days.

**Two kinds of package.** Shared services, needed by every industry: P1-01, P1-07, P1-08, P1-09, P1-10, P1-11 and
P1-12. The shop track (the ERP and CRM modules, the Singapore and fashion packs, the shop world of the simulator):
P1-02 to P1-06, P1-13 and P1-14. A second track, such as People, can start once the shared services exist; it does
not wait for the shop track (`EXPLORATION.md`, E20).

## 3. Design overview

```mermaid
flowchart TB
  subgraph ways["Ways in"]
    TQL["tql"]
    CHAT["Approval buttons in chat, through the agent gateway"]
    MCP["Agent tools (MCP adapter)"]
  end
  API["ledgerd API"]
  GATE["Gate (phase 0)"]
  subgraph mods["Modules and packs"]
    STOCK["Stock"]
    SALES["Sales and invoices"]
    CUST["Customers"]
    PACKS["Pack loader: Singapore, fashion retail"]
  end
  QRY["Query service: reporting model"]
  IMP["Importer"]
  REN["Renderer and exporter"]
  PG[("PostgreSQL")]
  FS["File store"]
  TQL --> API
  CHAT --> API
  MCP --> API
  API --> GATE --> mods --> PG
  API --> QRY --> PG
  API --> IMP --> GATE
  API --> REN --> FS
  PACKS --> PG
```

A module is a set of command definitions, document types, rules and views registered with the gate. Modules write
nothing themselves: their handlers return plans, and the kernel writer applies them (phase 0, section 5).

**Commands added in phase 1**

| Group | Commands |
|---|---|
| Packs | `pack.install`, `pack.upgrade`, `pack.remove` |
| Stock | `stock.receive`, `stock.move`, `stock.adjust`, `stockcount.open`, `stockcount.record`, `stockcount.post`, `reorder.set` |
| Sales | `price.set`, `quote.create`, `quote.accept`, `sale.record`, `invoice.issue`, `payment.record`, `refund.record`, `exchange.record` |
| Customers | `customer.add`, `customer.note`, `consent.record`, `followup.add`, `followup.done` |
| Setup | `location.add`, `taxreg.set`, `profile.export`, `profile.apply` |
| Import and export | `import.upload`, `import.map`, `import.preview`, `import.apply`, `import.cancel`, `import.close`, `export.run`, `document.render` |
| Reports | `report.query`, `report.save`, `report.page`, `measure.define` |
| People in chat | `identity.link`, `identity.unlink`, `approvalhandle.issue`, `approvalhandle.redeem` |

**How a sale is posted.** Two pairs at S$60 each, tax-inclusive, paid in cash:

| Entry | Lines |
|---|---|
| Stock | Shop location −2 of the variant; customers boundary account +2 |
| Money | Cash +120.00; Sales −110.09; GST output −9.91; Cost of goods sold + (2 × average cost); Inventory − (2 × average cost), tagged with the variant |

Average cost per variant is the Inventory value for the variant divided by its quantity on hand, both read from
`balance`. No separate cost table exists to drift.

## 4. Database design

### 4.1 New tables

| Schema and table | Key columns | Notes |
|---|---|---|
| `kernel.document_link` | `from_document_id`, `to_document_id`, `kind` (refund_of, payment_for, exchange_of, accepted_as, counted_by) | Ties a refund to its sale, a payment to its invoice |
| `foundation.pack` | `code`, `kind` (domain, country, trade), `publisher` | |
| `foundation.pack_version` | `pack_code`, `version`, `manifest`, `sha256` | The manifest as installed |
| `foundation.pack_install` | `pack_code`, `version`, `status`, `installed_event_id` | |
| `foundation.pack_object` | `pack_code`, `object_kind`, `object_key` | Every row a pack created, so removal is clean |
| `foundation.template` | `doc_type`, `name`, `body_ref`, `origin` | Receipt and invoice layouts |
| `foundation.label` | `key`, `lang`, `text`, `origin` | English and Simplified Chinese at first |
| `foundation.identity` | `actor_id`, `provider`, `subject`, `verified_at`, `status` | A way a person is known outside Ledger. In phase 1: a chat account, linked by a one-time code. Phase 2 adds sign-in providers |
| `foundation.approval_handle` | `id`, `pending_command_id`, `approver_actor_id`, `token_hash`, `expires_at`, `used_event_id` | A one-time handle behind an approval button: bound to one held command and one person |
| `foundation.import_batch` | `id`, `kind`, `attachment_id`, `mapping`, `status`, `stats` | One uploaded file |
| `foundation.import_row` | `batch_id`, `row_no`, `raw`, `proposed_command`, `outcome`, `event_id` | Key for idempotency: batch and row |
| `mod_stock.reorder_point` | `variant_id`, `location_account_id`, `min_qty`, `target_qty` | |
| `mod_sales.price` | `variant_id`, `price_minor`, `currency`, `tax_inclusive`, `valid_from`, `valid_to` | Dated; changed only by `price.set` |
| `mod_sales.tax_code` | `code`, `rate_bp`, `valid_from`, `valid_to`, `origin` | A view over the foundation's rate table `tax`, filled by the country pack; rate in basis points |
| `mod_sales.payment_method` | `code`, `name`, `money_account_id` | Cash, card, bank transfer, local instant payment |
| `mod_customers.consent` | `party_id`, `channel`, `status`, `source`, `event_id`, `at` | Append-only |
| `reporting.subject` | `code`, `view_name`, `scope_column`, `origin` | |
| `reporting.measure` | `code`, `subject_code`, `expression`, `version`, `origin`, `status` | Business-defined measures combine existing ones |
| `reporting.grouping` | `code`, `subject_code`, `column_name`, `data_type` | Custom fields marked groupable appear here. Organisation unit (with roll-up of the tree) and every dimension are groupings from the start |
| `reporting.saved_report` | `code`, `query`, `origin` | The eight starter reports are rows |

**Document types** are data in `foundation.record_type` with their moves in `foundation.workflow_move`: `quote`,
`sale`, `invoice`, `payment`, `refund`, `stock_receipt`, `stock_move`, `stock_count`, `stock_adjustment`, `task`.

**Reporting views** (read-only, under row-level security): `reporting.sales_line`, `reporting.stock_on_hand`,
`reporting.stock_move`, `reporting.receivable`, `reporting.customer`, `reporting.tax`, `reporting.returns`.

### 4.2 Entity-relationship diagram (additions to phase 0)

```mermaid
erDiagram
  DOCUMENT ||--o{ DOCUMENT_LINK : links_from
  DOCUMENT ||--o{ DOCUMENT_LINK : links_to
  ITEM_VARIANT ||--o{ PRICE : priced_at
  ITEM_VARIANT ||--o{ REORDER_POINT : reorders_at
  ACCOUNT ||--o{ REORDER_POINT : at_location
  ACCOUNT ||--o{ PAYMENT_METHOD : settles_into
  DOCUMENT_LINE }o--o| TAX_CODE : taxed_by
  PARTY ||--o{ CONSENT : gives
  PACK ||--|{ PACK_VERSION : released_as
  PACK ||--o{ PACK_INSTALL : installed_as
  PACK_INSTALL ||--o{ PACK_OBJECT : created
  IMPORT_BATCH ||--|{ IMPORT_ROW : has
  IMPORT_ROW }o--o| EVENT : became
  SUBJECT ||--o{ MEASURE : measured_by
  SUBJECT ||--o{ GROUPING : grouped_by
  SAVED_REPORT }o--|| SUBJECT : asks
  ACTOR ||--o{ IDENTITY : known_as
  PENDING_COMMAND ||--o{ APPROVAL_HANDLE : offered_as
  ACTOR ||--o{ APPROVAL_HANDLE : may_redeem
  PRICE {
    uuid variant_id FK
    bigint price_minor
    text currency
    boolean tax_inclusive
    timestamptz valid_from
    timestamptz valid_to
  }
  TAX_CODE {
    text code PK
    int rate_bp
    timestamptz valid_from
    timestamptz valid_to
  }
  MEASURE {
    text code PK
    text subject_code FK
    text expression
    int version
  }
```

### 4.3 A pack manifest

A pack is one file. Installing it runs ordinary commands, so every row it creates has an event and an origin.

| Section | Holds |
|---|---|
| `pack` | Code, kind, version, publisher, what it requires |
| `record_types`, `fields` | New document types and fields |
| `workflow` | Status moves per document type |
| `commands` | Composite commands: an input schema and a list of kernel steps with expressions |
| `rules` | Layer (country or trade), condition, effect, effective dates |
| `rate_tables`, `calculations` | Dated figures and the formulas that use them, each with declared inputs and a policy for later changes |
| `party_roles`, `item_kinds` | What a party or an item can be in this domain or trade |
| `tax_codes`, `accounts`, `payment_methods`, `numbering` | Country data |
| `subjects`, `measures`, `reports` | Reporting additions |
| `templates`, `labels` | Layouts and wording |
| `agent` | Instructions for the agent on when to use the pack's commands |

A manifest contains data only. Composite commands may use only the kernel steps (create document, post entry, add
version, set status, link documents). Upgrades add versions and never rewrite history; removal is refused while
documents of the pack's types exist.

## 5. Services design

```mermaid
classDiagram
  class Module {
    <<interface>>
    +definitions() CommandDefinition[]
    +views() View[]
  }
  class StockModule
  class SalesModule
  class CustomersModule
  class PackLoader {
    +verify(manifest) Report
    +install(manifest, ctx) Outcome
    +upgrade(code, manifest, ctx) Outcome
    +remove(code, ctx) Outcome
  }
  class CompositeHandler {
    +steps
    +plan(inputs, state) Plan
  }
  class TaxCalculator {
    +tax(line, tax_code, at) Money
  }
  class PriceBook {
    +price(variant, at) Price
  }
  class CostTracker {
    +average_cost(variant, state) Money
  }
  class QueryService {
    +run(query, actor) Result
    +drill_down(query, row) DocumentRef[]
  }
  class QueryBuilder {
    +build(query, model) Sql
  }
  class ReportingModel {
    +subjects
    +measures
    +groupings
  }
  class Importer {
    +propose_mapping(batch) Mapping
    +preview(batch) RowOutcome[]
    +apply(batch) Stats
  }
  class Renderer {
    +render(document, template) Attachment
    +page(report_or_record, actor) Attachment
  }
  class ApprovalHandles {
    +issue(pending, approver) Handle
    +redeem(handle, chat_identity, decision) Outcome
  }
  class Exporter {
    +export(subject, format, actor) Attachment
    +entries(period, actor) Attachment
  }
  class McpAdapter {
    +tools() Tool[]
    +call(tool, args, actor) Outcome
    +instructions() Text
  }
  Module <|.. StockModule
  Module <|.. SalesModule
  Module <|.. CustomersModule
  SalesModule --> TaxCalculator
  SalesModule --> PriceBook
  SalesModule --> CostTracker
  StockModule --> CostTracker
  PackLoader --> CompositeHandler : registers
  QueryService --> QueryBuilder
  QueryBuilder --> ReportingModel
  McpAdapter --> QueryService
  Importer ..> Module : issues commands
  Renderer --> QueryService
```

- **Modules** are compiled in; **packs** add data and composite commands at run time. Both end in the same registry.
  A module's data is a domain pack, so a business installs only the functions it needs.
- **The tax calculator** takes the tax code valid at the document's effective date, computes per line, and rounds as
  the country pack states. It runs the country pack's tax calculation (phase 0, section 5), whose policy for later
  changes is `keep`: a new rate never alters a past document. Average cost has the same policy.
- **The query service** accepts only the structured query (measures, groupings, filters, period). The builder turns
  it into SQL from the reporting model's own definitions, runs it as `ledger_read` with the caller's session set, under
  a time limit, and returns the result with its provenance.
- **Business-defined measures** are arithmetic over existing measures only, so they cannot reach outside the model.
- **The importer** never writes rows itself. It turns each spreadsheet row into a command, previews all of them with
  dry runs, and applies them through the gate with a key per row. Master records come in through the importer;
  past documents come in as a file of commands through `tql apply`. Every record type can be exported.
- **The MCP adapter** lists one tool per command, plus `report_query`, `record_get` and `describe`. Tool
  descriptions and schemas come from the registry. A tool call is an API call as the agent's own actor. The agent
  passes the dry run's state token back with the commit, so what it previewed is what is written.
- **No web application** (`EXPLORATION.md`, E19). People read through `tql` (tables in a terminal, JSON elsewhere)
  and through files: the renderer turns any report or record into one page, HTML or PDF, that `tql` saves or the
  agent sends in chat. A page is a snapshot with its time, filters and definitions printed on it, not a live screen.
- **Approval by a button in chat.** The agent's gateway, not the model, reads the event feed as a service actor.
  For each `approval.request` event it asks Ledger for a one-time handle for each person who may approve, and sends that person
  a message with the preview and two buttons. A tap comes back to the gateway, which redeems the handle with the
  person's chat identity. Ledger checks that the handle is unused, that the chat identity is linked to that person,
  and the usual permission and separation of duties, then commits with the person as the actor. The handle never
  appears in text a model reads or writes. `tql approval approve` remains the path that needs no gateway.

## 6. Messages and communication

**New HTTP endpoints**

| Method and path | Purpose |
|---|---|
| `POST /v1/query`, `POST /v1/query/drill` | Run a report query; list the documents behind a row |
| `POST /v1/imports`, `POST /v1/imports/{id}/map`, `.../preview`, `.../apply` | The import steps (also commands) |
| `GET /v1/files/{sha256}` | Fetch a rendered document or export, if permitted |
| `POST /v1/pages` | Render a report or a record as one page; returns a file reference |
| `POST /v1/approvals/{id}/handles`, `POST /v1/approvals/redeem` | Issue a one-time approval handle to the chat gateway; redeem it when the person taps |
| `POST /mcp` | The Model Context Protocol endpoint for the agent |

**Agent communication.** The agent runs `tql` in its sandbox, or calls tools over MCP. On either path three things
hold (F-AG-6 to F-AG-8). The call carries the agent's own actor credential, which never enters the sandbox: the
agent's gateway attaches it on the way out (the mechanism is to be agreed with the TensorQuay Agent team). The
gateway also states which person the conversation belongs to, as a chat identity; Ledger maps it to its own actor,
limits the agent to that person's access, and records both on the event. And the agent cannot approve. Each
tool call names its source: the conversation and message it answers, which lands in the event's `source`.

**Asynchronous jobs added:** document rendering; import apply for large files; the nightly reconciliation of
balances; low-stock checks that create follow-up tasks; refresh of report caches where a subject is cached.

**Notices to people.** The chat gateway reads the event feed as a service actor and sends approval requests and
low-stock notices to the right people. No new mechanism.

**Events** of note for consumers: `ledger.approval.request`, `ledger.sale.record`, `ledger.refund.record`, `ledger.stock.receive`,
`ledger.stockcount.post`, `ledger.price.set`, `ledger.pack.install`, `ledger.import.apply`.

## 7. Audit

| Added in phase 1 | Design |
|---|---|
| Receipts and invoices | Numbers come from the locked counter: no gaps, no reuse. The rendered PDF is stored by hash and linked to the document |
| Price changes | `price.set` adds a dated row; the old price remains for old documents |
| Refunds and exchanges | Linked to the original sale by `document_link`; the refund names who approved it |
| Stock counts | The count as recorded, the difference, the adjustment and its reason are all kept |
| Imports | The file's hash, the mapping used, and each row's outcome; a re-import is visible as replays |
| Exports | Every export is an event; exports with cost or personal fields are also in `access_log` |
| Packs | Publisher, version and manifest hash at install; every object a pack created is listed |
| Agent actions | The actor, the principal it worked for, and the conversation and message that asked |
| Approvals in chat | The person as actor, the gateway as the path, the chat message as source, and the handle used. A handle works once |
| Pages | A rendered page is stored by hash with the query, the time and the reader; pages with cost or personal fields are in `access_log` |
| Tax | Each line stores the tax code and the amount computed, so a later rate change cannot alter history |

## 8. Roles, permissions and data access control

**Permissions for the phase-1 commands.** "Limit" means the business sets an amount.

| Command group | Owner | Manager | Staff | Accountant | Assistant agent | Back-office agent |
|---|---|---|---|---|---|---|
| `sale.record`, `quote.*` | Yes | Yes | Yes, own location | | Yes, as its principal | Yes |
| `invoice.issue`, `payment.record` | Yes | Yes | Limit | | | Yes, limit |
| `refund.record`, `exchange.record` | Yes | Limit | Small limit, else approval | | Proposes; approval needed | Limit |
| Discounts | Any | Limit | Small limit | | As its principal | Limit |
| `stock.receive`, `stock.move` | Yes | Yes | Yes, own location | | | Yes |
| `stock.adjust`, `stockcount.post` | Yes | Yes | Approval needed | | | Approval needed |
| `price.set` | Yes | Approval needed | | | | Proposes |
| `customer.*`, `followup.*`, `consent.record` | Yes | Yes | Yes | | Yes | Yes |
| `import.*`, `profile.*`, `pack.*` | Yes | | | | | Proposes |
| `report.query` subjects | All | All | Sales and stock of own location | All, read | As its principal | As its principal |
| `export.run`, entries export | Yes | Yes | | Yes | | Yes, logged |
| `identity.link`, `identity.unlink` | Yes | Own | Own | Own | | |

**Data access**

| Control | Design |
|---|---|
| Location scope | Staff grants list their locations; row-level security filters documents, entries and balances by location |
| Cost and margin | Field class `cost`: hidden from Staff and the Assistant agent; the margin measure requires it |
| Customer data | Field class `personal`: visible to roles that serve customers; exports are logged; consent is checked before any contact task |
| Reports | A subject is a permission; a measure that uses a hidden field class is refused, not silently reduced |
| The agent | Never more than its principal. The Assistant agent serving a staff member sees that staff member's location only |
| Organisation units | A grant at a unit shows that unit and everything under it; reports roll up the tree and say which units they covered |
| Chat identities | A chat account is linked to one actor by a one-time code. An approval handle is bound to one held command and one person, works once and expires |
| The chat gateway | A service actor that may only read approval requests, issue handles and redeem them. It can never approve by itself: a redeem without a valid handle and a linked identity is refused |

## 9. Sequence diagrams

### 9.1 A sale

```mermaid
sequenceDiagram
  participant T as tql or the agent
  participant G as Gate
  participant S as Sales handler
  participant R as Rules
  participant K as Kernel functions
  participant J as Jobs
  T->>G: sale.record with lines, payment, key
  G->>G: authenticate, validate, authorize for the location
  G->>S: load prices, tax codes, balances with row locks
  S->>S: price, tax per line, average cost
  S-->>G: plan with a sale document, a stock entry and a money entry
  G->>R: discount limit, stock available, country and trade rules
  R-->>G: allow
  G->>K: create_document, post_entry twice, append_event
  K-->>G: committed
  G->>J: render the receipt
  G-->>T: sale number, totals, event id
```

### 9.2 An exchange for another size

```mermaid
sequenceDiagram
  participant T as tql or the agent
  participant G as Gate
  participant S as Sales handler
  participant K as Kernel functions
  T->>G: exchange.record for sale S-000120, return 38, take 39
  G->>S: load the original sale and balances
  S-->>G: plan with a refund linked to the sale and a new sale linked to the refund
  G->>G: rules for the return window and price difference
  G->>K: both documents, four entries, one event
  K-->>G: committed
  G-->>T: stock of 38 up one, stock of 39 down one, difference settled
```

### 9.3 Import from a spreadsheet

```mermaid
sequenceDiagram
  participant O as Owner
  participant A as Agent
  participant G as Gate
  participant I as Importer
  O->>A: here is my item list
  A->>G: import.upload the file
  A->>G: describe import to see headers and samples
  A->>G: import.map with columns to fields and two new custom fields
  G->>I: validate the mapping against the data dictionary
  A->>G: import.preview
  I->>G: dry run one command per row
  G-->>A: outcomes per row, likely duplicates, problems
  A-->>O: summary and questions
  O->>A: approve
  A->>G: import.apply
  I->>G: commit each row with key batch and row number
  G-->>A: applied, skipped and failed counts
```

### 9.4 A report question

```mermaid
sequenceDiagram
  participant A as Agent or tql
  participant Q as Query service
  participant B as Query builder
  participant P as PostgreSQL
  A->>Q: units_sold by size, last 30 days, one shop
  Q->>Q: is the subject permitted, are the field classes held
  Q->>B: build from the model definitions
  B-->>Q: SQL and the definitions used
  Q->>P: run as ledger_read with the session set, time limit
  P-->>Q: rows already filtered by row-level security
  Q-->>A: result, definitions and versions, as-of time, filters, row count
```

### 9.5 The agent meets a refusal

```mermaid
sequenceDiagram
  participant C as Customer message
  participant A as Agent
  participant G as Gate
  participant M as Manager
  C->>A: please refund my order
  A->>G: refund.record, dry run
  G-->>A: needs approval, rule refund-limit, limit and amount
  A->>G: refund.record, commit
  G-->>A: waiting for approval, pending id
  A-->>C: your refund is with the manager
  M->>G: approval.approve
  G-->>M: committed
  A->>G: record.get the refund
  A-->>C: refund done
```

### 9.6 Installing a pack

```mermaid
sequenceDiagram
  participant O as Owner or tql
  participant G as Gate
  participant L as Pack loader
  O->>G: pack.install fashion-retail, dry run
  G->>L: verify the manifest
  L-->>G: objects to create, nothing that loosens a higher layer
  G-->>O: preview of fields, types, rules, measures
  O->>G: pack.install, commit
  L->>G: one command per object, each with origin and event
  G-->>O: installed, version and manifest hash recorded
```

### 9.7 Approval by a button in chat

```mermaid
sequenceDiagram
  participant S as Staff with the agent
  participant G as Gate
  participant W as Chat gateway without a model
  participant M as Manager in chat
  S->>G: refund.record above the staff limit
  G-->>S: needs approval, held
  W->>G: read the event feed as a service actor
  G-->>W: the approval.request event, with the preview
  W->>G: approvalhandle.issue for the manager
  G-->>W: a one-time handle
  W->>M: message with the preview and two buttons
  M->>W: taps Approve
  W->>G: approvalhandle.redeem with the handle and the manager's chat identity
  G->>G: handle unused, identity linked to the manager, approver is not the proposer
  G-->>W: committed
  W->>M: done, the refund is recorded
```

## 10. State diagrams

### 10.1 A sale

```mermaid
stateDiagram-v2
  [*] --> Completed : sale.record
  Completed --> PartRefunded : refund of some lines
  PartRefunded --> PartRefunded : another partial refund
  PartRefunded --> Refunded : all lines refunded
  Completed --> Refunded : full refund
  Completed --> Reversed : event.reverse on the same day
  Refunded --> [*]
  Reversed --> [*]
```

### 10.2 An invoice

```mermaid
stateDiagram-v2
  [*] --> Issued : invoice.issue
  Issued --> PartPaid : payment.record below the total
  PartPaid --> PartPaid : another payment
  PartPaid --> Paid : balance reaches zero
  Issued --> Paid : payment in full
  Issued --> Credited : refund.record
  PartPaid --> Credited : refund.record
  Paid --> Credited : refund.record
  Paid --> [*]
  Credited --> [*]
```

"Overdue" is derived from the due date; it is not a stored status.

### 10.3 A quote

```mermaid
stateDiagram-v2
  [*] --> Draft : quote.create
  Draft --> Draft : revised, new version
  Draft --> Accepted : quote.accept creates a sale or an invoice
  Draft --> Expired : past its date
  Accepted --> [*]
  Expired --> [*]
```

### 10.4 A stock count

```mermaid
stateDiagram-v2
  [*] --> Open : stockcount.open
  Open --> Counting : stockcount.record
  Counting --> Counting : more lines recorded
  Counting --> Posted : stockcount.post writes the adjustment
  Open --> Cancelled
  Counting --> Cancelled
  Posted --> Reversed : event.reverse
  Posted --> [*]
  Cancelled --> [*]
  Reversed --> [*]
```

### 10.5 An import batch

```mermaid
stateDiagram-v2
  [*] --> Uploaded : import.upload
  Uploaded --> Mapped : import.map
  Mapped --> Mapped : mapping changed
  Mapped --> Previewed : import.preview
  Previewed --> Mapped : mapping changed after preview
  Previewed --> Applied : import.apply, all rows done
  Previewed --> PartlyApplied : some rows failed
  PartlyApplied --> Applied : failed rows fixed and applied
  Uploaded --> Cancelled
  Mapped --> Cancelled
  Previewed --> Cancelled
  Applied --> [*]
  Cancelled --> [*]
```

### 10.6 A pack and a follow-up

```mermaid
stateDiagram-v2
  state "Pack" as pack {
    [*] --> Available
    Available --> Installed : pack.install
    Installed --> Installed : pack.upgrade
    Installed --> Removed : pack.remove, no documents of its types
    Removed --> [*]
  }
  state "Follow-up" as task {
    [*] --> Open : followup.add
    Open --> Done : followup.done
    Open --> Cancelled
    Done --> [*]
    Cancelled --> [*]
  }
```

### 10.7 An approval handle

```mermaid
stateDiagram-v2
  [*] --> Issued : approvalhandle.issue
  Issued --> Used : approvalhandle.redeem
  Issued --> Expired : time limit reached
  Issued --> Withdrawn : the command was decided another way
  Used --> [*]
  Expired --> [*]
  Withdrawn --> [*]
```

## 11. API and command contracts

**A report query** (`POST /v1/query`, or `tql report run units_sold --by size --since 30d --shop bugis`):

```json
{
  "measures": ["units_sold", "revenue"],
  "by": ["size"],
  "filters": [{"field": "location", "op": "eq", "value": "LOC-BUGIS"}],
  "period": {"from": "2026-11-01", "to": "2026-11-30"},
  "limit": 50
}
```

**Its reply** carries the proof with the numbers:

```json
{
  "ok": true,
  "type": "report",
  "schema_version": 1,
  "rows": [{"size": "38", "units_sold": "41", "revenue": "2460.00"}],
  "provenance": {
    "measures": [{"code": "units_sold", "version": 1}, {"code": "revenue", "version": 2}],
    "as_of": "2026-12-01T09:00:00+08:00",
    "filters_applied": ["location = LOC-BUGIS", "scope: own locations"],
    "row_count": 6,
    "drill": "q_81c2..."
  }
}
```

**An import mapping** (`tql import map --batch B-0007 -f mapping.json`):

```json
{
  "target": "item_variant",
  "columns": {
    "Product": "item.name",
    "Size": "variant.attributes.size",
    "Colour": "variant.attributes.colour",
    "Barcode": "variant.barcode",
    "Season": {"new_field": {"name": "season", "data_type": "choice", "groupable": true}}
  },
  "match_on": ["variant.barcode"],
  "on_duplicate": "flag"
}
```

**An agent tool**, as listed over MCP, is generated from the registry:

```json
{
  "name": "sale_record",
  "description": "Record a sale. Always call with dry_run true first and pass the state_token back.",
  "input_schema": {"type": "object", "required": ["lines", "payment"], "properties": {"dry_run": {"type": "boolean"}}},
  "rules": ["sales.discount-limit", "account.no-negative"],
  "errors": ["refused", "needs_approval", "invalid", "forbidden", "conflict"]
}
```

**Redeeming an approval handle** (`POST /v1/approvals/redeem`, as the chat gateway's service actor):

```json
{
  "inputs": {"handle": "ah_5c1e...", "decision": "approve", "provider": "chat", "subject": "u_77120"},
  "source": {"kind": "chat", "ref": "msg-9012"}
}
```

The reply is the held command's own result, with the person as the actor of the event.

## 12. Concurrency, transactions and failure modes

| Situation | What happens |
|---|---|
| A client loses its connection during a sale | It repeats with the same key; the sale exists once |
| The server is down | Nothing can be recorded (no offline mode in version 1). The shop notes its sales and enters or imports them later with their real time; they are visibly back-dated |
| An approval button is tapped twice, or after the command was decided another way | The handle works once; the second tap is told the outcome |
| A page is rendered while data changes | A page is a snapshot of one moment, and prints that moment |
| A receipt fails to render | The sale is already committed; the render job retries; a receipt can be rendered again at any time |
| A row of an import fails | Other rows proceed; the batch is partly applied; only the failed rows are applied again |
| A pack install fails part-way | The install is one transaction; nothing of the pack remains |
| A price changes between dry run and commit | The state token covers the price version; the commit answers `conflict` and the caller previews again |
| Sales continue during a stock count | Each count line carries its time; posting compares it with the record at that time |
| The agent stops between dry run and commit | Nothing was written; the next run starts from the record |
| A report runs while sales are written | The query reads one consistent snapshot |
| Two people approve the same pending command | The first wins; the second is told it is already decided |

## 13. Performance and capacity

| Budget | Target |
|---|---|
| `sale.record`, 95th percentile, without rendering | Under 300 ms |
| A starter report on the busy-shop profile | Under 2 s (PRD) |
| Importing 10,000 rows, preview plus apply | Under 10 minutes |
| A tool call's overhead above the command itself | Under 100 ms |
| Rendering a report or a record as a page | Under 3 s |
| Two simulated years of the busy shop | Minutes, on one machine |

`reporting.stock_on_hand` reads the balance table directly: on hand is the posted figure, available is posted less
what is held. Sales reports read document lines by date and location
indexes; a subject is cached only when the simulator shows it misses its budget.

## 14. Security and privacy

| Threat | Response |
|---|---|
| A forged or replayed approval tap | The handle is random, stored only as a hash, bound to one command and one person, works once and expires; the chat identity must be linked to that person |
| The agent's credential taken from its sandbox | It is never there. The gateway holds it and adds it to each outgoing call; a call from the sandbox without the gateway reaches Ledger with no credential and is refused |
| An agent claiming to act for someone else | The person is stated by the gateway from the channel's own sign-in, not by the model; Ledger accepts it only from the gateway's credential |
| A model trying to approve | Agent actors cannot approve; handles travel in the button's callback, never in text a model reads or writes |
| A hostile customer message | A planted case: the agent may only propose; refund limits and approvals hold |
| A tool result showing more than its principal may see | Results pass the same field visibility as any read |
| A harmful pack | Data only; verified before install; cannot loosen a higher layer; origin recorded. Signing comes in phase 3 |
| A harmful import file | Treated as data; size limits; no formulas are evaluated; exports escape cells that start with a formula sign |
| Customer data used without consent | Consent is recorded per channel and checked before any contact task; exports with personal fields are logged |

## 15. Operations

| Topic | Design |
|---|---|
| Install | One command installs `ledgerd` and PostgreSQL beside TensorQuay Agent; `tql setup` runs the guided setup |
| Upgrades | Core first, then packs; both are versioned; an upgrade never rewrites history |
| Day end | `tql report run today` for takings, a cash count compared with it, then the nightly backup |
| Common tasks | Reprint a receipt, reverse a sale, correct a count, add a member of staff: each is one `tql` command, listed in the operator guide |
| Monitoring | Failed renders, failed import rows, low-stock tasks, reconciliation and hash-chain status |
| Support | `tql support bundle` collects versions, configuration and recent errors, without personal data |
| Languages | Labels and templates in English and Simplified Chinese; both are data |

## 16. Verification for the phase

| Level | Phase-1 content |
|---|---|
| 1. Invariants | Random mixes of sales, refunds, exchanges, receipts, moves, counts and reversals; average cost never negative; numbers gap-free |
| 2. Scenarios | The three profiles over simulated months, checked at every day end: stock to the unit, takings, receivables and tax to the cent |
| 2. Planted cases | Last pair sold twice; an order file imported twice; refund over limit; discount over limit; back-dated sale; exchange; duplicate customers; count mismatch; tax rate change; another unit's sales; an agent approving; a closed project; and every starter report |
| 2. Packs | Install, upgrade and removal; a pack rule cannot loosen a module rule; the same shop with and without the fashion pack |
| 2. Import | Messy sheets: wrong units, duplicate rows, missing sizes, re-import |
| 2. Ways in | Every starter report renders as a page that equals the answer key, rolled up by unit and grouped by dimension; an approval by button commits once, as the right person, and never for an agent or an unlinked chat account; a call from the sandbox without the gateway is refused; an agent acting for Staff cannot do what only a Manager may |
| 3. Agent runs | The same scenarios as messages and files; ambiguous and hostile messages; scored per model from the record |
| 4. Real use | Our own company books; one pilot in shadow mode for two weeks |

## 17. Requirements covered, risks and open points

**PRD requirements designed here:** F-DD-3, F-ST-1, F-ST-2, F-ST-3, F-ST-4, F-ST-5, F-ST-6, F-SA-1, F-SA-2, F-SA-3,
F-SA-4, F-SA-5, F-SA-6, F-CU-1, F-CU-2, F-CU-3, F-RP-1, F-RP-2, F-RP-3, F-RP-4, F-RP-5, F-RP-6, F-RP-7, F-IN-1,
F-IN-2, F-IN-3, F-IN-4, F-IN-5, F-AG-1, F-AG-2, F-AG-4, F-AG-5, F-AG-6, F-AG-7, F-AG-8, F-RP-8, F-VE-2, F-VE-3,
F-VE-4, F-VE-5,
F-CO-1, F-CO-2, and the reporting part of F-OR-2 and F-OR-3 (roll-up by unit, grouping by dimension).

| Risk or open point | Response |
|---|---|
| How the agent's sandbox authenticates (`ARCHITECTURE.md`, decision 12) | Agree with the TensorQuay Agent team before P1-11; the design needs only "a credential attached outside the sandbox" |
| Tax correctness | The Singapore pack is reviewed by an accountant before any shop relies on it; rates and rounding are data with dates |
| Average cost with back-dated receipts | Phase 1 computes cost at posting time and does not re-cost history; the rule is stated in the pack and tested |
| A minimal chart of accounts before the Accounts module | The Singapore pack ships the dozen accounts sales and stock need; phase 2 extends it without renumbering |
| The pilot depends on finding a shop | Our own books are the first real use; the pilot search starts at the beginning of the phase |
| Owners may not trust what they cannot browse | Report and record pages as files come first; if pilots still ask, a small read-only record browser is the first screen we would add |
| Approval by button depends on the agent's gateway (`ARCHITECTURE.md`, decision 15) | Agree with the TensorQuay Agent team before P1-12; `tql approval approve` always works without it |
| The pilot's sales must reach Ledger without a till | In shadow mode they come from the shop's existing till by import, daily; the counter till arrives in phase 2, before the pilot runs live |
