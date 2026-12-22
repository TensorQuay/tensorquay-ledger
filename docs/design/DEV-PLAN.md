# TensorQuay Ledger: Development Plan (all phases)

| | |
|---|---|
| Status | Refined plan v0.3: the Agent as the face, how functions plug in, People in depth (17 December 2026). v0.2 was the founder's go for the foundation (24 November 2026) |
| Date | 17 December 2026 (v0.3); 24 November 2026 (v0.2) |
| Author | The Ledger team |
| Reads with | `README.md` (index), the four phase designs (what each part is), `EXPLORATION.md` (why) |

The phase designs say **what** each part is. This plan says **in what order** it is built, across all phases. It
follows the layers of `../ARCHITECTURE.md`, section 4: the foundation first, then the shared services, then the
domain tracks.

## 1. What changed in this refinement

### 1.1 17 December 2026 (v0.3)

The founder's direction of 17 December 2026, with decisions 0019 and 0020:

| Before | Now | Why |
|---|---|---|
| The agent reaches the Ledger by `tql` or one MCP tool per command; how people talk to it was left to the agent | TensorQuay Agent is the face: the model set at its install, the chat, people's keys. The Ledger is its business plugin, installed in one step. New package P1-15 in M8, about 6 days | An agent-native product has its model from install; a person guides the agent, and the Ledger keeps the record and the rules (decision 0019) |
| Every tool in the agent's prompt | Tools on demand: a compact MCP (list, describe, run) and a reference generated from the installed Ledger | The prompt must not grow with every module and pack |
| Keys for agents issued by the owner by hand | The owner is bound at install from their Agent account; each person collects their own agent's key; nobody holds another's | Who a person is in the Agent decides who they are in the Ledger |
| HR was one module, with payroll "later" | HR is a family: People (with leave and hours) in version 1; Time (rosters, shifts, attendance) and Payroll in a new milestone, M12 | A business installs only what it needs; HR holds many parts |
| Calendars were not designed | Calendars and working days are a foundation building block, in M9 (+4 days) | Leave, due dates and attendance count working days |
| Countries were packs | Countries are packs and country adapters (one per government filing), files first | Not only Singapore; a new country changes no module (decision 0020) |

### 1.2 24 November 2026 (v0.2)

| Before | Now | Why |
|---|---|---|
| Four phases, each a list of work packages | Twelve milestones in build order, each ending in something that runs and is proven | A milestone is a point where we can stop, show and correct |
| Phase 0 built its parts one after another; `tql` came tenth | A walking skeleton first: one command end to end through `tql`, the gate, the kernel and the event history | Integration risk is met in the second milestone, not the last |
| Shared services and the shop were one phase | Shared services are their own milestone, proven without any shop | They serve every industry; a second track must not wait for the shop |
| People (HR) stood in the last phase | Its own track after the shared services; its place against the shop track is a business choice | It depends on nothing in the shop |
| Phase 0 packages were single blocks | Each is broken into tasks with a deliverable and a proof | The foundation starts now |

No work package was removed. Sizes are unchanged; the totals are those of `README.md`, section 3.

## 2. Rules of the build

The binding rules are in `../DEV-RULES.md`: phase by phase, test first, self-verification, and a verification report
with run logs and screenshots for every function and module. In short:

1. **Cases before code.** A work package starts by writing its cases (`VERIFICATION.md`, section 3). It is done when
   they pass.
2. **A walking skeleton, then breadth.** Each layer first carries one thin path end to end, then widens.
3. **The suite is the gate.** Nothing is merged with a failing suite. The suite grows with every package.
4. **One door from the first day.** Even the skeleton writes only through the gate and the kernel functions.
5. **A decision record before the code it concerns** (`../ARCHITECTURE.md`, section 18).
6. **Documents stay true.** A package that changes a design updates the phase document in the same change.
7. **Small steps.** One task, one commit, with the cases it satisfies named in the message.
8. **A capped build.** Compile and test jobs run with limits on memory and parallel jobs, so a shared development
   machine is never starved.

**Done, for a task:** its tests were written first and seen to fail; they pass; its verification report holds the
red and green run logs and the screenshots, with their hashes.

**Done, for a work package:** every task is done; its cases pass; the whole suite passes; invariant tests still
pass; `tql describe` is correct for any new command; the phase document matches what was built.

**Done, for a milestone:** its summary report links every report in it and shows the result of its exit test
(`../VERIFICATION.md`, section 11); the founder's checkpoint, if it has one, is shown.

## 3. The order: twelve milestones

