# TensorQuay Ledger: Product Requirements (PRD)

| | |
|---|---|
| Status | Version 1 in development. The foundation is built and verified milestone by milestone (`verification/`); the first shop is next. The requirements below are the target for version 1. |
| Date | 23 November 2026 |
| Author | The Ledger team, from the founder's direction of 23 November 2026 |
| Companion | `ARCHITECTURE.md` (high-level design), `VERIFICATION.md` (how it is proven), `design/` (exploration and the detailed design per phase) |

Words marked **(proposal)** are the Ledger team's suggestions, not yet decided. Decisions, made and open, are listed
in section 13. "Version 1" means phases 0 and 1 of section 11, plus the People module (HR basics) of phase 3: the
milestones M0 to M9 of `design/DEV-PLAN.md`.

## 1. Summary

**The goal (the founder, 24 November 2026): to provide free, agent-native ERP, CRM and HR solutions.**

TensorQuay Ledger is a small, strict system of record for a small business. It covers the basics of three domains:
ERP (stock, sales and invoices; then purchases and accounts), CRM (customers) and HR (employees, leave and hours;
then payroll). It is free: open source under Apache-2.0, and free to run on your own machine. It runs on
PostgreSQL. An AI agent does the daily work through it, and cannot break its rules.

**Our stand: agent-native software.** The agent does the work; deterministic rules, policies and workflows decide
what is allowed and what is true. Anything that needs judgement or language goes to the agent. Anything that must
come out the same every time (totals, tax, stock, permissions, approvals, workflow steps, report numbers) is fixed
code and data. The test: if two runs could give different answers and that would matter, it belongs in the rules.

Ledger is the third product in the family:

| Product | Its one job |
|---|---|
| TensorQuay Engine | Runs the models, on your own machine |
| TensorQuay Agent | Does the work |
| TensorQuay Ledger | Keeps the record and enforces the rules |

## 2. Problem

1. **Small businesses run on a patchwork.** A typical small seller uses a marketplace's seller centre, a stock tool,
   a till app, an accounting package and WhatsApp. No single place holds the truth; staff re-type data between them.
2. **Full suites are too heavy.** ERP, CRM and HR suites are built for larger companies: long setup, consultants,
   hundreds of screens. Small businesses use a fraction and avoid the rest.
3. **AI agents are arriving, but on top of software built for screens.** An agent that clicks through screens or writes
   free-form queries can be wrong in ways nobody notices. Owners will not let an agent touch stock and money
   unless something guarantees it cannot break the books.
4. **Local rules are an afterthought in global tools.** Tax, e-invoicing and payroll differ by country and change
   over time.

**Why now.** Agents are moving from demos to real work. Investors describe the shift as "systems of record to systems
of action". The newly funded AI-native ERPs serve mid-market finance teams in the US and Europe; none we found
targets small shops or Southeast Asia. Small, underserved customers in one niche are the recommended entry point
for a new system of record.

## 3. Users

**First niche (decided): small fashion and shoe sellers in Singapore, then Malaysia.** One to three shops plus online
channels, 1 to 15 staff. They track sizes and colours, sell on several channels, and talk to customers on WhatsApp.

| User | What they want | How they use Ledger |
|---|---|---|
| Owner | To know stock, sales and cash without doing data entry; to stay in control | Talks to the agent; approves; sets rules in plain words |
| Shop staff | To sell, receive stock and answer customers fast | Chat with the agent and `tql`, within their role; a counter till screen once the shop runs live on Ledger |
| Accountant or bookkeeper (often outside) | Clean, complete figures; nothing changed after the fact | Read access, exports, period reports |
| The agent | Clear tools, clear refusals | The `tql` command line and published tools: commands, dry runs and the reporting model |
| IT person or partner | To fit the system to a business | Packs and configuration |

## 4. Goals and non-goals

### Goals for version 1
- G1. A small business can run the basics of ERP, CRM and HR in Ledger, free, mostly by talking to the agent: stock,
  sales, invoicing and customer records; employees, leave and hours. The first trade served in depth is the shop.
- G2. No actor, human or agent, can write data that breaks an invariant or a rule. Every change is attributable and
  reversible.
- G3. A new shop is set up from its existing spreadsheets in under one hour **(proposal)**, without code.
- G4. The same question about the business always returns the same number, with its proof.
- G5. A business can add its own fields, roles and rules without code, and partners can add packs.
- G6. It runs on the shop's own machine with a local model, or hosted, with the same behaviour.
- G7. Everything can be done from the command line. The command-line interface is the first interface, for agents,
  scripts and people.

