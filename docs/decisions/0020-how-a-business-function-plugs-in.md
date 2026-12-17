# 0020. How a business function plugs in: modules, building blocks, packs and country adapters

| | |
|---|---|
| Date | 17 December 2026 |
| Status | Proposed, 17 December 2026, at the founder's direction of that day |
| Concerns | `../ARCHITECTURE.md` sections 4, 9, 10 and 13; `../design/DEPENDENCIES.md`; decision 0018 (modules plug into the gate); decision 0008 (expressions); `../PRD.md` F-PE-1 to F-PE-7; `../design/DEV-PLAN.md` (M9, M12) |

## Context

The founder, 17 December 2026: the Ledger is a core, with HR, ERP, CRM and other business functions plugged in on top.
HR alone holds many parts: a person's profile, leave, attendance, rosters and shifts, payroll, and filings to
government systems such as IRAS in Singapore, "but we are not limited to Singapore". Each business works its own way,
and a user does not write code. He asked how a function extends the core, part by part.

Decision 0018 gives the seam: a domain module is a crate, `ledger-mod-<name>`, that implements the gate's `Module`
trait, never uses another module, and works with the others only through the kernel, events and the reporting model.
This record says what is built where, so that each new function and each new country is an addition, not a change.

## Decision

1. **Five kinds of extension, by who writes them and how often.**

   | Kind | Holds | Written by | Example |
   |---|---|---|---|
   | Foundation building block | A general piece many modules need, in the core | Us, once | Calendars and working days; clock times and durations |
   | Module | A business function's commands, records, jobs and reports | Us or a contributor, once, for every business | People, Leave, Payroll, Stock, Sales, Customers |
   | Pack | Data: a module's domain pack, a country pack, a trade pack | Anyone, a contributor included (a text file); installed by the business | The People starter; Singapore; fashion retail |
   | Country adapter | A government's file format and channel, for one filing | Us or a contributor, once per format | Singapore's IR8A for the Auto-Inclusion Scheme |
   | The business's own set-up | Its fields, rules, rate tables, roles, reports | The business, through its agent, approved by the owner | "Two extra days of leave after three years" |

   Nothing is written in code for one customer.

2. **Functions are split into modules a business can install one by one.** A function becomes its own module when a
   business would want one part without the other. Money is not a module: accounts, entries, balances and reports
   are the core, and every module writes into the same books.

   | Family | Modules | In |
   |---|---|---|
   | ERP | Stock; Sales and invoices; Purchases; Accounts | M8, M10 |
   | CRM | Customers | M8 |
   | HR | People: profile, employment, leave, hours | M9 (version 1) |
   | HR | Time: shift types, rosters, clock records, attendance | M12 |
   | HR | Payroll: pay runs, payslips, contributions | M12 |

   Modules of one family share no code. Payroll reads hours through the reporting model (a measure Time registers)
   and leave through balances. An employee is a party with the employee role, so every HR module finds them in the
   kernel.

3. **What a module may contribute, and what it may not.**
   - May: commands and reads in its own permission group; its own schema (`mod_<name>`); job kinds and feed consumers;
     import kinds; report subjects and measures; pack sections for its own data; a domain pack with its document
     types, numbering, roles, fields and field classes, rate tables, calculations and rules. Its commands reach
     people and agents through `tql`, MCP and the generated reference (decision 0019) with nothing more to do.
   - May not: change the kernel or the expression language, read another module's tables, write outside the gate, or
     hold anything specific to one country or one trade.

