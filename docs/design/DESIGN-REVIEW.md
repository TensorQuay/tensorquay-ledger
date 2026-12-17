# TensorQuay Ledger: Design Review (second pass)

| | |
|---|---|
| Status | Review of design draft v0.1 |
| Date | 23 November 2026 |
| Reviewed | `EXPLORATION.md`, `README.md`, the four phase documents, against `../PRD.md`, `../ARCHITECTURE.md` and `../VERIFICATION.md` |

The second pass checked that the detailed designs agree with each other, with the architecture and with the PRD.
It found 18 points; all are fixed in the documents. Section 6 lists what a document review cannot prove. Section 8
records the revision made after the founder's answers of 23 November 2026, and section 9 the generality review of
24 November 2026; the figures in section 2 are those of the revised documents.

## 1. How the review was done

1. **Automated checks** over every document (results in section 2).
2. **A reading against the architecture**, commitment by commitment (section 4).
3. **A reading against the PRD**, requirement by requirement (section 3).
4. **The exploration's changes** followed through every document they touch (`EXPLORATION.md`, section 3).

## 2. Automated checks

| Check | Result |
|---|---|
| Each phase document has the same 17 sections, in order | 4 of 4 |
| Each phase has an entity-relationship, a class, sequence and state diagrams | Yes: 4 ER, 4 class, 26 sequence, 26 state diagrams in total |
| PRD requirement ids are unique | 104 of 104 |
| Every PRD requirement is designed in a phase or stated as not planned | 104 of 104 (after fix 1) |
| No design cites a requirement id that does not exist | None |
| Every cross-reference to a section, a decision, a work package or an exploration question exists | All |
| Every table row sits in a table with a header and the right number of columns | All |
| Work-package sizes add up to the stated effort, and to the totals in `README.md` | 71, 84, 72, 56 working days (after fix 11 and the revisions) |
| Every command named in a diagram is listed in a phase's command table | 142 commands, none missing |
| Each phase's exit test equals the PRD's | 4 of 4 (after fix 2) |
| Diagram labels are quoted where they contain punctuation; no reserved words as ids | All (after fix 5) |

## 3. PRD requirements traced to the design