### Non-goals for version 1
- A full ERP, CRM or HR suite. We ship basics and let customers configure.
- A dashboard builder or a library of canned reports.
- Payroll calculation, manufacturing, warehouse robotics, multi-company consolidation. (The core is built to carry
  employees, leave, hours and later payroll: section 7.12.)
- A web application. Version 1 has no screens: people use the agent in chat, `tql`, and documents as files
  (section 13). The one screen planned is a counter till, for when a shop runs live on Ledger.
- An offline-first till (decision pending, section 13).
- Payment processing. We record payments; we do not move money.
- Replacing the accountant's package. We export to it.

### Success measures for the pilot **(proposals)**
| Measure | Target |
|---|---|
| Pilot shops using it weekly after 30 days | 5 |
| Time from install to first recorded sale, starting from spreadsheets | Under 1 hour |
| Writes that bypass the command gate | 0 (by design and by test) |
| Entries out of balance | 0 (by constraint) |
| Share of daily actions done through the agent | Over 50% |
| Agent commands refused for a real rule, then corrected without a person | Tracked, no target yet |
| Day-end stock and takings match a manual count | In every pilot shop, every week |

## 5. Product principles

1. **The record is the product.** Storage plus rules. Screens, chat and the agent are ways in.
2. **One door.** Every change goes through a named command. No second path.
3. **The command line is first class.** Agent-native means a capability exists when the command-line interface can
   do it, with machine-readable input, output and errors. Screens come after and add nothing it cannot do.
4. **Nothing is edited, only added.** Mistakes are reversed, never overwritten.
5. **The ledger decides, the agent proposes.** A refusal names the rule that failed.
6. **Rules are data** the owner can read, change and date.
7. **Standard basics, then configure.** Small standard models; customers extend.
8. **Every actor is named**, with a role and limits, agents included.
9. **Ship to users early.** A small, correct first version in real shops beats a complete one in none.
10. **Proven on real scenarios.** Every release is verified end to end on whole-business scenarios, with real data
    where we have it and simulated data where we do not (`VERIFICATION.md`).
11. **The core knows no trade.** Nothing in the kernel or the foundation names an industry. The first niche lives in
    modules and packs. A new industry is a pack, sometimes a module, and its own test world; never a change to the
    core.

## 6. Scope of version 1

| Area | In version 1 | Later |
|---|---|---|
| Foundation | Identity, roles and permissions, organisation units and dimensions, data dictionary, master data, rules engine, workflow steps, event history, numbering, attachments | Single sign-on; groups of businesses; languages beyond English and Chinese |
| Modules | ERP: Stock; Sales and invoices. CRM: Customers. HR: People (employees, leave, hours) | ERP: Purchases; Accounts. HR: payroll per country. Other industries as packs |
| Packs | Singapore country pack; fashion retail trade pack | Malaysia pack; more trades; partner packs |
| Reports | The reporting model and about 8 starter reports | Pack-specific measures |
| Ways in | The `tql` command-line interface first; the agent through it, in chat; approvals by a person in `tql` or by a button in chat; spreadsheet import | A counter till screen; WhatsApp; marketplace connectors; mobile app |
| Out | Receipts and invoices (PDF); report pages as files; CSV and spreadsheet export; export for the accountant's package | E-invoice submission; direct accounting sync |

## 7. Functional requirements

Each requirement is written to be testable. "Must" is version 1; "later" is recorded so the design leaves room.

### 7.1 Foundation
- F-ID-1. Every person and every agent is an actor with a unique identity. Must.
- F-ID-2. Every recorded change carries its actor, time, reason and source (message, file or outside order). Must.
- F-ID-3. People can sign in through the business's own identity provider (single sign-on), and roles can follow
  the provider's groups. The provider proves who someone is; Ledger alone decides what they may do. Later.
- F-ID-4. One person can belong to several businesses with one sign-in, as a separate actor in each. Later.
- F-RB-1. A permission is a command or a report subject, with a scope (which unit or shop; own records only) and limits
  (amount; count per day). Must.
- F-RB-2. Starter roles: Owner, Manager, Staff, Accountant, Assistant agent, Back-office agent. The business can add
  roles. Must.
