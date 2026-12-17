# TensorQuay Ledger: Exploration Before Design

| | |
|---|---|
| Status | Draft v0.1 for the founder's review. |
| Date | 23 November 2026 |
| Author | The Ledger team |
| Purpose | For each hard question: what proven systems do, the options, what we choose, and what would change our mind |

The phase designs follow from the choices recorded here. Where exploring changed an earlier idea, section 3 lists
the change.

## 1. Questions explored

| No. | Question | Choice in one line |
|---|---|---|
| E1 | How to model money and stock movements | Immutable balanced entries between accounts, with boundary accounts for the outside world |
| E2 | How to reserve stock or money before a sale is final | Holds: pending entries, resolved by a new entry, never edited |
| E3 | How to stop two callers taking the same last item | Row locks in a fixed order, plus an optional state token from the dry run |
| E4 | State tables or pure event sourcing | State tables plus an append-only event log in the same transaction |
| E5 | How to make history tamper-evident | A hash chain over events, verifiable by anyone with read access |
| E6 | How rules and permissions are expressed | Permissions as data; rule conditions in a small, well-known expression syntax, on our own evaluator |
| E7 | What a command line built for agents needs | Structured, non-interactive, idempotent, safe by default, introspectable, light on context |
| E8 | How personal data can be erased from an append-only record | Personal data lives outside the chain and is redacted by one audited function |
| E9 | Which stores | PostgreSQL only until the hosted service; Redis then; no MongoDB |
| E10 | How tenants are kept apart in the hosted service | One code base; a shared database with row-level isolation by default, a database of its own for those who need it |
| E11 | How to cost stock | Average cost at posting time; history is not re-costed |
| E12 | How customers extend the system | Data-only packs inside; code outside, through commands |
| E13 | How reports are asked | A semantic layer of measures and groupings, never free SQL |
| E14 | How parts talk asynchronously | The event table as an ordered feed; no broker on a shop's machine |
| E15 | The shape of the API | Task-based commands, not editable resources |
| E16 | How the agent reaches Ledger | The command line and published tools, both generated from one registry |
| E17 | Tenants, business units and projects | Group, business, a tree of organisation units, locations; projects as a dimension |
| E18 | Federated accounts | Ledger keeps actors and roles; a business may connect its own identity provider; one person, many businesses |
| E19 | Whether a web interface is needed | Not in version 1; one screen, the counter till, when a shop runs live |
| E20 | Whether the design is shaped too much by shops | The core must know no trade; six leaks found and closed; industries are tracks on shared layers |
| E21 | Where logic lands that depends on other data, such as leave by grade and join date | Facts in records, figures in rate tables, formulas as calculations; every result explains itself; changes follow a stated policy |
| E22 | How the layers depend on each other | One rule, checked by the build: depend only on what is below; modules never on each other; the core in three rings |

## 2. The exploration

### E1. Money and stock movements