| Requirements | Phase and sections |
|---|---|
| F-ID-1, F-ID-2 identity and attribution | Phase 0: 4.1 (`event`), 4.2 (`actor`), 7, 8 |
| F-ID-3 single sign-on | Phase 2: 4.1, 5, 9.6, 14; set up per hosted business in phase 3: 4.1 |
| F-ID-4 one person, several businesses | Phase 3: 4.1, 4.2, 9.6 |
| F-OR-1 to F-OR-3 organisation units and dimensions | Phase 0: 4.1, 4.2, 8, 9.5, 10.6; reports by unit and dimension in phase 1: 4.1, 16 |
| F-OR-4 access scoped by dimension | Phase 2: 4.1, 8 |
| F-OR-5 groups of businesses | Phase 3: 4.1, 4.2, 8 |
| F-OR-7 businesses in one database are isolated, proven by test | Phase 3: 3, 8, 14, 16 (with the hosted service) |
| F-OR-9 one business in one database now, with the seams kept | Phase 0: 4, 16; `DEPENDENCIES.md`, section 9 |
| F-OR-8 shared and separate databases in the hosted service | Phase 3: 2, 3, 4.1, 8, 14 |
| F-OR-6 combined reports and transactions across a group; a Projects module | Not planned in phases 0 to 3 |
| F-RB-1 to F-RB-4 roles and permissions | Phase 0: 4.2, 8; extended in section 8 of phases 1, 2 and 3 |
| F-DD-1, F-DD-2 data dictionary and custom fields | Phase 0: 4.2 (`field_def`), 5, 10.3 |
| F-DD-3 packs add record types | Phase 1: 4.1, 4.3, 9.6; partner packs in phase 3: 5, 9.2 |
| F-MD-1 to F-MD-4 master data | Phase 0: 4.1 (`party`, `item`, `external_id`), 3 (`party.merge`), 10.2; approval of sensitive changes: 9.2 |
| F-MD-5 party roles and item kinds as data | Phase 0: 4.1 |
| F-HI-1 to F-HI-3 history and erasure | Phase 0: 4.4, 7, 9.3; erasure: 4.4 (`redact_party`), 14 |
| F-CM-1 to F-CM-6 commands, dry run, keys, state token | Phase 0: 5, 9.1, 9.4, 10.1, 11, 12 |
| F-RU-1 to F-RU-5 rules | Phase 0: 4.2 (`rule`), 5; country and trade layers arrive with packs in phase 1: 4.3 |
| F-RU-6 to F-RU-8 rate tables, calculations, and what each computed value came from | Phase 0: 4.1, 4.2, 5, 9.6, 12 |
| F-WF-1, F-WF-2 workflow and approvals | Phase 0: 4.2 (`workflow_move`), 9.2, 10.1 |
| F-ST-1 to F-ST-6 stock | Phase 1: 3, 4.1, 9, 10.4 |
| F-ST-7 batches, expiry, serials | Not planned in phases 0 to 3 |
| F-ST-8 holds | Kernel in phase 0: 4.1, 4.4, 10.5; commands in phase 2: 3, 9.1, 10.7 |
| F-SA-1 to F-SA-6 sales and invoices | Phase 1: 3, 4.1, 9.1, 9.2, 10.1 to 10.3 |
| F-SA-7 price lists, subscriptions, e-invoice submission | E-invoice in phase 2: 9.5, 10.6; the rest not planned |
| F-SA-8 the counter till | Phase 2: 5, 10.8, 13 |
| F-CU-1 to F-CU-3 customers | Phase 1: 3, 4.1 (`mod_customers.consent`), 10.6 |
| F-CU-4 campaigns and loyalty | Not planned in phases 0 to 3 |
| F-RP-1 to F-RP-7 reports | Phase 1: 4.1 (`reporting`), 5, 9.4, 11 |
| F-RP-8 a report as a page | Phase 1: 5, 6 |
| F-IN-1 to F-IN-5 install and import | Phase 1: 3, 5, 9.3, 10.5, 15 |
| F-CL-1 to F-CL-6 command line | Phase 0: 5, 11; `README.md` 2.5; `EXPLORATION.md` E7 |
| F-AG-1, F-AG-2, F-AG-4, F-AG-5 agent | Phase 1: 5, 6, 9.5, 11 |
| F-AG-3 undo | Phase 0: 8, 9.3 |
| F-AG-6 approvals come from people | Phase 0: 8; the button in chat in phase 1: 5, 9.7, 10.7 |
| F-AG-7 the agent's own identity, never more than its person | Phase 0: 4.2 (`actor`), 8; phase 1: 6, 8 |
| F-AG-8 the credential stays outside the sandbox | Phase 1: 6, 14 |
| F-VE-1 simulator | Phase 0: 2 (P0-02, P0-03), 5, 16 |
| F-VE-2 to F-VE-5 scenarios, cases, agent runs, real data | Section 16 of every phase; first complete in phase 1 |
| F-VE-6 test first, with a verification report for every function and module | Phase 0: 2, 16; `../DEV-RULES.md`; `../VERIFICATION.md`, sections 10 to 12 |
| F-CO-1, F-CO-2 import, export, accountant's export | Phase 1: 5, 7 |
| F-CO-3 connectors | Phase 2: 3 to 6, 9 |
| F-PE-1 to F-PE-3 People: employees, leave, hours | Phase 3: 4.2, 5, 8, 9.4, 9.7, 10.4, 10.5, 16 |
| F-PE-4 payroll per country | Not planned in phases 0 to 3; how it fits is in phase 3, section 17 |

**Non-functional requirements**

| PRD area | Where it is designed |
|---|---|
| Correctness | Phase 0: 4.4, 16 |
| Performance | Section 13 of every phase |
| Reliability | Sections 12 and 15 of every phase |
| Security | Section 14 of every phase |
| Privacy | Phase 0: 14; `EXPLORATION.md` E8; phase 3: 7, 14 |
| Deployment | Section 15 of every phase; hosted in phase 3 |
| Languages | Phase 1: 4.1 (`foundation.label`), 15 |
| Auditability | Section 7 of every phase |
| Upgrades | Phase 0: 11, 15; packs in phase 1: 4.3 |
| Openness | The repository's licence and notice |