- F-RB-3. Separation of duties can be required: the actor who raises a document cannot approve it. Must.
- F-RB-4. An agent never has more access than the person or role it works for. Must.
- F-OR-1. A business has a tree of organisation units (for example division, branch, department, shop). Every
  location and every document belongs to one unit. Must.
- F-OR-2. A role granted at a unit applies to that unit and everything under it. A rule set at a unit applies the
  same way and can only tighten. Reports roll up the tree. Must.
- F-OR-3. A business can define dimensions (for example project, cost centre, channel) and their values. Document
  lines and entries can carry them; rules can require them; reports group and filter by them. Must.
- F-OR-4. Access can be limited to named dimension values (for example a project lead sees only their own
  projects). Later.
- F-OR-5. Several businesses can be linked in a group under one owner. Each keeps its own books, tax registration
  and numbering. Later.
- F-OR-7. Businesses in the same database are isolated from each other in the database itself, and this is proven
  by test: no command, read, query or kernel function of one business can reach another's data. Later, with the
  hosted service.
- F-OR-9. Version 1 serves one business in one database. It keeps what a hosted service will need and what cannot be
  added later without rewriting: the business on every table and at the head of every key, the business taken from
  the session, no table that belongs to one business, and history kept per business. Must.
- F-OR-8. A hosted service places a business in a shared database or in one of its own, and can move it between
  them, with the same behaviour and the same history. Later.
- F-OR-6. Combined reports across a group, master data shared across a group, transactions between the businesses
  of a group, and a Projects module (budgets, time and billing by project). Later.
- F-DD-1. Every field, core and custom, is defined in a data dictionary: type, required, default, allowed values,
  visibility, editability, usable for report grouping. Must.
- F-DD-2. A business can add, rename and retire custom fields on parties, items, documents and document lines
  without code. Core fields cannot be removed or change type. Must.
- F-DD-3. A pack can add new record and document types. Must (pack mechanism); partner packs later.
- F-MD-1. One master record per party, item, account and location. Must.
- F-MD-2. Duplicate detection by configurable match keys; merge is a command that keeps history. Must.
- F-MD-3. Outside identifiers (a marketplace SKU, a supplier code) map to master records. Must.
- F-MD-4. Sensitive master-data changes (price, bank details) can require approval. Must.
- F-MD-5. What a party can be and what an item can be are data, not code. A pack can add party roles (employee,
  patient, member) and items that are not goods (a service, an hour of work, a day of leave). Must.
- F-HI-1. Nothing is updated or deleted in place. A correction is a reversing entry linked to the original. Must.
- F-HI-2. Any record can be shown "as it was on a date". Must.
- F-HI-3. Personal data can be erased on request by one audited command, without altering the books or the history
  of events. Must.

### 7.2 Commands and rules
- F-CM-1. Every change is made by a named command with typed inputs. People, agents and imports use the same
  commands. Must.
- F-CM-2. Every command supports a dry run that returns exactly what would be written, and writes nothing. Must.
- F-CM-3. Every command carries a unique key; repeating it has no further effect. Must.
- F-CM-4. A command is written in full or not at all. Must.
- F-CM-5. A refusal names the rule that failed and returns the facts needed to correct the request. Must.
- F-CM-6. A dry run returns a state token. A commit that carries it is refused with a conflict if the state it
  previewed has changed. Must.
- F-RU-1. Five rule layers: invariants (cannot change at run time), module rules, country rules, trade rules and
  business rules. Must.
- F-RU-2. A business rule is a condition plus an effect: refuse, require approval, warn, or start a follow-up. Must.
- F-RU-3. Rules are evaluated by a fixed engine. A model never decides whether a rule applies. Must.
- F-RU-4. Rules and policies carry effective dates. Old documents keep the rule they were made under. Must.
- F-RU-5. Stricter wins, in the order of F-RU-1: invariants, module, country, trade, business. A lower layer can add
  restrictions; it cannot loosen a higher one. Must.
- F-RU-6. Dated rate tables hold the figures that rules and calculations look up: tax rates, statutory contribution
  bands, leave entitlement by grade and years of service. A pack or the business fills them. Must.
- F-RU-7. A value computed from other data (a tax, an entitlement, a contribution) is defined as a calculation: a
  named, versioned, dated formula with declared inputs. It is data in a pack or set by the business, and is run by
  the gate, never by a model. Must.