```mermaid
flowchart LR
  M0["M0 Ground"] --> M1["M1 Walking skeleton"] --> M2["M2 Kernel"] --> M3["M3 Access and structure"]
  M3 --> M4["M4 Gate and tql"] --> M5["M5 Dictionary, rules, calculations"] --> M6["M6 Foundation exit"]
  M6 --> M7["M7 Shared services"]
  M7 --> M8["M8 Shop track: version 1"]
  M7 --> M9["M9 People track"]
  M8 --> M10["M10 Connected and live"]
  M10 --> M11["M11 Platform"]
  M9 --> M11
  M9 --> M12["M12 People in depth"]
```

| Milestone | Layer | Work packages | What runs at the end | Effort |
|---|---|---|---|---|
| M0 Ground | Tools | P0-01, P0-02, first part of P0-03 | The repository builds; a hand-written case runs; the simulator frame produces two tiny worlds and their answer keys | 9 |
| M1 Walking skeleton | Core | First parts of P0-04, P0-05, P0-07, P0-10 | `tql journal post` with dry run, a key and an event, proven by the first case | 10 |
| M2 Kernel | Core | Rest of P0-04 and P0-05 | All kernel records, holds, numbering, the hash chain, reversal; property tests cannot break an invariant | 7 |
| M3 Access and structure | Core | P0-06, P0-13 | Actors, roles, row-level security, organisation units, dimensions; the can-and-cannot table passes | 8 |
| M4 Gate and `tql` | Core and shared | Rest of P0-07 and P0-10 | The full pipeline, the state token, approvals; every command reachable and described | 7 |
| M5 Dictionary, rules, calculations | Core | P0-08, P0-14, P0-09, P0-15 | Custom fields; our expression evaluator; rules with dates; rate tables, calculations, derivations | 20 |
| M6 Foundation exit | Core | P0-11, rest of P0-03, P0-12 | Both worlds, the shop subset and the goods-free one, run end to end and match their answer keys; bypass tests pass | 10 |
| M7 Shared services | Shared | P1-01, P1-07, P1-08, P1-09, P1-10, P1-11, P1-12 | Packs, the reporting model, set-up, import, exports and pages, agent tools, approval in chat; proven on the goods-free world with a reference pack | 44 |
| M8 Shop track: version 1 | Domain, country, trade, agent | P1-02 to P1-06, P1-13, P1-14, P1-15 | Stock, Sales and invoices, Customers; the Singapore and fashion packs; our own books; a simulated pilot in shadow mode; the Ledger used through TensorQuay Agent | 53 (47 re-estimated in `m8-shop-track.md`, and 6 for P1-15) |
| M9 People track | Foundation, domain | P3-07, calendars | Calendars and working days; employees, leave from calculations, hours; the office world | 12 |
| M10 Connected and live | Domain and shared | P2-01 to P2-12 | Purchases, Accounts, connectors, the counter till, single sign-on; a pilot live for four weeks | 72 |
| M11 Platform | Hosting | P3-01 to P3-06, P3-08 to P3-10 | The hosted service, the pack registry, the Malaysia pack, groups | 48 |
| M12 People in depth | Foundation, domain, country | P3-11 to P3-15 | Clock times; the Time and Payroll modules; the Singapore payroll pack; the IR8A and CPF files | 36 (first estimate) |

Effort is in working days. M0 to M6 are phase 0 (71). M7 and M8 were planned as phase 1 (84). M9 and M11 are phase 3
(56). M10 is phase 2 (72). The total was 283. With M8's re-estimate (+7), P1-15 (+6), calendars (+4) and M12 (36), it
is 336.

**Version 1 is M0 to M9** (163 working days in v0.2, 180 now): the foundation, the shared services, ERP and CRM basics,
HR basics, and the Ledger used through TensorQuay Agent.
The goal is free, agent-native ERP, CRM and HR, so the People track (M9) is part of version 1, not an extra.

**The one choice of order.** With one developer, M8 and M9 follow one another. The default is ERP and CRM first,
because the first niche is the shop. If an HR user comes first, M9 moves ahead of M8 at no extra cost.

## 4. The foundation in detail (M0 to M6)

Each task names its deliverable. "Cases" are files in the suite; "migration" is a numbered SQL file.

### M0 Ground