## 4. Alignment with the architecture

| Architecture commitment | Detailed design | Status |
|---|---|---|
| One gate for every write | Phase 0: 5 (pipeline); every later module and connector writes through commands | Aligned |
| The command line is first class | Phase 0: 5, 11. Version 1 has no screen; the till of phase 2 only calls commands | Aligned |
| Structure: group, business, organisation units, locations, dimensions | Phase 0: 4.1, 4.2, 8; phase 2: 8; phase 3: 4.1, 8 | Aligned |
| Approvals come from people, outside the model | Phase 0: 8; phase 1: 5, 9.7 | Aligned |
| Six layers, the general at the top of the table; the core knows no trade | Phase 0: 4.1, 4.2, 16; phase 1: 2, 4.3; phase 3: 2, 4.2 | Aligned |
| Rules judge, calculations compute | Phase 0: 5, 9.6; phase 3: 4.2, 9.7 | Aligned |
| Six kinds of kernel record | Phase 0: 4.1 | Aligned, and extended with holds and a party on entry lines |
| Append-only, reversal instead of edit | Phase 0: 4.4, 9.3 | Aligned |
| Five rule layers, stricter wins | Phase 0: 4.2, 5; phase 1: 4.3 | Aligned |
| Rules are evaluated by fixed code, never a model | Phase 0: 5 | Aligned; decided: our own evaluator with a CEL-style subset |
| Access at two levels (gate, row-level security) | Phase 0: 8 | Extended to three: field visibility is also enforced in the database |
| Data dictionary, custom fields, promotion | Phase 0: 4.2, 5 | Aligned |
| Packs are data only | Phase 1: 4.3; phase 3: 5 (linter, signatures) | Aligned |
| Reporting model, no free SQL | Phase 1: 5, 9.4 | Aligned |
| The agent uses `tql` and tools from one registry | Phase 1: 5, 6 | Aligned |
| Outbox feed, connectors outside | Phase 0: 6; phase 2: 5, 6 | Aligned |
| The database enforces invariants | Phase 0: 4.4 | Aligned; eight kernel functions (the eighth, `add_record`, was added when M1 was planned) |
| Single box now, hosted later | Section 15 of each phase; phase 3 | Aligned |
| Verification is a release condition | Section 16 of each phase; simulator first in phase 0 | Aligned |
| Stores: PostgreSQL | `README.md` 2.1 | Aligned; Redis added for the hosted service only; MongoDB not used, with reasons |

## 5. Points found and fixed in the second pass

| No. | Point | Fix |
|---|---|---|
| 1 | F-CU-4 (campaigns, loyalty) appeared in no phase | Stated as not planned, with F-SA-7 and F-ST-7 |
| 2 | Phase 3's exit test said more than the PRD's | PRD and `README.md` now include "a business runs on the hosted service" |
| 3 | Holds were designed in the kernel but listed in no later phase | Phase 2 lists the commands that use them (channel orders) |
| 4 | Phase 0 said "five" kernel functions after two were added | Corrected to seven |
| 5 | Two diagrams used `in` and `out` as group ids | Renamed, to avoid reserved words |
| 6 | Who may reverse an event was not stated | Added to phase 0, section 8 |
| 7 | Moving personal data out of the hash chain was not explained in the audit section | Added to phase 0, section 7 |
| 8 | The architecture listed detailed documents by topic that do not exist under those names | Its section 19 now maps each topic to a phase document |
| 9 | The PRD's phase-0 row omitted rules and approvals | Added |
| 10 | F-CO-1 asks for import and export of every record type; the importer covered master records only | Phase 1 now states that documents import as command files through `tql apply` |
| 11 | Effort totals in `README.md` did not equal the sums of the work packages | Corrected |
| 12 | Receivables per customer and leave per employee had no home in the kernel | Entry lines and balances carry an optional party (the sub-ledger) |
| 13 | Three needs found by exploring were missing from the PRD | Added F-CM-6 (state token), F-HI-3 (erasure), F-ST-8 (holds) |
| 14 | Phase 0's entity-relationship and class diagrams did not yet show holds, the party on balances or the state token | Added to both diagrams |
| 15 | A hold could expire without leaving a record | Expiry is a job that voids the hold as a service actor, so it is an event |
| 16 | The architecture's kernel table and diagram did not show boundary accounts as a kind, pending entries or the party on a line | Updated, with the full list of kernel functions |
| 17 | The design documents were dated a day ahead of the clock | Corrected to 23 November 2026 |
| 18 | One state diagram used the same state name in two groups, which a renderer may merge | Split into two diagrams |