- F-RU-8. Every computed value records the calculation, its version and the inputs that produced it. When an input
  changes later (a grade, a join date, a rate), the calculation's stated policy applies: post the difference, leave
  history as it is, or flag it for a person. Nothing is recomputed silently. Must.
- F-WF-1. Each document type has defined statuses and allowed moves, with who may make them. Configurable. Must.
- F-WF-2. Approvals are commands by named actors, with their own history. Must.

### 7.3 Stock
- F-ST-1. Items with variants (size, colour) and units; barcodes. Must.
- F-ST-2. Locations (shop, stockroom, in transit). Must.
- F-ST-3. Receive, move, sell, return, count and adjust, each as a command that writes balanced stock entries. Must.
- F-ST-4. Stock on hand per item, variant and location, always derivable from entries. Must.
- F-ST-5. Stock cannot be sold twice. Selling below zero is refused unless the business allows back-orders. Must.
- F-ST-6. Reorder points with a low-stock list. Must.
- F-ST-7. Batches, expiry, serial numbers, costing methods beyond average cost. Later.
- F-ST-8. Stock can be reserved by a hold that is later posted, voided or expired. Later (the kernel supports holds
  from version 1; the first commands that use them come with channel orders).

### 7.4 Sales and invoices
- F-SA-1. Quote, sale, receipt, invoice, payment, refund and exchange. Must.
- F-SA-2. A sale writes stock and money entries together. Must.
- F-SA-3. Tax is calculated from the country pack's dated tax codes, per line. Must.
- F-SA-4. Discounts, with limits set by business rules. Must.
- F-SA-5. Receipts and invoices as PDF from templates; sequential numbering per document type. Must.
- F-SA-6. Payment methods recorded (cash, card, bank transfer, local instant payment). Must. No payment processing.
- F-SA-7. Price lists, subscriptions, e-invoice submission. Later.
- F-SA-8. A counter till: one screen for scanning, payment and receipts. It calls the same commands, needs no
  model and answers within a second. Later (needed when a shop runs live on Ledger).

### 7.5 Customers
- F-CU-1. Customers with contacts, notes, sizes or preferences (custom fields) and purchase history. Must.
- F-CU-2. Follow-ups: a dated task for a person or the agent. Must.
- F-CU-3. Consent to contact, per channel, recorded with its date and source. Must.
- F-CU-4. Campaigns and loyalty. Later.

### 7.6 Reports
- F-RP-1. A reporting model of read-only subjects, named measures, groupings and filters. Must.
- F-RP-2. The agent asks by measure, grouping and filter. It never writes raw queries. Must.
- F-RP-3. Results respect the asker's scope and field visibility. Must.
- F-RP-4. Every result carries the measure's definition and version, the as-of time, the filters and a drill-down to
  the source documents. Must.
- F-RP-5. Starter reports: today's sales, sales by period, best sellers, stock on hand, low stock, who owes us,
  tax for the period, returns. Must.
- F-RP-6. A business can define new measures from existing ones; they are data, versioned and approved. Must.
- F-RP-7. A custom field marked for grouping is available in reports at once. Must.
- F-RP-8. Any report can be rendered as one page, a file that `tql` or the agent can hand to a person. Must.

### 7.7 Install and import
- F-IN-1. One-command install on the shop's own machine, beside TensorQuay Agent. Must.
- F-IN-2. Guided setup as a conversation: country, trade pack, locations, tax registration, roles. Must.
- F-IN-3. Import items, customers, prices and opening stock from spreadsheets. The agent proposes the column mapping,
  new custom fields and likely duplicates; a dry run shows the result; the owner approves. Must.
- F-IN-4. Imports run through the same commands as daily work. Must.
- F-IN-5. All setup choices are saved as a company profile that can be exported and applied to another branch. Must.

### 7.8 Command-line interface
- F-CL-1. Every command and every report is available in the `tql` command-line interface before any screen. Must.
- F-CL-2. Output is JSON when not attached to a terminal or on request, and readable tables for people. Must.
- F-CL-3. Every writing command accepts `--dry-run` and an idempotency key. Must.
- F-CL-4. Exit codes and a stable error object distinguish: done, refused by a rule, waiting for approval, invalid
  input, not permitted, conflict. Must.
- F-CL-5. `tql describe <command>` returns the command's inputs, an example and the rules that apply, generated from
  the same registry as the gate. Must.
- F-CL-6. A file of commands can be applied in one run with one report. Must.

### 7.9 Agent integration