| Package | Tasks | Deliverable | Proof |
|---|---|---|---|
| P0-01 Repository | Workspace and toolchain; format, lint and test as one check command; commit hooks; a capped build wrapper; the first decision records | A workspace that builds with one command | A commit with a failing check is refused |
| P0-02 Cases and runner | The case file format (given, when, then, requirement ids); a runner that reads cases, drives a command line and compares; a report of pass and fail by requirement | `cases/`, the runner | A hand-written case passes; a wrong expectation fails with a clear difference |
| P0-03 Simulator, first part | The frame: seed, calendar, people; the answer-key ledger, sharing no code with the service; two tiny worlds: a shop subset (items, opening stock, money and quantity journals) and a goods-free one (people, days, hours) | The simulator, two worlds, their answer keys | The same seed gives the same inputs and the same answer key, twice |

### M1 Walking skeleton

| Package | Tasks | Deliverable | Proof |
|---|---|---|---|
| P0-04, first part | Migrations for account, entry, entry line, balance; `post_entry` with the balance check and the fixed lock order; the service role without write rights on kernel tables | Migrations; kernel access code | Direct writes as the service role fail; an unbalanced entry fails |
| P0-05, first part | The event table; `append_event` written last; the idempotency key | Migration; event store code | A repeated key returns the first result and writes nothing |
| P0-07, first part | The HTTP service; `journal.post` through validate, plan, dry run and commit, with the two smallest master-data commands it needs (`account.add`, `item.add`) | `ledgerd` | Dry run and commit agree; a dry run writes nothing |
| P0-10, first part | `tql` with one command, JSON output, the reply envelope and exit codes | `tql` | The first simulator case passes through `tql` only |

The tasks of M1, their order and their cases are in `m1-walking-skeleton.md`.

**Checkpoint for the founder:** the first thing that can be tried by hand, on one machine.

### M2 Kernel

| Package | Tasks | Deliverable | Proof |
|---|---|---|---|
| P0-04, rest | Parties, items and variants with versions; documents, lines, statuses, numbering; holds and `resolve_hold`; `redact_party`; deferred constraints; triggers against update and delete; property tests | Migrations; all seven kernel functions | Random command sequences cannot unbalance an entry, oversell through a hold, or change history |
| P0-05, rest | The hash chain and `audit verify`; reversal as a new event; record "as of" a date | Event store complete | A changed row breaks verification; a reversal restores the prior balances |

### M3 Access and structure

| Package | Tasks | Deliverable | Proof |
|---|---|---|---|
| P0-06 Access | Actors, credentials (hashed, expiring); roles, permissions, limits counted from events; row-level security on every table, by scope; field classes in read views; the agent bound to its principal | Foundation migrations; the access checker | The can-and-cannot table for the six starter roles; a wrong query still returns no foreign rows |
| P0-13 Structure | The organisation tree and scope by unit; dimensions and their values with dates; unit and dimensions on documents and entry lines; rules of validation | Migrations; the organisation tree and dimension services | A manager of one unit cannot read another; a closed dimension value is refused |

### M4 Gate and `tql`

| Package | Tasks | Deliverable | Proof |
|---|---|---|---|
| P0-07, rest | The command registry and contracts; the full pipeline in its fixed order; the state token; holding for approval with the `approval.request` event; approve, reject, expire; agents cannot approve | The gate complete | A stale token is refused; an approval commits on the current state; proposer cannot approve |
| P0-10, rest | Commands generated from the registry; `describe` and `commands`; `apply -f`; `--fields`, `--limit`, `--cursor`; tables on a terminal | `tql` complete | Every registry command is reachable; exit codes match the cases |

### M5 Dictionary, rules, calculations

| Package | Tasks | Deliverable | Proof |
|---|---|---|---|
| P0-08 Dictionary | Record types and field definitions; validation of custom fields at the gate; add, rename, retire; field classes | The dictionary service | A custom field is added, validated, renamed and retired by commands |
| P0-14 Evaluator | The grammar (a subset of a known expression language); parser; type check against declared facts; interpreter with exact numbers; rendering in words; size and step limits | The expression crate, with no input or output | The reference set; property tests; nothing uses floating point |
| P0-09 Rules | Rule storage with layers, units and dates; evaluation with "strictest wins"; refusals that name the rule and the facts; approval rules | The rules engine | Each rule inside, on and outside its limit; a rule changing on a date |
| P0-15 Calculations | Rate tables with dated rows; calculations with declared inputs; derivations; the three policies for later changes; `calculation.recheck`; `tql explain` | The calculator | Same inputs and date, same value; a changed input is found; `adjust` posts only the difference |

### M6 Foundation exit