## 6. What this review cannot prove

| Limit | What will prove it |
|---|---|
| Diagrams were checked by rules, not rendered | The first render on the repository host |
| Effort estimates are unmeasured | The end of phase 0 |
| Performance budgets are targets | The simulator's profiles in P0-12 and P1-13 |
| Tax, e-invoice and erasure rules are stated from general knowledge | Review by an accountant, and legal review of erasure and retention, before any shop relies on them |
| How the agent's sandbox authenticates to Ledger | Agreement with the TensorQuay Agent team before P1-11 |
| How an approval tap in chat reaches Ledger without passing through a model | Agreement with the TensorQuay Agent team before P1-12 |
| Phases 2 and 3 have no numbered requirements in the PRD yet | The PRD gains them when the founder confirms each phase |
| The design has not met a real shop | Phase 1's pilot |

## 7. Decisions

The decisions are kept in one place: `../PRD.md`, section 13 (D1 to D15). Decided by the founder on 24 November 2026:
no web application in version 1 (D12); the structure of group, business, units, locations and dimensions (D13); the
architect designs the phases and the dependencies between layers (D14); Ledger can run as a hosted service with
isolated tenants (D15).

**Still open**

1. The first three modules (Stock; Sales and invoices; Customers) follow from the niche: confirm.
2. No offline till (assumed).
3. Our own kernel (assumed), not an existing open model.
4. The product name, after a trademark check.

## 8. Revision after the founder's answers (23 November 2026)

The founder answered the open decisions and asked three things: whether Ledger supports many tenants, business units
and projects; whether accounts can be federated; and whether a web interface is needed at all. Each was explored
(`EXPLORATION.md`, E17 to E19) and then designed. The second pass was run again on the result.

| Change | PRD | Architecture | Design |
|---|---|---|---|
| Organisation units and dimensions on every document and entry line; grants and rules by unit | F-OR-1 to F-OR-3 | Sections 5 and 8 | Phase 0: 4.1, 4.2, 5, 8, 9.5, 10.6 (P0-13); reports in phase 1: 4.1 |
| Access scoped by dimension, for example a project lead | F-OR-4 | Section 8 | Phase 2: 4.1, 8 (P2-12) |
| Groups of businesses; one person in several businesses | F-OR-5, F-ID-4 | Sections 8 and 15 | Phase 3: 4.1, 4.2, 8, 9.6 (P3-10) |
| Single sign-on through the business's own identity provider | F-ID-3 | Section 8 | Phase 2: 4.1, 5, 9.6, 14 (P2-12) |
| Our own rule evaluator | Decision D9 | Sections 7 and 17 | Phase 0: 5, 14, 16 (P0-14) |
| No web application in version 1; reports and records as pages | F-RP-8; scope table | Sections 2, 12, 15, 17 | Phase 1: 5, 6 (P1-12) |
| Approval by a person outside the model, by a button in chat | F-AG-6 | Section 12 | Phase 0: 8; phase 1: 5, 9.7, 10.7 |
| The three things that hold on either path of the agent (own identity, credential outside the sandbox, no approving), agreed by the founder | F-AG-6 to F-AG-8; F-AG-1 names `tql` as the first path | Section 12 | Phase 1: 6, 14, 16 |
| The counter till moves from phase 1 to phase 2 | F-SA-8 | Section 17 | Phase 2: 5, 10.8, 13 (P2-11) |
| Effort for the four phases: 59, 88, 60 and 52 working days became 67, 84, 72 and 56 | | | `README.md`, section 3 |