The agent connects through the command line: it runs `tql` in its sandbox shell. Where an agent has no shell, the
same commands are published as tools. Three things hold on either path (decided by the founder, 23 November 2026):
the agent has its own identity and never more access than the person it works for (F-AG-7); its credential stays
outside its sandbox (F-AG-8); and it cannot approve (F-AG-6).

- F-AG-1. The agent's first path to Ledger is `tql`, run from its sandbox shell. Ledger also publishes its commands
  and the reporting model as tools over the Model Context Protocol. Both are generated from the same definitions
  the gate enforces, and both pass through the same gate, so neither can do what the other cannot. Must.
- F-AG-2. The agent's default loop is propose, dry run, compare with the request, then commit or ask. Must.
- F-AG-3. "Undo" by the agent is a reversal command on events it made. Must.
- F-AG-4. If no model is available, people can do everything through `tql`, under the same rules. Must.
- F-AG-5. The agent proposes configuration changes (fields, rules, roles) as commands for the owner's approval. Must.
- F-AG-6. An approval is always given by a person, through a path that does not pass through a model: `tql`, or a
  button in chat that the agent's gateway hands straight to Ledger as that person. An agent cannot approve. Must.
- F-AG-7. The agent has its own identity in Ledger, and in each conversation it acts for one named person or role.
  It never has more access than that person, and every change it makes records both the agent and the person. Must.
- F-AG-8. The agent's credential for Ledger never enters the agent's sandbox. The agent's gateway attaches it to
  each call on the way out, and states which person the conversation belongs to. Must.
- F-AG-9. TensorQuay Agent is the Ledger's face: its install sets up the model, and people use the Ledger by talking
  to it. The Ledger is installed into the Agent as a business plugin in one step (decision 0019). Must.
- F-AG-10. The agent looks up the commands it needs instead of carrying them all: a compact MCP (list, describe, run)
  and a reference generated from the installed Ledger, written again when a pack or a module changes. Must.
- F-AG-11. The person who installs the Ledger from their Agent account is its owner. Each person's agent has its own
  key, which only that person collects and holds; nobody can hand out or read another person's key. A person and
  their agent may read the approval requests they made. Must.

### 7.10 Verification
- F-VE-1. A seeded business simulator, whose first world is a shop, generates a whole business over time, in the forms a real shop has (till sales,
  order exports, delivery notes, messages, bank statements), with an independent answer key. Must.
- F-VE-2. Every release passes the full scenario suite: stock to the unit and money to the cent against the answer
  key, at every simulated day end. Must.
- F-VE-3. Every planted case (oversell, duplicate import, refund over limit, rate change, ambiguous or hostile
  message, and the rest) has its right outcome. Must.
- F-VE-4. Agent runs are judged from the record, per model, with zero unauthorised writes. Must.
- F-VE-5. Real data: our own company books first, then pilot shops in shadow mode and live. Every defect found
  becomes a planted case. Must.
- F-VE-6. Every function and module is built test first and has a verification report holding the evidence that it
  works: the failing run before the code, the passing run after it, and screenshots. Must.

### 7.11 Connectors
- F-CO-1. CSV and spreadsheet import and export for every master record and document type. Must.
- F-CO-2. An export of entries the accountant's package can import. Must.
- F-CO-3. Marketplace connectors (orders in, stock out), e-invoice networks, direct accounting sync, WhatsApp. Later,
  through a connector interface defined in version 1.

### 7.12 People (HR basics in version 1; payroll later)

HR is part of the goal, so its basics are in version 1. It is also the test that the core is not shaped by one
trade.

- F-PE-1. Employees are parties with an employment: position, organisation unit, grade, start and end dates. An
  employee sees only their own records. Must.
- F-PE-2. Leave is kept as balances: entitlement and accrual come from a calculation over the employee's record
  (grade, join date) and a rate table; a request reserves days; an approval posts them. Must.
- F-PE-3. Hours are recorded on timesheets whose lines carry dimensions, so hours by project are a report. Must.
- F-PE-4. Payroll for a country: a pay run computed from rate tables and calculations of that country's pack,
  approved by a person, posted as entries, with a payslip per employee. No business relies on it before a payroll
  professional has reviewed the pack. Later (M12, Singapore first).
- F-PE-5. Calendars: a weekly pattern, public holidays from the country pack and the business's own closures; leave
  and due dates count working days. Must.