| Package | Tasks | Deliverable | Proof |
|---|---|---|---|
| P0-11 Jobs | The job table and worker; reconciliation of balances; expiry of approvals and holds; nightly chain verification | The job worker | A tampered row is found; a stale approval and a stale hold expire as events |
| P0-03, rest | Both worlds over simulated weeks, checked at every day end; planted cases for the foundation | The phase-0 suite complete | Both worlds match their answer keys |
| P0-12 Exit | Bypass tests; measured performance and capacity; backup and restore drill; operator notes; re-estimate of all later milestones | The foundation release | The exit test of phase 0 |

**Checkpoint for the founder:** the foundation is complete and measured. The plan for M7 onward is re-stated in
calendar time from the pace actually achieved.

## 5. After the foundation

### M7 Shared services (phase 1, shared packages)

| Order | Package | Depends on | Note |
|---|---|---|---|
| 1 | P1-01 Packs | M6 | A small reference pack is written with it, and used by every later package of M7 |
| 2 | P1-07 Reporting model | P1-01 | Proven on journals and on the goods-free world |
| 3 | P1-10 Exports, documents, pages | P1-07 | |
| 4 | P1-09 Import | P1-01 | |
| 5 | P1-08 Install and set-up | P1-01, P1-09 | |
| 6 | P1-11 Agent tools and evaluation | P1-07 | Needs the agreed way to attach the agent's credential |
| 7 | P1-12 Ways in without screens | P1-10, P1-11 | Needs the agreed path for an approval tap |

### M8 Shop track: version 1 (phase 1, shop packages)

| Order | Package | Depends on | Note |
|---|---|---|---|
| 1 | P1-13 Shop world, complete | M7 | First, as cases before code |
| 2 | P1-02 Stock | P1-01 | |
| 3 | P1-03 Sales and invoices | P1-02 | |
| 4 | P1-04 Customers | P1-01 | |
| 5 | P1-05 Singapore pack | P1-03 | Each rule quotes the tax authority's page; no compliance claimed until a qualified accountant has reviewed it (decision 0021) |
| 6 | P1-06 Fashion retail pack | P1-02, P1-04 | |
| 7 | P1-15 The Agent as the face (decision 0019) | P1-11, P1-12 | New, 17 December 2026: the compact MCP, the generated reference, `scripts/agent-plugin` and the static `tql`, the owner bound at install, "Connect my agent", a requester reads their own request, the joint test with the Agent (task T14 of `m8-shop-track.md`) |
| 8 | P1-14 Our own books, the pilot in shadow mode, the exit | all | The pilot is a simulated online shop (the founder, 12 December 2026); a real shop follows version 1 |

### M9 People track (phase 3, P3-07)

| Order | Part | Note |
|---|---|---|
| 1 | The office world | Cases before code |
| 2 | Calendars and working days | A foundation building block (decision 0020): weekly patterns, public holidays from the country pack, a business's own closures, one calendar per unit if needed; "is a working day", "working days between", "add working days" in the expression language. About 4 days |
| 3 | The People module: profile and employment | Salary, identity numbers and bank accounts in field classes only named roles read |
| 4 | Leave from calculations, counted in working days | The People starter pack; the Singapore pack's People section (statutory leave, public holidays) |
| 5 | Hours on timesheets | |

It needs M7 only.

### M10 Connected and live (phase 2)

| Order | Package | Note |
|---|---|---|
| 1 | P2-08 Simulator additions | Cases before code |
| 2 | P2-01 Connector interface | |
| 3 | P2-02 Purchases, then P2-03 Accounts, then P2-09 their reports | |
| 4 | P2-04 Bank statements | |
| 5 | P2-11 The counter till | Before the pilot runs live |
| 6 | P2-05 Marketplace, P2-06 Accounting sync, P2-07 E-invoice | In the order the pilot needs them |
| 7 | P2-12 Single sign-on and access by dimension | |
| 8 | P2-10 The pilot live, month end, the exit | |

### M11 Platform (phase 3, without P3-07)

Control plane and isolation first (P3-01, P3-02), then Redis (P3-03), the registry and the partner toolkit (P3-04,
P3-05), groups and sign-in per business (P3-10), the Malaysia pack (P3-06), operations (P3-08), the exit (P3-09).

### M12 People in depth (new, 17 December 2026; decision 0020)

After version 1. Its place against M10 and M11 is a business choice: it needs M9 only. Each package gets its detailed
design, and these first estimates are re-made then.