4. **A building block enters the core only when two modules need it, and the expression language grows only by
   such blocks.** The language stays bounded: it compares, looks up, adds up and rounds, ends in a fixed number of
   steps, and explains itself (decision 0008). A user never uploads code. A policy it cannot express is handled by the
   agent with a person's approval; when many businesses need it, the missing piece becomes a block for everyone.

   | Building block | Needed by | When |
   |---|---|---|
   | Calendars: weekly patterns, public holidays, a business's own closures, one per unit if needed; "is a working day", "working days between", "add working days" | Leave, due dates, delivery dates, attendance | M9 |
   | Clock times and durations: a time-of-day field type; minutes between; the part of a window inside a span; day of week; totals over a period | Attendance, breaks, overtime, rosters | M12 |
   | New kinds of master record (a business's own list, such as vehicles or projects) | Any function that needs a list of its own | After version 1, when a user needs it |

5. **Countries are packs and adapters, never code in a module.** A module asks for "the contribution rate on the
   date"; the country pack answers.
   - **The country pack (data):** statutory rates and bands with their dates, public holidays, required fields,
     minimums as rules a business may tighten but never loosen, document templates, and the field mapping of each
     filing. A country pack has one section per module, loaded only when that module is installed (decision 0018).
   - **Country adapters (code, one per government format and channel):** each turns the Ledger's records into one
     filing. For Singapore, payroll needs the IR8A and its appendices for IRAS's Auto-Inclusion Scheme and the
     monthly CPF contribution file; sales already needs the GST return and InvoiceNow. Malaysia's are EPF, SOCSO, EIS
     and the monthly tax deduction. An adapter is a connector (`../ARCHITECTURE.md` section 13) with its own actor
     and permissions.
   - **A new country is a pack and its adapters,** with no change to any module. Singapore comes first, Malaysia with
     M11, others when a user asks.

6. **Filings: a file first, sending later, and always a person's approval.** An adapter first makes the file, which
   the business uploads on the government's site, signed in as itself. Sending through a government's API comes
   later: it needs the Ledger registered with that government as a software provider and the business's own
   authorisation (in Singapore, through Corppass). That is an account and an agreement, so the founder decides each
   one. Every filing is a document in the Ledger, holding what was sent, the answer, and who approved it. A filing is
   approved by a person before it is made.

7. **Payroll is calculations and entries, not a new engine.** Gross pay, contributions and deductions are calculations
   over the country pack's rate tables, run per employee in a pay run. The pay run is a document: drafted, approved by
   a person, then posted as entries (the cost of salaries; what is owed to the government and to each employee), with
   a payslip per employee. Every figure explains itself as any calculation does. No business relies on a country's
   payroll before a payroll professional has reviewed that pack (F-PE-4).

8. **Personal data stays in field classes.** Salary, identity numbers and bank accounts are fields of classes that only
   named roles read, and every read of them is logged (M3, task 7). An agent reads them only if its person may.

## Consequences

- The development plan (`../design/DEV-PLAN.md`, refinement of 17 December 2026) puts calendars in M9 and adds M12,
  People in depth: clock times, the Time module, the Payroll module with the Singapore payroll pack, and the first two
  filing adapters as files.
- Each module ships with a starter pack, so a business starts from a working set-up and changes it by asking its
  agent.
- The PRD gains F-PE-5 to F-PE-7.
- Adding a function stays a new crate and a line in `ledgerd`; adding a country stays a pack and its adapters.
- Modules, packs and country adapters may come from outside contributors (the founder's direction, 17 December 2026),
  under the same rules as ours: test first, a verification report, its breaks caught, one door through the gate, and a
  maintainer's review against this decision. `../../CONTRIBUTING.md` says what is open and how to propose an
  extension; a module is proposed before it is built, and modules open to contributors once the module plug-in point
  (decision 0018, M8 task T2c) is merged. Every commit is signed off under the Developer Certificate of Origin.

## What was considered and not chosen

- **One HR module holding everything:** a business would install payroll to keep leave, and every change would touch
  all of HR.
- **Modules that call each other:** the order of installs would matter, and no module could be proven alone (DEP-003).
- **User code inside the Ledger** (scripts or plug-ins a business uploads): answers would stop being bounded,
  repeatable and explainable, which is what lets an agent write policies safely.
- **Country rules inside modules** ("if Singapore"): every new country would edit every module.
- **Sending filings without a person's approval:** a filing is a legal act of the business.