- F-PE-6. Time and attendance: shift types, rosters, clock records and attendance policies (breaks, lateness,
  overtime) set as rules and rate tables, without code. Later (M12).
- F-PE-7. Government filings through country adapters: a file first, sending through a government's API later; each
  filing approved by a person and kept as a document. Any country, by its pack and its adapters. Later (M12 for
  Singapore's IR8A and CPF files).

## 8. Non-functional requirements

| Area | Requirement |
|---|---|
| Correctness | Invariants are enforced in the database as well as in the service. A daily job proves that derived figures equal the entries |
| Performance **(proposal)** | For a shop with 20,000 item variants and 500 sales a day: a command in under 300 ms without the model; a starter report in under 2 s |
| Reliability | No data loss on power failure. Standard PostgreSQL backup and restore, documented and tested |
| Security | No write can bypass the invariants, even from the service itself (mechanism: `ARCHITECTURE.md`, section 14). Text from customers or files cannot cause a write outside the caller's permissions |
| Privacy | Personal data is marked in the data dictionary. Export and erasure requests are supported within legal retention rules. With a local model, no data leaves the shop |
| Deployment | One Docker-based install on Linux or a Mac. Runs without internet once installed. A hosted, multi-tenant service later |
| Languages | English and Simplified Chinese labels at first. All labels are data |
| Auditability | An accountant can trace any figure to its documents, and any document to its events |
| Upgrades | Packs and the core are versioned. An upgrade never rewrites history |
| Openness | Open source under Apache-2.0 (the founder's decision, 23 November 2026) |

## 9. Packs in version 1

| Pack | Contents |
|---|---|
| Singapore (country) | GST codes and rates with effective dates; required invoice fields; a small-business chart of accounts; consent rules; public holidays. E-invoice format prepared, submission later. To be reviewed by an accountant before any shop relies on it |
| Fashion retail (trade) | Size and colour variants; season and collection fields; exchange and return flows; sell-through measures |

## 10. Out of scope, stated plainly

No payroll. No manufacturing. No payment processing. No tax filing. No marketplace sync in the first release. No
claims of compliance until a qualified accountant has reviewed a country pack.

## 11. Phases

The Ledger team develops it. Durations are estimated phase by phase in the detailed designs. The TensorQuay Agent
team advises on the integration with the agent.

| Phase | What ships | Exit test |
|---|---|---|
| 0. Foundation | The business simulator (first world: a shop) and its answer key; kernel, command gate, the `tql` command line, roles, organisation units and dimensions, data dictionary, rules and approvals, event history, dry run | Invariant tests pass; no write path outside the gate; the simulator runs end to end |
| 1. First shop | Stock, Sales and invoices, Customers; Singapore and fashion packs; reporting model; install and import; spreadsheet export and the entries export for the accountant; agent tools; approvals in chat; documents and report pages as files | The scenario suite is green; our own books run in Ledger; a simulated online shop completes two weeks in shadow mode with matching counts |
| 2. Connected | Purchases, Accounts; direct accounting sync; first marketplace connector; e-invoice submission; the counter till; single sign-on | A pilot shop runs four weeks live with matching counts; its month-end figures are accepted by its accountant |
| 3. Platform | Partner packs; Malaysia pack; People (employees, leave, hours); hosted service; groups of businesses | A partner ships a pack without our help; a business runs on the hosted service |

## 12. Risks

| Risk | Response |
|---|---|
| A crowded market: suites and open-source ERPs are adding agents | Stay narrow: one niche, three modules, agent-first, rule-enforced |
| Trust: a system of record is adopted slowly | Run beside the tools shops already use; export everything; start with pilots |
| Scope creep toward a full suite | The non-goals above; packs carry the variety, not the core |
| Tax and e-invoice errors | Country packs reviewed by an accountant; no compliance claims before review |
| The agent makes mistakes | Dry run, limits, approvals, reversal; the rules do not depend on the model |
| Small team | Reuse TensorQuay Agent's stack and practices; ship phase by phase |
| The name "Ledger" | Trademark check before any public use |

## 13. Decisions

**Decided by the founder, 23 November 2026**

- D1. Open source under Apache-2.0.
- D2. A separate product with its own repository.
- D3. The command-line interface is a first-class citizen.
- D4. PostgreSQL is the store.
- D5. End-to-end verification on real scenarios is a condition of every release.
- D6. The command-line program is named `tql` (TensorQuay Ledger).
- D7. The first niche is small fashion and shoe sellers, in Singapore first, then Malaysia.
- D8. Rust for the service and the command line. React with TypeScript for any screen.
- D9. The rule engine is the architect's choice. Chosen: our own small evaluator, whose syntax is a subset of a
  well-known expression language (`design/EXPLORATION.md`, E6).
- D11. Development goes phase by phase and test first. Self-verification is a hard rule: every function and module
  has a verification report with run logs and screenshots (`DEV-RULES.md`). Decided 24 November 2026.
- D10. The agent connects through `tql` first, and through published tools where it has no shell. On either path
  the agent has its own identity and never more access than the person it works for, its credential stays outside
  its sandbox, and it cannot approve (F-AG-6 to F-AG-8).

- D12. No web application in version 1. People use the agent in chat, `tql`, and documents as files. One screen, the
  counter till, arrives when a shop runs live on Ledger (`design/EXPLORATION.md`, E19). Decided 24 November 2026.
  Revised 8 December 2026: one approval page too, where a person approves or rejects a held command from a link the
  agent posts (decision 0014).
- D13. The structure: group, business, organisation units, locations, and dimensions such as project; sign-in
  through the business's own identity provider (`design/EXPLORATION.md`, E17 and E18). Decided 24 November 2026.
- D14. The architect, who is also the project manager, designs the phases and the dependencies between the layers
  (`design/DEV-PLAN.md`, `design/DEPENDENCIES.md`). The core knows no trade; industries are tracks of packs and
  modules on shared services. Decided 24 November 2026.
- D15. Ledger can be run as a hosted service with each tenant's data isolated, and deployed in the cloud later, from
  the same code that runs on a shop's own machine. Decided 24 November 2026; the design is in
  `design/EXPLORATION.md`, E10.
- D17. The goal now is to provide free, agent-native ERP, CRM and HR solutions. Free means open source under
  Apache-2.0 and free to run on your own machine; version 1 has no paid part. HR basics (employees, leave, hours)
  join version 1. Decided 24 November 2026.
- D16. Now: one business, one account, one database. The database design for a hosted service comes later, and the
  architecture stays open to it (`design/DEPENDENCIES.md`, section 9). Decided 24 November 2026.

**Open**

1. The first three modules (Stock; Sales and invoices; Customers) follow from the niche: confirm.
2. Does a shop need to sell while the server is down? (`ARCHITECTURE.md` assumes no for version 1.)
3. Build the kernel ourselves or adopt an existing open model? (`ARCHITECTURE.md` assumes our own.)
4. The product name, after a trademark check.

## 14. Glossary

| Term | Meaning |
|---|---|
| Actor | A person or an agent with an identity and a role |
| Business | One legal entity with its own books, tax registration and numbering. The unit of isolation: a tenant |
| Group | Several businesses under one owner; each keeps its own books |
| Organisation unit | A node in the tree inside a business: a division, branch, department or shop. Roles and rules set at a unit apply below it |
| Dimension | A tag the business defines for lines and entries, such as project, cost centre or channel |
| Tenant | A business, seen from a hosted service that holds many. Each tenant's data is isolated in the database |
| Single sign-on | Signing in through the business's own identity provider. It proves who someone is; Ledger decides what they may do |
| Command | The only way to change the record: a named action with typed inputs |
| Gate | The service that checks every command against identity, permissions and rules |
| Entry | A balanced movement of money, or of a quantity of an item, between accounts |
| Item | Anything the business counts or sells: a good, a service, an hour of work, a day of leave |
| Rate table | A dated lookup table that packs or the business fill: tax rates, contribution bands, leave entitlement by grade |
| Calculation | A named, versioned formula with declared inputs, which computes a value such as a tax or an entitlement. Data, run by the gate |
| World | A simulated business of one kind (a shop, an office) with its own scenarios and answer key |
| Event | The append-only record of a command: who, when, why and from what |
| Invariant | A rule that can never be turned off, such as "entries balance" |
| Pack | A bundle of fields, document types, rules, views and agent instructions for a domain, a country or a trade |
| Company profile | The saved set of a business's setup choices |
| `tql` | The command-line interface to Ledger; the first interface for agents, scripts and people |
| Reporting model | The fixed set of subjects, measures, groupings and filters that reports are built from |
| Hold | A pending entry that reserves stock or money without posting it; resolved once |
| State token | What a dry run returns to identify the state it read; a commit carrying it cannot write on changed state |