| Order | Package | Size | Note |
|---|---|---|---|
| 1 | P3-11 Clock times and durations | 2 | A time-of-day field type; minutes between; the part of a window inside a span; day of week; totals over a period. The office world gains shifts and clock records |
| 2 | P3-12 The Time module | 10 | Shift types, rosters, clock records and their import from clock machines, attendance policies as rules and rate tables (breaks by project, lateness, overtime). The agent drafts a roster; the rules check it |
| 3 | P3-13 The Payroll module | 12 | Pay runs as documents (drafted, approved by a person, posted as entries); payslips; every figure a calculation with its derivation; a pay run reversed by a new event |
| 4 | P3-14 The Singapore payroll pack | 5 | CPF rates by age and wage band with their dates, SDL, the self-help group funds; reviewed by a payroll professional before any business relies on it (F-PE-4) |
| 5 | P3-15 The first filing adapters, as files | 4 | The IR8A and its appendices for IRAS's Auto-Inclusion Scheme; the monthly CPF contribution file. Sending through the government's API later, each an account and the founder's decision |
| 6 | The exit | 3 | The office world's payroll and attendance match their answer key for a year, through a promotion and a rate change |

A second country's payroll is a pack and its adapters (Malaysia: EPF, SOCSO, EIS, the monthly tax deduction), sized
when a user asks.

## 6. Checkpoints and decisions for the founder

| When | What can be seen or tried | Decision asked |
|---|---|---|
| End of M1 | One command by hand through `tql`: preview, commit, the event, a refusal | Whether to make the repository public now or at M6 |
| End of M6 | The foundation: two simulated businesses that reconcile; rules, roles and calculations set by commands | Shop first or People first after M7 |
| During M7 | Reports as pages; the agent recording and being refused | The agent's credential and the approval path, agreed with the TensorQuay Agent team |
| Start of M8 | | The pilot: simulated (decided 12 December 2026); no outside review holds M8 (decision 0021) |
| End of M8 | ERP and CRM basics: our own books in Ledger; a simulated pilot in shadow mode | When to look for a real pilot shop |
| End of M9 | Version 1: free, agent-native ERP, CRM and HR basics, for one business in one database | Whether to make the repository public now, if it is not yet |
| End of M10 | A shop running live with its month end accepted | Whether, and when, to run a hosted service |
| 17 December 2026 | | The Agent as the face (decision 0019); the proxy also accepting X25519 beside the hybrid; an early public preview of the repository |
| Start of M12 | | Which country's payroll first (Singapore assumed); a payroll professional to review the pack; whether to register for any government's API |

## 7. Estimates

- A working day here is a focused day of one experienced developer. It is not a calendar promise.
- No allowance for surprises is inside the figures. For planning, add a quarter.
- M0 and M1 measure the real pace. The plan is re-estimated at the end of M1 and again at the end of M6.

## 8. Risks to the plan

| Risk | What we do |
|---|---|
| The core turns out to be shaped by shops | The goods-free world runs from M0; a kernel change it needs is made before M2 closes |
| Our own rule evaluator grows | It is one crate with a fixed grammar; anything outside the subset is refused, not added |
| Row-level security on every table is slower or harder than planned | It arrives in M3, early, and is measured in M6 |
| The simulator's answer key repeats our own mistakes | It shares no code with the service and is checked against small cases worked by hand |
| The agent's gateway is not ready for M7 | `tql` and `tql approval approve` need no gateway; only P1-12's button waits |
| No pilot shop by M8 | Our own books are the first real use; the search starts at M7 |
| One developer | The order is strictly serial; every milestone ends in a state that can be handed on |
| TensorQuay Agent's release slips | The Ledger's MCP and `tql` work with any agent; only the joint test moves |
| A government's API needs registration or changes | Filings are files first; an adapter is one format, replaced alone |
| A payroll mistake costs people money | The pack is reviewed by a payroll professional; a pay run is approved by a person; a business runs one month beside its current payroll before relying on it |

## 9. The repository

The crates and what each may depend on are in `DEPENDENCIES.md`, section 4. The build checks the crate graph from M1
(case DEP-001), and the foreign keys and the seams kept for a hosted service from M2 (DEP-002, EXT-001). The scope
now is one business in one database; isolation between businesses is built with the hosted service in M11.

| Path | Holds |
|---|---|
| `crates/` | The crates of `DEPENDENCIES.md`, each created when its milestone starts |
| `migrations/` | Numbered, forward-only SQL, for the schemas `foundation`, `kernel`, `control` and the modules' own |
| `cases/` | Case files, by world |
| `docs/` | The PRD, the architecture, the designs, the decision records |
| `scripts/` | The one check command; the capped build wrapper; the verify script and the terminal screenshot tool |
| `verification/` | The verification reports, their evidence and the manifests of hashes, by milestone |