Three more points were found and fixed while revising. Rows of the phase-2 role table had been placed outside the
table. The architecture's kernel diagram did not show organisation units. And a command held for approval was not in
the event feed, so nothing could have told the approver: holding a command now appends an `approval.request` event.

## 9. Generality review (24 November 2026)

The founder asked whether the design is shaped too much by the shop, what happens when another industry or an HR
customer comes (leave, payroll), and where logic lands that depends on other data, such as a leave entitlement that
follows the employee's grade and join date. The design was tested against three businesses with no goods on a shelf
(`EXPLORATION.md`, E20) and the answer was written down as layers and a mechanism (E21).

| Finding | Fix | Where |
|---|---|---|
| The kernel spoke of stock accounts and needed a new account kind for leave | Accounts are money, quantity or boundary; a leave balance is a quantity account | Phase 0: 4.1; phase 3: 4.2 |
| Items were described by size and colour | An item is anything counted or sold; attributes come from a trade pack | Phase 0: 4.1; PRD F-MD-5 |
| Party roles were a fixed list | Roles are data; packs add them | Phase 0: 4.1; PRD F-MD-5 |
| Tax rates lived in the Sales module | Dated rate tables in the foundation | Phase 0: 4.2; phase 1: 4.1; PRD F-RU-6 |
| No general place for a value computed from other data | Calculations with declared inputs, a derivation for every result, and a stated policy for later changes | Phase 0: 4.1, 4.2, 5, 9.6; PRD F-RU-7, F-RU-8 |
| The simulator was the shop simulator | A business simulator that runs worlds; a world with no goods runs from phase 0 | `VERIFICATION.md`, section 4; phase 0: 16 |
| Shared services were planned as part of the shop phase | Marked as shared; a second track can start when they exist | Phase 1: 2; `README.md`, section 3 |
| The Staff module shared its name with the Staff role, and depended on phase 2 without reason | Renamed People; it needs only the shared services and can be pulled forward | Phase 3: 2, 4.2 |
| The layers were implied, not stated | Six layers, with what each may know | `ARCHITECTURE.md`, section 4 |
| People and payroll had no numbered requirements | F-PE-1 to F-PE-4 | PRD, section 7.12 |

The second pass was run again on the result; its figures are in section 2. The foundation's effort rose by one
work package (P0-15), from 67 to 71 working days.

**Not solved by this review.** The goods-free world is only designed, not run; it is the first real test that the
core knows no trade. Payroll is shown to fit but is not designed in detail. Manufacturing and bookings on a calendar
do not fit yet and would be later modules.

## 10. Revision of 24 November 2026: the hosting model and the dependencies

The founder asked whether Ledger can be a hosted service with isolated tenants, deployable in the cloud later, and
asked the architect to design the dependencies between the layers.

| Change | Where |
|---|---|
| The hosting model: one code base; a shared database with forced row-level isolation by default, a database of its own for a business that needs it; movable between them | `EXPLORATION.md`, E10; `DEPENDENCIES.md`, section 9; phase 3: 3, 4.1 (cells) |
| The order, set by the founder afterwards: one business in one database now; the hosted database design later. The foundation keeps five seams and a check that they stay true | Phase 0: 4, 16; `DEPENDENCIES.md`, section 9; case EXT-001; PRD F-OR-9, D16 |
| Isolation between businesses is built and tested with the hosted service | Phase 3: 3, 8, 14; cases ACC-008, BYP-004; PRD F-OR-7 |
| The dependency rules for code, tables, packs and run time; the core in three rings and three schemas | `DEPENDENCIES.md`; phase 0: 4; cases DEP-001 to DEP-004 |
| Domain modules do not depend on each other; what each requires at install | `DEPENDENCIES.md`, section 5 |

One earlier choice was reversed: the first draft placed every hosted business in a database of its own. For a
service whose customers are small businesses, a shared database with proven isolation is the right default.

**Not solved by this revision.** The isolation is designed, not built: cases ACC-008 and BYP-004 are its proof and
come with the hosted service in M11. Restoring one tenant out of a shared database is described but will be slower
than restoring a database of its own.