**What others do.**
- [TigerBeetle](https://docs.tigerbeetle.com/coding/two-phase-transfers/), a database built for financial
  transactions, has two record types: accounts and immutable transfers between them.
- [Modern Treasury's ledger](https://docs.moderntreasury.com/ledgers/docs/lock-on-account-balance-or-version) uses
  ledger transactions made of balanced entries, with pending, posted and available balances.
- [Odoo](https://www.odoo.com/documentation/17.0/applications/inventory_and_mrp/inventory/warehouses_storage/inventory_management.html)
  treats stock the same way as money: every movement is between two locations, and the outside world is modelled as
  locations too (Vendor, Customer, Inventory Loss). Its own example of a count correction: "five units are moved
  from `WH/Stock` to `Virtual Locations/Inventory Adjustment`".

**Options.** (a) Separate models: a journal for money and a quantity table for stock. (b) One entry model for both.

**Choice: (b).** Entries are immutable and balance: amounts per currency, quantities per item variant. Suppliers,
customers and adjustments are boundary accounts, as Odoo's virtual locations are. One invariant, one audit trail,
one way to reverse.

**Would change if** a required stock feature (for example serial numbers at very large scale) could not be expressed
as entries.

### E2. Reserving before it is final

**What others do.** TigerBeetle's two-phase transfers reserve an amount in pending balances; the reservation is
resolved by creating a new transfer that posts or voids it, and "does not involve modifying the pending transfer".
A pending transfer can time out. Modern Treasury tracks pending, posted and available balances.

**Why we need it.** An online order should reserve the last pair until it is packed; a customer may put an item
aside; a quote may hold stock for a day.

**Choice.** The kernel has **holds**: an entry can be posted with phase `pending`. It reduces the *available*
balance, not the *posted* one. It is resolved once, by a new entry that posts or voids it, or by a time limit. The
balance table keeps three figures: posted, pending out, and available. This goes into the phase-0 kernel, because
adding it later would change every balance check; the first commands that use it arrive with the marketplace
connector in phase 2.

**Would change if** holds proved unused after phase 2: the columns stay, the commands are not built.

### E3. Two callers, one last item

**What others do.** Modern Treasury offers two guards: a balance condition on the entry (the request fails if the
balance would leave the allowed range) and a version lock (the request fails if the account changed since the caller
last read it).

**Options.** (a) Pessimistic row locks. (b) Optimistic version checks. (c) Both.

**Choice: (c).** The posting function locks the affected balance rows in a fixed order (by account, then variant, then party),
so deadlocks cannot form, and checks "available is not negative" inside the lock. In addition, a dry run returns a
**state token** (the versions of the balances it read). A commit may carry the token; if the state has changed, the
gate answers `conflict` instead of committing something that differs from the preview. Agents use the token by
default: what they previewed is what gets written.

### E4. State tables or pure event sourcing

**Options.** (a) Store only events and rebuild state by replay. (b) Store state in ordinary tables, and write the
event in the same transaction.

**Choice: (b).** Reports, constraints and row-level security work directly on tables; replay is not needed to answer
a question. The entries are already an immutable history of the books, so pure event sourcing would add little and
cost much.

### E5. Tamper evidence

**What others do.** Modern Treasury lets a client verify prior ledger states through account versions; other
ledgers publish digests.

**Choice.** Each event's hash covers the previous hash and its own content. Verification is a command. The latest
hash is printed on period reports, so a copy exists outside the machine. A change made directly in the database
breaks the chain and is found by the nightly job.

### E6. Rules and permissions

**What others do.** Three families exist. General policy languages such as Rego can express anything, which makes
policies hard to audit. Cedar is purpose-built for authorization and, per
[its authors](https://arxiv.org/abs/2403.04651), supports precise analysis: one can "ensure that when refactoring a
set of policies, the authorized permissions do not change". Expression languages of the CEL kind are small, cannot
loop, and are widely used for conditions inside a fixed outer model.

**Choice.** Two different things, two different forms:
- **Permissions** (who may run which command, on what scope, up to what limit) are rows in tables. This is the fixed
  outer model. It is readable, and it can be translated to an analysable policy language later if we need proofs.
- **Rule conditions** use a small subset of a CEL-style expression language over the plan's facts: comparisons,
  boolean logic, arithmetic, `in`, and aggregates over lines. No loops, no side effects. We adopt a known syntax
  instead of inventing one, and owners never have to write it: the agent drafts it and Ledger shows it back in words.
- **The evaluator is our own.** The founder left this choice to the architect (23 November 2026). The open Rust
  implementation of that language holds numbers as 64-bit integers and floating point, with
  [no decimal type](https://docs.rs/cel-interpreter/latest/cel_interpreter/objects/enum.Value.html), and money and
  quantities must never pass through floating point. Our own evaluator is small because the subset is small: a
  parser, a type check, an interpreter. It gives three things a general library does not: exact numbers; a rule
  that is type-checked against the command's facts when it is saved, not when it first fires; and the rule shown
  back in plain words from the same tree. The syntax stays a subset of the known language, so a library can replace
  our evaluator later without rewriting any rule.

**Would change if** owners need rule shapes the expression subset cannot say; then a fixed menu of shapes is added on
top, not a bigger language. Or if the evaluator grows past its subset; then the library takes over.

### E7. A command line for agents

**What practitioners recommend.** Writing on agent-facing command lines converges on
[seven principles](https://dev.to/tumf/agentic-cli-design-7-principles-for-designing-cli-as-a-protocol-for-ai-agents-2c10):
machine-readable output, non-interactive by default, idempotent and replayable, safe by default, observable through
exit codes, context-efficient, and introspectable.

**Choice.** `tql` follows all seven:

| Principle | In `tql` |
|---|---|
| Machine-readable | JSON by default off a terminal; one envelope for success and failure (`ok`, `type`, `schema_version`) |
| Non-interactive | Never prompts. Anything that would need a prompt is a flag or a refusal with next steps |
| Idempotent | A key on every writing command; a repeat returns the stored result, marked as replayed |
| Safe by default | `--dry-run` everywhere; the state token; approvals for risky commands |
| Observable | Stable, documented exit codes; a correlation id on every reply |
| Context-efficient | `--fields`, `--limit`, `--cursor`; summaries by default; newline-delimited JSON for long lists |
| Introspectable | `tql commands --json`, `tql describe <command>` with schema, examples, rules and error vocabulary |

### E8. Erasing personal data from an append-only record

**What others do.** Two patterns. Crypto-shredding encrypts each person's data under their own key and destroys the
key on erasure; its known gaps are data that escaped (logs, search indexes), backups taken before the erasure, and
dependence on key custody. The other pattern keeps personal data in a separate mutable store, and puts only ids in
the immutable log.

**Choice: the separate store.** Personal fields live only in party versions and in custom fields flagged personal.
Events and entries carry ids and non-personal values; the gate strips personal inputs from the event before it is
hashed. Erasure is one kernel function, `redact_party`, which blanks the personal fields in every version and writes
an event saying so. The books and the hash chain are untouched. Logs never contain personal fields. Backups keep
erased data until they expire; the retention period is stated. Crypto-shredding stays an option for the hosted
service, where backups are ours to manage.

### E9. Stores

Covered in `README.md`, section 2.1: PostgreSQL holds everything that must agree with the books; a file store holds
files by hash; Redis joins in the hosted service for caches, rate limits and live push. The founder allows a
document store such as MongoDB beside PostgreSQL where needed (23 and 24 November 2026). The rule that decides is
one transaction: a command writes its documents, entries, flexible fields and event together or not at all, and
only one database can promise that. So flexible data stays in PostgreSQL `jsonb`, and a document store may hold
only archives and read copies that can be rebuilt, when the hosted service's volume calls for it.

### E10. How tenants are kept apart in the hosted service

**The question (the founder, 24 November 2026).** Can Ledger be run as a hosted service with each tenant's data
isolated, so that it can later be deployed in the cloud, or is that too complicated?

**What others do.** The usual names are
[silo, pool and bridge](https://docs.aws.amazon.com/wellarchitected/latest/saas-lens/silo-pool-and-bridge-models.html).
In a silo "tenants are provided dedicated resources", for example "each tenant of your system has a separate
database", and it is still one service: "a silo environment still relies on a shared identity, onboarding, and
operational experience". In a pool "tenants share resources", "the more classic notion of multi-tenancy", for
"economies of scale". A bridge mixes the two. In PostgreSQL, isolation inside a shared database is row-level
security, with two facts that matter: ["Table owners normally bypass row security"](https://www.postgresql.org/docs/current/ddl-rowsecurity.html)
unless it is forced, and "If no policy exists for the table, a default-deny policy is used".

**Options.** (a) Silo only: a database for each business. (b) Pool only: one shared database. (c) One code base
that runs either way, placed business by business.

**Choice: (c).** It is not too complicated, because the design already has what a pool needs: `business_id` on every
table, no table that belongs to one tenant (custom fields and record types are data), and an event sequence, hash
chain and numbering for each business.
- The hosted service places a business in a **shared database by default**: sign-up is instant, one migration serves
  everyone, and the cost for each small business is low.
- A business that needs it (regulation, size, its plan) gets **a database of its own**.
- A shop's own machine is the same thing with one business.
- **The order (the founder, 24 November 2026): one business in one database now; this design is built later, with
  the hosted service.** The foundation only keeps the seams that cannot be added afterwards (`DEPENDENCIES.md`,
  section 9). Isolation is then enforced in the database and proven by test with two businesses in one database.

An earlier draft of this entry chose a database for each business first. That was the cautious choice, not the
right one for a service whose customers are small businesses.

**Would change if** the cross-tenant tests cannot be kept green, or a regulator in a target market requires separate
databases for all; then every business is placed in its own, with no change to the code.

### E11. Costing stock

**Options.** Average cost, first-in-first-out, or specific cost per batch.

**Choice.** Average cost per variant, computed at posting time from the balances. A receipt recorded late does not
re-cost earlier sales; the difference lands in the period it is recorded. This is stated in the country pack and
tested. Other methods need batches and stay later.

### E12. Extension

**What others do.** Large suites let extensions run as code inside the application, which is powerful and makes
upgrades and security hard.

**Choice.** Packs are data only: fields, document types, rules, composite commands built from kernel steps, measures,
templates, agent instructions. Code extensions run outside as separate programs under their own actor and write only
through commands. A pack can therefore be reviewed by reading it, and cannot break an invariant.

### E13. Reports

**Options.** (a) Let the agent write SQL. (b) A semantic layer: named measures, groupings and filters.

**Choice: (b).** The same question gives the same number; access rules are applied before the query is built; every
answer carries its definitions. New measures are composed from existing ones.

### E14. Asynchronous messaging

**Options.** (a) A message broker. (b) The transactional outbox pattern inside the database.

**Choice: (b).** The event table is the ordered feed. A consumer keeps its position and reads on. Nothing can be
published without being committed, and nothing committed can fail to be published. A broker or Redis streams can
fan the same feed out in the hosted service.

### E15. API shape

**Options.** (a) Resources that clients create, update and delete. (b) Task-based commands.

**Choice: (b).** "One door" means the API has verbs with meaning (`sale.record`, `refund.record`), each with its own
rules, not generic edits. Reads are separate: records, events and report queries.

### E16. How the agent connects

**Choice.** `tql` in the agent's sandbox shell is the first path; tools over the Model Context Protocol are the
second. Both are generated from the command registry, and both pass the same gate under the agent's own actor. The
credential is attached outside the sandbox, so no key enters it.

### E17. Tenants, business units and projects

**What others do.**
- A cloud platform's [resource hierarchy](https://docs.cloud.google.com/resource-manager/docs/cloud-platform-resource-hierarchy)
  has an organization, folders that "function as sub organizations", and projects; roles granted high up "are
  inherited by all child resources".
- [Odoo](https://www.odoo.com/documentation/17.0/applications/general/companies.html) separates a company, "an
  individual business entity that operates independently, with its own legal identity, financial records", from
  branches, which "represent subdivisions within a company"; and "Independent subsidiaries should be created as
  additional companies, not branches." In a
  [multi-company database](https://www.odoo.com/documentation/17.0/applications/general/companies/multi_company.html),
  "new products and contacts are shared across companies by default".
- [ERPNext](https://docs.frappe.io/erpnext/accounting-dimensions) tags entries with accounting dimensions, "adding
  business context to the same accounting entry", and "already treats Cost Center and Project as dimensions"; a
  dimension can be made mandatory.
- Odoo's [analytic plans](https://www.odoo.com/documentation/17.0/applications/finance/accounting/reporting/analytic_accounting.html)
  "group analytic accounts, allowing the company to analyze its accounting", for example by project or department,
  and can split one line across several by percentage.

**Options.** (a) Flat: a business and its locations, as first designed. (b) Fixed levels: columns for company,
branch, department and project. (c) A tree of units inside the business, plus tags the business defines.

**Choice: (c).**

| Level | What it is | Rule |
|---|---|---|
| Group | Several businesses under one owner | Links only. Each business keeps its own books. Phase 3 |
| Business | One legal entity: the tenant | Its own books, tax registration, numbering and database. Entries balance here |
| Organisation unit | A node in a tree: division, branch, department, shop | Every document belongs to one. A role or a rule set at a unit applies below it; a rule can only tighten |
| Location | Where stock is kept | Belongs to a unit |
| Dimension | A tag across the tree: project, cost centre, channel | Defined by the business or a pack; one value per dimension on a line; rules can require it; reports group by it |

- A unit is not a set of books: its profit is a report. A unit that needs its own books is a separate business in a
  group, as Odoo advises for subsidiaries.
- Master records are shared across the units of a business.
- A project starts as a dimension value. Its values can be records with a customer and dates, so a Projects module
  (budgets, time, billing) can be added later without touching the kernel.
- No percentage split of a line in version 1: split the line instead, which keeps every figure exact.
- Units and dimensions go into the phase-0 kernel, because a column that every line carries is costly to add later.

**Would change if** a first customer needs one line split across projects by percentage (then a distribution table),
or needs each branch to balance by itself (then branches become businesses in a group).

### E18. Federated accounts

**What others do.** A widely used identity service models business customers as
[organizations](https://auth0.com/docs/manage-users/organizations/organizations-overview): "Any user may belong to
multiple organizations", "Each organization requires its own federation", and "Members of organizations can be
assigned roles."

**Options.** (a) Local accounts only. (b) An identity provider required. (c) Local by default; each business may
connect its own provider.

**Choice: (c).** How someone proves who they are is kept apart from who they are inside a business.
- An **actor** lives in one business and holds roles there. An **identity** is a way the person is known outside:
  a local credential, a chat account, or a subject at the business's identity provider.
- The provider proves who someone is; Ledger alone decides what they may do. Roles can follow the provider's groups
  through a role map the Owner sets, and limits and approvals still apply.
- One person can be an actor in several businesses with one sign-in (hosted service).
- Agents and connectors never federate. They keep their own narrow credentials.
- A local Owner credential always exists, so a provider failure never locks a business out.
- Phases: local credentials in phase 0; chat identities in phase 1; single sign-on by OpenID Connect in phase 2;
  per-business set-up, one person in several businesses and groups in phase 3; automatic provisioning later.

**Would change if** the first larger customers need SAML before OpenID Connect.

### E19. Whether a web interface is needed

**The question.** Traditional suites are built screen first. Agent-native means the command line and the agent come
first (E7). Does Ledger need screens at all?

**Options.** (a) A web application: dashboard, settings, record browser, till. (b) No screen, ever. (c) No web
application; a screen only where a screen is truly better.

| Job | Best way in | Screen needed |
|---|---|---|
| Set-up, fields, rules, roles | The agent proposes, the owner approves; `tql` | No |
| Questions and reports | The agent in chat; `tql`; a report rendered as a page (a file) | No |
| Approvals | A button in chat that reaches Ledger without passing through a model; `tql` | No |
| Receipts, invoices, exports | Files: PDF and spreadsheets | No |
| Bulk data | Spreadsheet import | No |
| Selling at a counter with a queue | Scan, pay, receipt in a second, with no model call and no model needed | Yes: one screen |
| Signing up to the hosted service | A page | Yes: one page |

**Choice: (c).** Version 1 has no web application. Settings pages, dashboards and record browsers are where
screen-first software spends most of its effort, and they are what the agent replaces. The counter till is the one
job where chat is the wrong tool: it must be instant, deterministic and free of model cost. It arrives in phase 2,
in React, when a pilot runs live. In phase 1 the pilot runs in shadow mode with its sales imported from its existing
till, which was already the exit test.

**Would change if** pilot owners do not trust what they cannot browse; then a small read-only record browser is the
first screen added.

### E20. Is the design shaped too much by shops?

**The question (the founder, 24 November 2026).** The first niche is a shop. Would the same design serve other
industries, and a customer who wants HR: leave, then payroll?

**What others do.**
- The [REA model](https://en.wikipedia.org/wiki/Resources,_Events,_Agents), "originally proposed in 1982 by William E.
  McCarthy as a generalized accounting model", describes any business with three things: resources ("goods, services
  or money"), events that affect them, and agents. Our kernel is the same shape: items and money, entries and
  documents, parties.
- An open-source HR system keeps leave as a ledger: its
  [leave ledger entry](https://docs.frappe.io/hr/leave-ledger-entry) is "A unified ledger for all leave related
  transactions for an employee", recording "the leave allocations, leave applications and leave encashments".
- [Odoo's payroll](https://www.odoo.com/documentation/17.0/applications/hr/payroll.html) is built from structure
  types and salary rules with conditions and computations, and an option to "post payroll slips in accounting".

**The test.** Three businesses with no goods on a shelf, written out against the kernel:

| Case | How it maps | New kernel table needed |
|---|---|---|
| Leave in any company | The item is a day of leave; a quantity account holds it; the employee is the party on the line; a request is a hold | None |
| A pay run | A document with a line per employee; each figure is a calculation over the employee's record and rate tables; money entries with the employee as party | None |
| A clinic or a law firm | The item is a consultation or an hour; a timesheet or a visit is a document; invoices as in Sales; no stock module installed | None |

**What the test found.** The structure held, but shop thinking had leaked into six general places:

| Leak | Fix |
|---|---|
| The kernel spoke of "stock accounts" and needed a new account kind for leave | Accounts are money, quantity or boundary. A stockroom and a leave balance are both quantity accounts |
| Items were described by size and colour | An item is anything counted or sold; attributes come from a trade pack |
| Party roles were a fixed list | Roles are data; a pack adds employee, patient, member |
| Tax rates lived in the Sales module | Dated rate tables in the foundation, for tax, contributions, entitlements |
| The simulator was "the shop simulator" | A business simulator that runs worlds; a second world with no goods runs from phase 0 |
| Shared services (packs, reporting, import, agent tools) were planned as part of the shop phase | Marked as shared; a second track can start when they exist |

**Choice: layers, with the general at the bottom.**

| Layer | Holds | Knows |
|---|---|---|
| 1. Core | Kernel records; sign-in, roles and permissions, organisation, dictionary and master data, rules, calculations, workflow, audit, security | No trade, country or function |
| 2. Shared services | Gate and `tql`, packs, reporting model, import and export, pages, connectors, agent tools | The same |
| 3. Domain modules | ERP (Stock, Sales and invoices, Purchases, Accounts), CRM (Customers), HR (People, later Payroll) | One function |
| 4. Country packs | Tax, statutory rates, required fields, holidays | One country |
| 5. Trade packs | Fashion retail; later a clinic, a law firm | One trade |
| 6. The business's set-up | Units, dimensions, fields, rules, rate tables, roles | One business |

A business installs only the functions it needs. A new industry is a trade pack, sometimes a module, and a world to
prove it.

**What does not fit yet, stated plainly.** Manufacturing (bills of materials, work orders). Bookings on a calendar.
Payroll is carried by the core but needs each country's rules entered and checked by a professional. These are later
modules, not changes to the core.

**Would change if** the goods-free world of phase 0 needs a kernel change; that would mean the kernel is still
shaped by shops, and it is fixed before anything is built on it.

### E21. Where logic lands that depends on other data

**The question (the founder, 24 November 2026).** An employee's grade and join date decide their leave entitlement.
Where does that kind of logic live?

**What others do.** Statutory schemes are tables and dates, not code. Singapore's
[contribution rates](https://www.cpf.gov.sg/employer/employer-obligations/how-much-cpf-contributions-to-pay) depend
on residency status, age band and wage; "New contribution rates apply from the first day of the month after the
employee's 55th, 60th, 65th or 70th birthday"; "Different ceilings apply to Ordinary Wages and Additional Wages";
and "there will be an increase to the CPF contribution rates from 1 Jan 2027". HR suites express pay as rules with
conditions and computations over the employee's contract.

**Options.** (a) In the module's code. (b) In the agent, worked out when asked. (c) Stored fields, updated when
something changes. (d) As data: facts, dated tables and declared formulas, run by the gate.

**Choice: (d).**

| Part | Where it lands | Leave example |
|---|---|---|
| The facts | Fields of the record, in the data dictionary, versioned with dates | Grade; join date |
| The figures | A dated rate table. The law's floor from the country pack; the business's own table above it | Days by grade and years of service |
| The formula | A calculation: named, versioned, dated, with declared inputs, in the rule expression syntax | Look up, pro-rate the first year |
| The result | An entry or a line, with a derivation: the calculation, its version and the inputs it read | Days credited to the balance |
| A later change | The calculation's stated policy: adjust (post the difference), keep (history stands) or flag (ask a person) | A promotion credits the extra days |

- (a) hides policy in a release and makes every customer's rule a code change. (b) is not deterministic. (c) loses
  the reason for a number and silently rewrites the past.
- Dependencies are declared, so Ledger knows what a change touches before it happens: `calculation.recheck` shows
  the effect as a dry run.
- Every figure can be explained from the record: which formula, which inputs, which values.
- The same mechanism serves tax (policy keep), average cost (keep), leave (adjust) and later payroll (flag or adjust
  in the next run).

**Would change if** a customer's policy cannot be said as a lookup plus arithmetic; then that one calculation becomes
a handler in a module, still with declared inputs and a derivation.

### E22. How the layers depend on each other

**The question (the founder, 24 November 2026).** With six layers, what may depend on what?

**What others do.** Layered designs share one rule: dependencies point toward the most general part, never away
from it. Systems that let modules call each other freely end with modules that cannot be installed alone.

**Choice.** One rule, stated for code, tables, packs and run time, and checked by the build: a part depends only on
what is below it, and domain modules do not depend on each other. The core itself has three rings, so that the
kernel can be proven without any policy. All of it is in `DEPENDENCIES.md`.

**Would change if** two modules turn out to need each other's code; then the shared part moves down into the core
or the shared services, and the rule stays.

## 3. What exploring changed

| Change | Where it lands |
|---|---|
| Holds: pending entries and three balance figures (posted, pending out, available) | Phase 0 kernel; first used in phase 2 |
| A state token from the dry run, checked at commit | Phase 0 gate and `tql` |
| Rule conditions in a CEL-style subset, not an invented language | Phase 0 rules engine |
| One reply envelope and context-saving flags in `tql` (`--fields`, `--limit`, `--cursor`) | Phase 0 `tql` |
| Personal data outside the hash chain, with one redaction function | Phase 0 kernel and gate |
| A fixed lock order for balance rows | Phase 0 kernel functions |
| Our own rule evaluator, with a known expression syntax | Phase 0 (P0-14) |
| Organisation units and dimensions on every document and entry line; scope by unit | Phase 0 kernel and access (P0-13) |
| No web application in version 1; reports and records as pages; approval by a button in chat | Phase 1 (P1-12) |
| The counter till, single sign-on and access scoped by dimension | Phase 2 (P2-11, P2-12) |
| Groups of businesses; one person in several businesses | Phase 3 (P3-10) |
| A core that knows no trade: quantity accounts, items of any kind, roles as data, worlds in the simulator | Phase 0 kernel; `VERIFICATION.md`, section 4 |
| Rate tables, calculations with declared inputs, derivations, and a stated policy for later changes | Phase 0 (P0-15) |
| A hosted service on one code base, later: shared databases with row-level isolation by default, a database of its own on request. Now: one business in one database, with the seams kept | Phase 0 (the seams, case EXT-001); phase 3 (isolation and cells); `DEPENDENCIES.md`, section 9 |
| The dependency rules, and the core in three rings | `DEPENDENCIES.md`; checks DEP-001 to DEP-004 |
| Layers and tracks; People (HR) as the first track outside the shop, free of the shop track | `ARCHITECTURE.md`, section 4; phase 1, section 2; phase 3 (P3-07) |

## 4. Sources

- [TigerBeetle: two-phase transfers](https://docs.tigerbeetle.com/coding/two-phase-transfers/), opened 23 Nov 2026
- [Modern Treasury: lock on account balance or version](https://docs.moderntreasury.com/ledgers/docs/lock-on-account-balance-or-version), opened 23 Nov 2026
- [Odoo 17: inventory management, location types](https://www.odoo.com/documentation/17.0/applications/inventory_and_mrp/inventory/warehouses_storage/inventory_management.html), opened 23 Nov 2026
- [Cedar: a new language for expressive, fast, safe and analyzable authorization (abstract)](https://arxiv.org/abs/2403.04651), opened 23 Nov 2026
- [Agentic CLI design: seven principles](https://dev.to/tumf/agentic-cli-design-7-principles-for-designing-cli-as-a-protocol-for-ai-agents-2c10), opened 23 Nov 2026
- [Resource hierarchy of a cloud platform](https://docs.cloud.google.com/resource-manager/docs/cloud-platform-resource-hierarchy), opened 23 Nov 2026
- [Odoo 17: companies and branches](https://www.odoo.com/documentation/17.0/applications/general/companies.html) and [multi-company](https://www.odoo.com/documentation/17.0/applications/general/companies/multi_company.html), opened 23 Nov 2026
- [Odoo 17: analytic accounting](https://www.odoo.com/documentation/17.0/applications/finance/accounting/reporting/analytic_accounting.html), opened 23 Nov 2026
- [ERPNext: accounting dimensions](https://docs.frappe.io/erpnext/accounting-dimensions), opened 23 Nov 2026
- [Organizations in an identity service](https://auth0.com/docs/manage-users/organizations/organizations-overview), opened 23 Nov 2026
- [Value types of the open Rust implementation of the expression language](https://docs.rs/cel-interpreter/latest/cel_interpreter/objects/enum.Value.html), opened 23 Nov 2026
- [The REA accounting model](https://en.wikipedia.org/wiki/Resources,_Events,_Agents), opened 24 Nov 2026
- [Leave ledger entry of an open-source HR system](https://docs.frappe.io/hr/leave-ledger-entry), opened 24 Nov 2026
- [Odoo 17: payroll](https://www.odoo.com/documentation/17.0/applications/hr/payroll.html), first part of the page, opened 24 Nov 2026
- [Singapore: how much contribution to pay](https://www.cpf.gov.sg/employer/employer-obligations/how-much-cpf-contributions-to-pay), opened 24 Nov 2026
- [Silo, pool and bridge models of a hosted service](https://docs.aws.amazon.com/wellarchitected/latest/saas-lens/silo-pool-and-bridge-models.html), opened 24 Nov 2026
- [PostgreSQL: row security policies](https://www.postgresql.org/docs/current/ddl-rowsecurity.html), opened 24 Nov 2026
- Crypto-shredding and the separate-store pattern: practitioner write-ups found by search, not opened; the trade-offs
  listed are the commonly stated ones and need legal review for each country
