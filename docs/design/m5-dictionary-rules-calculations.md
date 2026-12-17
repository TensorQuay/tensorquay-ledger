# M5 Dictionary, rules, calculations: detailed design and task plan

| | |
|---|---|
| Milestone | M5 Dictionary, rules, calculations (`DEV-PLAN.md`, section 4): work packages P0-14 (the evaluator), P0-08 (the dictionary), P0-09 (rules), P0-15 (calculations) |
| Builds on | M4 (`m4-gate-tql.md`, `../../verification/M4/SUMMARY.md`) |
| Re-read for this design | `../PRD.md` (F-DD, F-RU, F-MD-4, F-HI-3, F-CM-5, F-OR-2), `../ARCHITECTURE.md` (decision 7), `EXPLORATION.md` (E6), `phase-0-foundation.md` (sections 4.2, 5, 9.6, 10.3), `DEPENDENCIES.md`, `test-cases/phase-0-foundation.md` (sections 2.2, 5.1, 7) |
| Decision record | `../decisions/0008-expressions-dictionary-calculations.md` (written with this design) |
| Estimate | 5 of the lead's days (`../../verification/M1/RE-ESTIMATE.md`): the largest milestone of phase 0 |
| Status | Design, written before the first test of M5 (1 December 2026) |

## 1. What M5 is for

M4 left a gate that judges commands by one kind of rule: a threshold on an amount or a quantity. M5 makes the rest
of what a business decides into data, changed by commands, with a date:

- **The evaluator** (P0-14). A small expression language, a subset of a known one (`EXPLORATION.md`, E6), on our own
  code: a parser, a type check against declared facts when an expression is saved, an interpreter with exact
  numbers and no floating point, and a renderer that says the expression back in words. Its crate does no input or
  output, so the same expression gives the same value on every run.
- **The dictionary** (P0-08). Every field of a party, an item, a document and a document line is defined: its type,
  whether it is required, its default, its allowed values, its class, who may set it. A business adds, renames and
  retires its own fields by commands; the gate checks them as it checks core fields.
- **Rules** (P0-09). Conditions written as expressions, in layers (module, country, trade, business), at a unit, with
  dates. The strictest effect wins. A refusal names the rule, its layer, a sentence, and the facts that would satisfy
  it. A new effect, the follow-up: a command that runs after the first one, once, as its own command.
- **Calculations** (P0-15). Rate tables with dated rows; named, versioned formulas with declared inputs; for each
  computed value, a derivation that records what it was computed from; and a stated policy for when an input changes
  later: adjust, keep or flag. `tql explain` shows where a value came from.

**Exit test.** Through `tql` and the real service:
- a custom field is added, checked, renamed and retired by commands (DIC-001, 002, 005 to 010);
- the reference set of expressions evaluates as stated, exactly, and every random valid expression ends (EXP-001,
  003, 006);
- a rule changes on a date, a lower layer cannot loosen a higher one, and a refusal explains itself (RUL-002, 004,
  006, 009);
- in the goods-free world, a leave entitlement is credited by a calculation, a later promotion adjusts only the
  difference, and `tql explain` shows the chain (CAL-003, 004, 014);
- the field cells of the can-and-cannot table hold (ACC-005, the hidden cost field; ACC-011, "fields only").
Every earlier case still passes.

**Checkpoint for the founder.** A hand-check sheet (`verification/M5/HAND-CHECK.md`), rehearsed as written: add a
custom field and see it checked; a rule shown back in words; a rule that changes on a date; a leave entitlement
explained, then adjusted after a promotion.

## 2. Requirements this milestone serves

| Requirement (PRD) | What M5 builds | Cases |
|---|---|---|
| F-DD-1 The data dictionary | Field definitions for core and custom fields; the gate checks type, required, default, allowed values and who may set each | DIC-005 to 008 |
| F-DD-2 Custom fields without code | `field.add`, `field.rename`, `field.retire` on parties, items, documents and lines; old values readable under the new name | DIC-001 to 003, 009 to 011 |
| F-HI-3 Erasure | A custom field marked personal is kept out of the event, as the core personal fields are | DIC-004 |
| F-MD-4 Sensitive changes can need approval | A rule over a field's class (for example a bank account) | RUL-012 |
| F-CM-5 A refusal names the rule and the facts | Each refusing rule named, the stricter layer first, with the facts that would satisfy it | RUL-006, 009 |
| F-RU-1 Five layers | Module, country, trade and business rules beside the invariants in code | RUL-003, 004 |
| F-RU-2 Condition and effect | Expression conditions; refuse, approval, warn, and the follow-up | RUL-001, 014 |
| F-RU-3 A fixed engine | The evaluator: no loops, no input or output, size and step limits; a rule that cannot be evaluated never allows | RUL-010, 011; EXP-004, 006 |
| F-RU-4 Dates | Rules valid from and to a date, judged at the command's date | RUL-002, 007, 008 |
| F-RU-5 Stricter wins | All rules that apply are judged; refuse over approval over warn; a unit's rule only tightens | RUL-003 to 005 |
| F-RU-6 Rate tables | Dated rows that never overlap; a lookup by date | CAL-001, 009 |
| F-RU-7 Calculations | Named, versioned formulas with declared inputs | CAL-002, 003, 010, 013 |
| F-RU-8 Where a value came from; a policy for change | Derivations; `calculation.recheck` with adjust, keep and flag; `tql explain` | CAL-003 to 008, 011, 012, 014, 015 |
| F-OR-2 Grants and rules by unit | Expression rules at a unit and below | RUL-005 |
| F-AC fields (from M3) | Field classes on custom fields; a field a role may not see is not in the reply; "fields only" | ACC-005, ACC-011 |

## 3. In and out

| In M5 | Not in M5, and where it comes |
|---|---|
| The evaluator: the grammar, parser, type check, interpreter, words, limits | A library in its place: only if the subset outgrows it (`EXPLORATION.md`, E6) |
| Field definitions for the four record types; custom fields added, renamed, retired | Custom record types (a new kind of document): with packs, M7 |
| Rules of the expression kind beside M4's threshold kind, in four layers | Rules shipped by packs: M7 brings the packs; M5 seeds module rules as fixtures (section 13) |
| Rate tables, calculations, derivations, recheck, explain | The People module's leave commands: M9. M5 proves calculations on the goods-free world's own entries |
| The follow-up effect | Notifications of a held command or a follow-up: phase 1 |
| Test services that end with their test (the tool fix M4 left) | |

**Cases moved into M5 by earlier designs:** ACC-005 (a hidden field) and ACC-011's "fields only" cell, both from M3
(`m3-access-structure.md`, section 3), because they need field definitions.

## 4. Architecture: modules and their dependencies

### 4.1 Crates

One new crate, `ledger-expr`, the evaluator. `DEPENDENCIES.md` (section 4) already gives it its place: ring 1C, and
it may depend on nothing in the workspace. It has no input, no output and no database, so it can be proven alone,
and a library could later stand in for it behind the same interface.

```mermaid
flowchart TB
  TQL["tql: explain is a read like any other"] --> API["ledger-api: the contract"]
  D["ledgerd: HTTP, job worker, the follow-up runner"] --> G
  subgraph G["ledger-gate (ring 2)"]
    P["pipeline: custom fields checked, rules judged"] --> H["handlers: field.*, rule.set, ratetable.*, raterow.set, calculation.*"]
  end
  G --> CTL
  subgraph CTL["ledger-control (ring 1C)"]
    DI["dictionary: definitions, checking a record's fields"]
    RU["rules: which apply, judged with the evaluator"]
    CA["calculator: rate lookups, calculations, derivations, recheck"]
  end
  CTL --> X["ledger-expr (ring 1C): parse, check, evaluate, words"]
  CTL --> K["ledger-kernel (rings 1A, 1B)"]
  G --> K
  G --> API
  CTL --> API
```

| Crate | What M5 adds |
|---|---|
| `ledger-expr` (new) | The grammar, the parser, the type check against a schema of facts, the interpreter with exact numbers, the words, the limits. No dependency in the workspace; outside it, none beyond the standard library unless section 13 settles otherwise |
| `ledger-control` | `dictionary` (load definitions, check a record's custom values), `rules` (find the rules that apply, build their facts, judge them with the evaluator), `calculator` (look up rate rows by date, run a calculation, record its derivation, find what a change affects) |
| `ledger-gate` | The handlers of the new commands; in the pipeline, the custom values are checked with the other inputs, and expression rules are judged beside thresholds |
| `ledgerd` | The follow-up runner in the job worker |
| `tql` | Nothing new in code: `explain` and the new commands come from the registry. A table view for `explain`, if the generic record view does not read well |
| `ledger-sim` | The goods-free world gains its calculations in the answer key, worked out independently, so CAL-003 to CAL-015 have something to disagree with |

The graph check (DEP-001) gains one crate and one edge: `ledger-control` to `ledger-expr`. The check reads the edges it
allows from `DEPENDENCIES.md`, section 4, which already names both, so the check needs no change.

### 4.2 The evaluator's interface

Four steps, each a pure function. A rule or a calculation is parsed and checked once, when it is saved; the checked
tree is what is stored beside the text, and what runs.

| Step | Takes | Gives | Fails with |
|---|---|---|---|
| `parse` | The text and the limits | A tree | The position and what was expected; over the size limit (EXP-004) |
| `check` | The tree and the schema: each fact's name and type, the fields of a line, the rate tables it may read and their columns | A typed tree, and the facts and tables it reads | The position and the clash (EXP-002, 008); an unknown fact, with the list of those it may use (EXP-014) |
| `evaluate` | The typed tree, the facts, the rate rows it may read (already chosen by date), the limits | A value | An evaluation error: no row for a key (EXP-012), division by zero (EXP-013), a number out of range (EXP-015), over the step limit (EXP-004) |
| `words` | The typed tree | A sentence | Never fails |

`evaluate` reads nothing it is not given. The rows of a rate table are chosen by date before it runs, by the caller,
so the evaluator never sees a clock or a database. The same tree, facts and rows give the same value on every run
and on every machine (RUL-010, CAL-002).

**The types.** Boolean; whole number; decimal with a scale; money with a currency (its scale is the currency's);
text; date; a list of one type; the lines of a command, each a set of named fields; a rate row, a set of named
values. Money of two currencies never meet: adding, comparing or choosing between them is a type error when saved
(EXP-008). A plain number beside money takes the money's currency, so `amount > 500.00` reads as an owner writes it.

**The grammar, in short.** A subset of CEL's syntax: literals (numbers, decimals, text in double quotes, `true`,
`false`, lists), fact names with `.` for fields, `!`, `&&`, `||`, comparisons, `+ - * /`, `in`, the choice
`a ? b : c`, and calls of a fixed set of functions: `date("2027-01-01")`, `years_between`, `days_between`,
`lookup(table, keys...)`, and over lines `lines.sum(l, l.amount)`, `lines.count()`, `lines.min(l, ...)`,
`lines.max(l, ...)`. Each of these parses as CEL; none needs a loop the expression controls, so every expression ends
(EXP-006). The full grammar is in section 6.1.

**Exact numbers.** No `f32` or `f64` in the crate, checked by a guard test that reads its source (EXP-003). How the
decimal is held is section 13's second question.

### 4.3 Where each piece lives

| Piece | Code | Database |
|---|---|---|
| Field definitions | `ledger-control::dictionary` | `foundation.field_def` (ring 1A, as `DEPENDENCIES.md` places it) |
| Custom values | Checked by the gate; written by the kernel functions | A `custom` object on `kernel.party_version`, `kernel.item_version`, `kernel.document`, `kernel.document_line`; personal values apart (section 5) |
| Rules of the expression kind | `ledger-control::rules`, judging with `ledger-expr` | `control.rule` (M4's table: `kind = 'expression'` already allowed), the checked tree beside the text |
| Rate tables and rows | `ledger-control::calculator` | `control.rate_table`, `control.rate_row` |
| Calculations and derivations | `ledger-control::calculator` | `control.calculation`, `control.derivation` and the index of what each read |
| Follow-ups | `ledgerd`'s job worker | Found from the events of the effect, run with a key made from the first event |

## 5. Data design

### 5.1 Entity relationships

```mermaid
erDiagram
  FIELD_DEF ||--o{ FIELD_NAME : "was called"
  FIELD_DEF ||--o{ PARTY_VERSION : "a value in custom"
  FIELD_DEF ||--o{ ITEM_VERSION : "a value in custom"
  FIELD_DEF ||--o{ DOCUMENT : "a value in custom"
  FIELD_DEF ||--o{ DOCUMENT_LINE : "a value in custom"
  RULE }o--o| ORG_UNIT : "applies at and below"
  RULE ||--o{ FOLLOW_UP : "its effect, once per cause"
  RATE_TABLE ||--o{ RATE_ROW : "dated rows"
  CALCULATION }o--o{ RATE_TABLE : "declared input"
  CALCULATION }o--o{ FIELD_DEF : "declared input"
  CALCULATION ||--o{ DERIVATION : "each value it gave"
  DERIVATION ||--o{ DERIVATION_READ : "what it read"
  DERIVATION_READ }o--o| RATE_ROW : "a row"
  DERIVATION_READ }o--o| PARTY_VERSION : "a record version"
  DERIVATION }o--|| EVENT : "posted by"
  DERIVATION }o--o| DERIVATION : "adjusts"
  CALCULATION ||--o{ TASK : "flag"
```

Every table carries `business_id` first in its key, as in M1 to M4. Every row names the event that created it, and
the event that retired or closed it, if any; nothing is deleted.

### 5.2 Tables, keys and constraints

| Table | Ring | Key | Columns and constraints |
|---|---|---|---|
| `foundation.field_def` | 1A | `(business_id, id)` | `slot` (the stable key of its values: `f1`, `f2`, ... per business, never reused); `record_type` (party, item, document, line); `applies_to` (a party role or a document type, or all); `name` (unique among the live fields of a record type); `data_type` (text, whole, decimal with a scale, money with a currency, date, yes-no, choice); `required`; `default_value`; `allowed_values`; `field_class` (public, internal, personal, cost); `editable_by` (role codes; empty is anyone who may change the record); `origin` (core, pack, business); `status` (active, retired); `version`. A core field cannot be retired or retyped (DIC-003): a check, and the command refuses it first |
| `foundation.field_name` | 1A | `(business_id, field_id, name)` | Each name a field has had, with the event that ended it. A command using an old name is pointed to the new one (DIC-009) |
| `custom` on `kernel.party_version`, `kernel.item_version`, `kernel.document`, `kernel.document_line` (task 4 keeps them in their own append-only tables, `kernel.record_custom` and `kernel.line_custom`: see "Task 4 in detail") | 1B | | A JSON object from slot to value. Not null, empty by default. The kernel function refuses a slot that is not a live field of that record type (a guard below the gate; the gate refuses first, with words) |
| `custom_personal` on `kernel.party_version` | 1B | | The values of personal fields, apart, so they are never in an event, are read only through `kernel.party_version_seen` with the personal class, and are blanked by `redact_party` with the name and phone (DIC-004, F-HI-3). Personal custom fields are for parties only in M5 |
| `control.rule` (M4) | 1C | unchanged | `kind = 'expression'`: `condition` holds the text, the checked tree, the facts it reads and the tables it looks up. `effect` gains `follow-up`, with `follow_up` (a command and its inputs, in the rule's words). Rules of the module, country and trade layers are written only by the installer at set-up (section 13) |
| `control.follow_up` | 1C | `(business_id, id)` | Written in the same transaction as the command whose rule asked for it: the rule, the cause event, the command, its inputs, the key `follow:<cause event>:<rule>`, and the event that ran it. The job runs each once (RUL-014) |
| `control.rate_table` | 1C | `(business_id, code)` | `name`; `key_columns` and `value_columns`, each a name and a type; `origin` |
| `control.rate_row` | 1C | `(business_id, id)` | `table_code`, `keys`, `values`, `valid_from`, `valid_to` (open while null), `origin`, `created_event_id`, `closed_event_id`. Two live rows of one table with the same keys never cover the same day (CAL-009): checked by `control.set_rate_row` under a lock on the table's row, and again by a constraint trigger, so no path writes an overlap |
| `control.calculation` | 1C | `(business_id, code, version)` | The text and checked tree; `inputs` (declared fields and tables; the check refuses a formula that reads anything else, CAL-010); the output's type; `on_input_change` (adjust, keep, flag); `valid_from`, `valid_to`; `origin`; `status`. A new version takes over from its `valid_from` (CAL-013) |
| `control.derivation` | 1C | `(business_id, id)` | The calculation and version, the subject (a record), the date it was computed as of, the value, the event and entry line that posted it, and for an adjustment the derivation it adjusts and the event that caused it |
| `control.derivation_read` | 1C | `(business_id, derivation_id, source)` | Each record version and rate row the derivation read. Indexed by source, so a change finds every value that read it (section 6) |
| `control.task` | 1C | `(business_id, id)` | A flag for a person: the derivation, the change, a sentence; closed by a command, with its event (CAL-006) |

### 5.3 Custom values, their names and their classes

- **Values are kept by slot, not by name.** `season` is stored as `f3`. Renaming it to `collection` changes one row of
  `field_def` and adds one to `field_name`; no stored value is touched, and history keeps its meaning (DIC-002).
- **The gate speaks names, the store speaks slots.** A command's inputs and a reply use names; the gate turns them
  into slots on the way in and back on the way out, from the cached definitions.
- **A retired field** keeps its values readable; a command that sets it is refused, naming it as retired (DIC-002).
- **Classes reach custom values as they reach core fields.** A read gives only the values whose class the reader
  holds (ACC-005, the hidden `cost_note`). The filter is a database function used by the views the service reads,
  as M3 did for the personal columns, so a fault in the gate cannot show a hidden value.
- **Who may set a field** (`editable_by`) is checked with the other inputs, after permission to run the command:
  a role outside the list is refused, exit 5, naming the field (DIC-008). This is ACC-011's "fields only" cell.

### 5.4 Changing a rate

`raterow.set` with a date: the open row of those keys is closed the day before, and the new row opens on that date.
Old dates still find the old row (CAL-001). A row that would overlap a closed row is refused (CAL-009). Nothing is
ever rewritten except `valid_to` and `closed_event_id`, once, as a version's `superseded_by_event_id` is in M2.

## 6. Service layer

### 6.1 The grammar

```
expr     = choice
choice   = or [ "?" choice ":" choice ]
or       = and { "||" and }
and      = not { "&&" not }
not      = [ "!" ] compare
compare  = sum [ ( "==" | "!=" | "<" | "<=" | ">" | ">=" | "in" ) sum ]
sum      = product { ( "+" | "-" ) product }
product  = unary { ( "*" | "/" ) unary }
unary    = [ "-" ] member
member   = primary { "." name [ "(" [ args ] ")" ] }
primary  = number | text | "true" | "false" | list | name [ "(" [ args ] ")" ] | "(" expr ")"
list     = "[" [ args ] "]"
args     = expr { "," expr }
```

- **Names** are the facts of the schema, and `l` (or any one name) as the variable of a function over lines.
- **Functions**, a fixed set: `date(text)`; `years_between(from, to)` (full years); `days_between(from, to)`;
  `lookup(table, key, ...)` (a row; its values by name); `round(x, scale)` (half-even); `min(a, b)`, `max(a, b)`;
  over lines `lines.sum(l, e)`, `lines.count()`, `lines.count(l, cond)`, `lines.min(l, e)`, `lines.max(l, e)`,
  `lines.all(l, cond)`, `lines.any(l, cond)`. Over a set of changed fields, `changed.any(f, cond)`. Nothing else.
- **What it cannot do:** loop by its own count, call itself, define a function, read anything but its facts and the
  rows it is given, or write. Every expression ends: the work of each node is bounded by the facts it is given.
- **Limits:** at most 2,000 characters and 200 nodes when saved; at most 100,000 steps when evaluated (a step is one
  node, or one line visited by a function over lines). Over either, refused (EXP-004).
- **Words.** Each node has its sentence: `amount > 500.00` is "the amount is over SGD 500.00";
  `lines.count() >= 3` is "three lines or more". A rule reads as its condition and its effect, for example "a
  journal at Bugis whose amount is over SGD 100.00 needs approval" (EXP-005, RUL-006).

### 6.2 Exact numbers

- A decimal is a 128-bit whole number and a scale from 0 to 18: `12.50` is 1250 at scale 2. Money is a decimal at
  its currency's scale, with the currency in its type.
- `+`, `-` and comparison bring both sides to the larger scale. `*` adds the scales, then must fit within 18, or
  it rounds half-even to 18. `/` gives scale 18, rounded half-even, so `1 / 3` is the same 18 digits on every run
  (EXP-016); a calculation rounds its result to its output's declared scale.
- Any result outside the 128-bit range is an error, never a wrapped value (EXP-015). Division by zero is an error
  (EXP-013).
- Numbers come from the database as text (`numeric`, or minor units as whole numbers) and are parsed exactly; they
  never pass through a float on the way in or out. `0.1 + 0.2 == 0.3` holds (EXP-003).

### 6.3 The pipeline, with M5's steps

M4's order (`m4-gate-tql.md`, section 6.1) is kept. M5 adds to two steps:

- **Step 3, validate.** Custom values are checked against the definitions with the core inputs: known names (an
  old name is pointed to the new one, DIC-009; a retired field is named as retired), types (DIC-007), required
  fields (DIC-005), allowed values and defaults (DIC-006), each line of a document on its own, naming the line
  (DIC-010). Then `editable_by`, after permission to run the command is known: a role outside it is refused, exit 5,
  naming the field (DIC-008). All of this is before the transaction.
- **Step 8, facts and rules.** The database gives every live rule that applies to the command (both kinds), and
  judges the thresholds as in M4. The gate judges the expression rules with the evaluator, on the facts of the plan
  (section 6.4) and the rate rows they look up, chosen by the command's date. The two lists of verdicts become one,
  and the strictest effect wins (section 6.5).

### 6.4 The facts of a command

Each handler declares the facts its plan gives; the registry shows them in `tql describe`, and they are the schema a
rule is checked against when it is saved. A rule is saved for a command or a group; it may read only the facts every
command it applies to gives.

| Commands | Facts |
|---|---|
| Every command | `command`, `date` (its effective date), `unit` (where it lands; its path for "at and below"), `actor.kind`, `actor.roles` |
| Money and quantity commands (journals, documents with lines) | `amount` per currency (positive lines), `quantity`, `lines` (each: `account`, `item`, `quantity`, `amount`, its dimensions and custom values) |
| Changes to a record (`party.update`, `item.update`) | `record` (its fields and custom values after the change), `changed` (each changed field: `name`, `class`, `old`, `new`) |

RUL-012's rule then reads `changed.any(f, f.class == "bank")`. A field class `bank` (payment details) joins public,
internal, personal and cost (section 13).

### 6.5 Judging, and a refusal that explains itself

- **All rules that apply are judged; the strictest effect wins:** refuse, then approval, then warn (RUL-003). The
  layers, from the strictest: module, country, trade, business (F-RU-1). A rule of a lower layer cannot loosen a
  higher one, because no rule allows: each can only refuse, hold or warn (RUL-004). A rule at a unit applies there
  and below, so it can only tighten what the business allows (RUL-005).
- **A rule that cannot be evaluated never allows.** Its error (no row for a key, division by zero, a number out of
  range, over the step limit) refuses the command, exit 2, naming the rule and the error (RUL-011).
- **A refusal names every rule that refused, the stricter layer first** (RUL-009). For each: its code, its layer, its
  sentence, and the values of the facts it read for this command. Where the rule is one comparison (or several joined
  by `&&`), it also says what would satisfy it: "the amount would have to be at most SGD 500.00" (RUL-006).
- **Dates.** A rule applies when the command's date is within its `valid_from` and `valid_to` (RUL-002, 007, 008).
- **The verdict is a pure function** of the rules, the facts and the rows: the same every time (RUL-010).
- **A follow-up** is written as a `control.follow_up` row in the command's own transaction; the job runs it after
  the commit, as its own command by the job actor with its key, so it runs once even after a crash (RUL-014).

### 6.6 The calculator

**Two kinds of field, for the calculator.** A field's value either *takes effect on a date* (a grade from 1 July) or
is *a fact about the record* (a join date, a birth date). `field_def` says which (`time`: `effective` or `fact`). The
calculator reads an effective field from the version in force on the date it computes as of, and a fact field from
the latest version. So a promotion from 1 July changes nothing before 1 July, and a corrected join date corrects
every year it touches (CAL-015).

**Running** (`calculation.post`, CAL-003): choose the calculation's version in force on the date; read its declared
inputs for the record (fields as above; rate rows on the date, by the keys the expression asks for); evaluate; round
to the output's scale. The value is posted as an entry between the accounts the command names, and a derivation is
recorded with every version and row it read.

**A calculation over a period.** An entitlement for a year declares its period (`year`). When an effective input
changes inside the period, the value is computed for each part of the period with the input of that part, in
proportion to its days: P-MEI's 2027 is 15 days for January to June and 17 for July to December, so 15 × 181/365 +
17 × 184/365 = 16.0 at scale 1, and the adjustment is 1.0 day (CAL-004).

**Recheck** (`calculation.recheck`, also run by the job after any command that changes an input):
1. Find the derivations that read a version now superseded, or a row now closed, through `derivation_read`.
2. For each value (a first derivation and its adjustments), compute it again as of its date with what is known now.
3. By its calculation's policy: **adjust** posts the difference between the new value and the value posted so far,
   as a new entry and derivation that name the change as their cause (CAL-004, 015); nothing if the difference is
   zero, so a second recheck writes nothing (CAL-011), and two inputs changed by one command give one adjustment
   (CAL-012). **keep** writes nothing about the past (CAL-005). **flag** opens one task (CAL-006).
4. `--dry-run` shows the differences and writes nothing (CAL-007).

**Explain** (`calculation.explain`, `tql explain`): for a value, its calculation and version, the formula in words
and as text, each input and its value, the rate row; for a balance, the chain of derivations with their causes
(CAL-008, 013, 014).

### 6.7 Caching

| Cache | Key | Kept fresh by |
|---|---|---|
| Field definitions, by record type | The business | A **dictionary epoch**, bumped by every `field.*` command, read with the access epoch in the request's one query |
| Checked rule trees | The rule's id (a rule never changes; a new version is a new row) | Nothing to refresh: rows are immutable once written |
| Calculations | Code and version (immutable) | As rules |
| Rate rows | Not cached | Read in the command's transaction by date and keys: a handful of rows |

### 6.8 Transactions and failures

- One transaction per command, as before: a custom value, a rule, a derivation and a follow-up row commit with the
  command or not at all.
- A recheck run by the job is a command of its own, with the key `recheck:<cause event>`; a crash in the middle
  leaves nothing half-written, and the job runs it again.
- Evaluation errors are refusals (exit 2), never server errors: a rule or a calculation that cannot be evaluated is
  data that needs fixing, and the reply says which.

## 7. Sequences

### 7.1 A rule saved, then a command it refuses

```mermaid
sequenceDiagram
  participant O as Owner (tql)
  participant G as Gate
  participant X as ledger-expr
  participant DB as Database
  O->>G: rule set journal.big --condition "amount > 500.00" --effect refuse
  G->>X: parse, then check against the facts of group:journal
  X-->>G: the typed tree, the facts it reads, its words
  G->>DB: control.rule row (text, tree, reads), with its event
  G-->>O: done, "a journal whose amount is over SGD 500.00 is refused"
  Note over O,DB: later
  O->>G: journal post (SGD 600.00)
  G->>DB: the rules that apply (both kinds), thresholds judged
  G->>X: evaluate journal.big on the plan's facts
  X-->>G: true
  G-->>O: exit 2: journal.big (business), its sentence, amount = SGD 600.00, "would have to be at most SGD 500.00"
```

### 7.2 A custom field, from added to retired

```mermaid
sequenceDiagram
  participant M as Manager (tql)
  participant G as Gate
  participant DB as Database
  M->>G: field add season --on item --type choice --values SS26,AW26 --default SS26
  G->>DB: field_def (slot f3), field_name, dictionary epoch + 1, event
  M->>G: item add ... --season XX99
  G-->>M: exit 4: season takes SS26 or AW26
  M->>G: item add ... (no season)
  G->>DB: item_version.custom = {"f3": "SS26"}
  M->>G: field rename season collection
  G->>DB: field_def.name, field_name (season ended), epoch + 1
  M->>G: item update ... --season AW26
  G-->>M: exit 4: season is now called collection
  M->>G: field retire collection
  G->>DB: status retired, epoch + 1
  M->>G: item get ...
  G-->>M: collection: SS26 (kept, retired)
```

### 7.3 A value computed, then an input changes

```mermaid
sequenceDiagram
  participant O as Owner (tql)
  participant G as Gate
  participant C as Calculator
  participant DB as Database
  participant J as Job worker
  O->>G: calculation post leave.entitlement --for P-MEI --as-of 2027-01-01 --to LEAVE-ANNUAL
  G->>C: run version in force on 2027-01-01
  C->>DB: P-MEI's grade (in force then), join date (as known now), leave.days row for G2
  C-->>G: 15.0, and what it read
  G->>DB: entry +15 days, derivation, derivation_read rows, event
  Note over O,DB: later
  O->>G: party update P-MEI --grade G3 --effective-at 2027-07-01
  G->>DB: party_version 2, event
  J->>DB: derivations that read P-MEI's version 1
  J->>G: calculation recheck (key recheck:<the update's event>)
  G->>C: 2027 again: G2 for 181 days, G3 for 184 days
  C-->>G: 16.0
  G->>DB: entry +1.0 day, derivation adjusting the first, caused by the update
```

### 7.4 A follow-up

```mermaid
sequenceDiagram
  participant M as Manager (tql)
  participant G as Gate
  participant DB as Database
  participant J as Job worker
  M->>G: party update ... (a bank field)
  G->>DB: the change, its event, and control.follow_up (rule, cause, command, key)
  G-->>M: done, with "a follow-up will run: <its words>"
  J->>DB: follow-ups not yet run
  J->>G: the command, as the job actor, key follow:<cause>:<rule>
  G->>DB: its own event, naming the first as its cause, follow_up.done_event_id
```

## 8. States

### 8.1 A field definition

```mermaid
stateDiagram-v2
  [*] --> Active : field.add
  Active --> Active : field.rename (the slot and its values stay)
  Active --> Retired : field.retire (values kept, readable, no new value taken)
  Retired --> Active : field.restore
  note right of Active : a core field stays Active, it cannot be retired or retyped
```

### 8.2 A rate row

```mermaid
stateDiagram-v2
  [*] --> Open : raterow.set (from a date, no end)
  Open --> Closed : raterow.set of the same keys from a later date (valid_to = the day before)
  [*] --> Closed : raterow.set with both dates
  note right of Closed : never reopened, never moved, a correction is a new row for the days it covers
```

### 8.3 A calculation

```mermaid
stateDiagram-v2
  [*] --> InForce : calculation.define (version 1, from a date)
  InForce --> Followed : calculation.define (version n + 1, from a later date)
  Followed --> Followed : still used for dates before its successor
  InForce --> Retired : calculation.retire
  note right of Followed : values already posted keep naming the version that made them (CAL-013)
```

### 8.4 A follow-up and a task

```mermaid
stateDiagram-v2
  state FollowUp {
    [*] --> Waiting : written with the command that caused it
    Waiting --> Done : the job runs it, its own event
    Waiting --> Refused : the gate refuses it, a task for a person
  }
  state Task {
    [*] --> TaskOpen : flag, or a refused follow-up
    TaskOpen --> TaskClosed : task.close, with a note
  }
```

A refused follow-up is not retried by itself: a rule asked for something the state no longer allows, and a person
decides what to do.

## 9. `tql`

Nothing in `tql` is written for one command: every command below comes from the registry, as in M4.

| Command | Kind | What it does |
|---|---|---|
| `field add`, `field rename`, `field retire`, `field restore`, `field list` | Commands; a read | The dictionary |
| `rule set --condition "<expression>"` | Command | M4's `rule set` gains the expression kind; the reply shows the rule in words |
| `rule check --condition "<expression>" --applies-to <command or group>` | A read | Parses and checks an expression against the facts of what it would apply to, and says it in words, without saving. For an agent drafting a rule for a person (`EXPLORATION.md`, E6) |
| `ratetable define`, `raterow set`, `raterow list` | Commands; a read | Rate tables |
| `calculation define`, `calculation retire`, `calculation post`, `calculation recheck` | Commands | Calculations; `recheck --dry-run` is the preview of CAL-007 |
| `explain <account or entry>` | A read | `calculation.explain`, under the short name the founder will type |
| `task list`, `task close` | A read; a command | Flags for a person |

Custom fields are inputs like any other: `item add ... --season SS26`. `tql describe item add` lists the business's
custom fields with the core ones, because the registry's description of a command now includes the dictionary's
definitions for its record type. A field added a second ago is in the next `describe`. The registry's version
changes with the dictionary epoch, so `tql`'s cache of the registry is refreshed by the version it already checks.

A refusal by an expression rule, as a table:

```
refused: journal.big (business)
  a journal whose amount is over SGD 500.00 is refused
  this journal: amount = SGD 600.00
  it would have to be: amount at most SGD 500.00
```

## 10. Design principles, applied

| Principle (the founder, 30 November 2026) | Where |
|---|---|
| Detailed design before code | This document, merged before task 1's tests |
| Modular, decoupled | The evaluator is its own crate with no dependency; the dictionary, rules and calculator are three modules of ring 1C that know nothing of HTTP or `tql`; the kernel stores custom values without knowing what they mean |
| Open for extension, closed for change | A new fact is declared by a handler; a new function of the language is one entry in the evaluator's table and its words; a new field, rule, rate or calculation is data, written by a command. The pipeline is not edited for any of them |
| The service layer: API and cache | Sections 6.3 to 6.7 |
| A hand-check sheet per milestone | `verification/M5/HAND-CHECK.md`, rehearsed as written |

## 11. Fixtures

As `test-cases/phase-0-foundation.md`, section 2, with what M5 needs:

- **The shop world:** the custom fields `season` on items (choice SS26, AW26, default SS26), `cost_note` on items
  (class cost: ACC-005), `warranty_months` on items (whole number: DIC-001), and a bank field on parties
  (`bank_account`, class bank: RUL-012). The rule `journal.limit` of RUL-001 and RUL-002 as an expression,
  `amount > 500.00`, with the dated change to 300.00 from 1 December.
- **The goods-free world:** the custom fields `grade` on parties (choice G1 to G3, takes effect on a date) and
  `joined` (date, a fact about the record). The rate table `leave.days` (`G2` 14, `G3` 16 from 1 January 2026). The
  calculation `leave.entitlement`, period a year, policy adjust:
  `min(lookup("leave.days", record.grade).days + years_between(record.joined, period.start), 18)`. And
  `sample.keep` and `sample.flag`, the same formula with the other two policies.
- **The simulator** writes these through `tql` at set-up, and its day 1 credits leave with `calculation post`
  instead of a journal with the number written in. Its answer key keeps its own formula (`leave_days` in
  `ledger-sim`, written in M2 and sharing no code with the calculator), so the two can disagree.
- **A module rule for RUL-004**, written by the installer at set-up (section 13): `journal.lines`, refusing a journal
  of more than 100 lines (`lines.count() > 100`). The business sets `journal.many-lines`, which only warns over 50.
  A journal of 120 lines is refused (exit 2): a rule can refuse, hold or warn, never allow, so no lower layer can
  loosen a higher one, and the refusal names the module rule first.

## 12. Verification and the task plan

Each task: tests first and their failing run kept; the code; the passing run; deliberate breaks with their script;
the whole check; a report; one pull request, rebase-merged. A task's detail is written into this document before its
tests, and what was built differently is recorded after it ("As built"), as in M4.

| Task | Builds | Cases | Proof, end to end |
|---|---|---|---|
| T0 Design | This document; decision 0008; the catalogue's note (the moved cases, the class `bank`, `calculation.post`, `rule check`, `task.*`) | | Merged before any test |
| T1 Test services that end with their test | Every end-to-end test starts `ledgerd` in its own process group and stops it when the test ends, even on a panic; a reaper at the start of `scripts/check` stops any left by a killed run | A test that kills a test run part way and finds no `ledgerd serve` of it left; the whole suite, unchanged | The break runs of M4, run again, leave nothing behind |
| T1b Crypto agility (decision 0009, added 3 Dec 2026) | A `hash_alg` column beside every stored digest (events, credentials); a new migration switches new digests to SHA-512 (old rows keep `sha256`, old migrations untouched); the chain verifier reads each row's algorithm; the label is hashed with the row; new credentials digest with SHA-512, old ones keep working until rotated | A chain that switches from SHA-256 to SHA-512 verifies end to end; a forged `hash_alg` or a tampered row after the switch is caught; an old credential still signs in, a new one is stored as SHA-512 | The break runs of M2's history and M3's credentials, again across the switch; both worlds' answer keys with mixed algorithms |
| T1c Breaks that still test (added 4 Dec 2026, found by T1 and T1b) | `scripts/check-break-anchors` also checks that a break on a migration names the definition in force: no later migration replaces the function the break's text is in. M2 task 1's seven breaks on `0004_parties.sql` are re-pointed to the definitions in force (`add_record` 0011, `add_version` 0005, `append_event` 0023). M1's break "a preview needs a key": the redundant default in `serve.rs` is removed and the break retired, or kept with a test that reaches it | A BLD case: a break on a function replaced later is named by the anchor check; the re-run of M2 task 1's breaks catches every one | M2 task 1's breaks run again: 12 caught, 0 missed; M1's service breaks: none missed |
| T2 The evaluator: language | `ledger-expr`: the grammar, the parser with positions, the tree, the words, the size limit; a guard that no `f32` or `f64` appears in the crate | EXP-004 (size), 005, 007; parse errors with their position | Unit tests; the crate graph check (DEP-001) with the new crate |
| T3 The evaluator: types and values | The type check against a schema; the decimal; the interpreter with the step limit; the functions | EXP-001 (the reference set), 002, 003, 004 (steps), 006, 008 to 016; RUL-010 and CAL-002 at unit level | Property tests: thousands of random valid expressions each end; the same tree, facts and rows give the same value a thousand times; nothing uses floating point |
| T4 The dictionary: fields and values | `field_def` with slots, `field_name`, `custom` on the four record types, `field.add/rename/retire/restore/list`, the gate's names-to-slots, the dictionary epoch and its cache | DIC-001, 002, 003, 005, 006, 007, 009, 010, 011 | Through `tql`: a field added, a record with it, renamed, retired, restored; `tql describe` shows it at once |
| T5 The dictionary: classes and who may set | `custom_personal` and its view and redaction; the class filter for reads; `editable_by`; the class `bank` | DIC-004, 008; ACC-005; ACC-011 ("fields only") | Through `tql`, each signed-in role of the can-and-cannot table |
| T6 Rules of the expression kind | `rule.set` with a condition, `rule check`, the facts each handler declares, the gate's judge beside the thresholds, the four layers, the installer's rules, the refusal that explains itself | RUL-001 to 013 | Through `tql`: a rule changing on a date; a module rule a business rule cannot loosen; the words of a refusal |
| T7 Follow-ups | The `follow-up` effect, `control.follow_up`, the job running each once, a refused follow-up opening a task | RUL-014 | The service stopped between the command and its follow-up: the follow-up runs once after the restart |
| T8 Rate tables and calculations | `ratetable.define`, `raterow.set` with no overlap, `calculation.define` with declared inputs and a period, the field's time kind, `calculation.post`, derivations and what they read | CAL-001, 003, 009, 010, 013 | Through `tql`: P-MEI's 2027 entitlement credited as 15 days, its derivation naming the calculation, version, record version and row |
| T9 Recheck and explain | `calculation.recheck` (adjust, keep, flag; `--dry-run`), the job after a change to an input, `task.list/close`, `calculation.explain` and `tql explain` | CAL-004 to 008, 011, 012, 014, 015 | Through `tql`: the promotion adjusts by 1.0 day; the corrected join date adds one; a second recheck writes nothing; `explain` shows the chain |
| T10 The worlds | The simulator's set-up gains the fields, the expression rules and the calculations; the goods-free world credits leave with `calculation post`; both worlds run end to end against their answer keys | SIM-* of both worlds, again; CAL-003 against the answer key's own formula | Both worlds, every day end, through `tql` and the real service |
| T11 Exit | Summary; the hand-check sheet, rehearsed as written; the pace and what it says for M6 | The exit test of section 1 | The exit test |

**Task 1 in detail** (written before its tests, 1 December 2026):

- **The fault.** Each end-to-end test stops its `ledgerd` in `Drop`, which runs when a test ends or panics, but not
  when the test process is killed: a break run's `timeout`, a person's Ctrl+C on `cargo test`. The service is then
  left running with no parent, holding a port and database connections. On 30 November, 52 of them were found.
- **The fix: the service stops when its input closes, if asked to.** A new setting, `LEDGER_STOP_WITH_STDIN=1`: the
  service also stops, as it does on SIGTERM, when its standard input reaches its end. Each test starts the service
  with this setting and a pipe to its input that only the test holds. When the test process ends in any way, a
  SIGKILL included, the system closes the pipe, and the service stops by itself. No signal, no timer, no `unsafe`
  code (the workspace forbids it), nothing for the test to remember.
- **Only when asked.** Without the setting, the input is ignored as before: a service manager gives a service an
  empty input, and it must keep running. Any value other than `1` is refused at start (exit 78), as the other
  settings are.
- **One way to start a test service.** The five end-to-end files that start the service the same way share one
  helper (`crates/ledgerd/tests/support/mod.rs`); `serve.rs` and `crash.rs`, which start it in their own ways, gain
  the setting and the pipe.
- **A reaper for what is already left.** `scripts/stop-test-services` stops the test services that a run before this
  task left behind. They have the setting in their environment, run this repository's `target/debug/ledgerd`, and
  have no parent left (their parent is process 1). `scripts/check` runs it first. A service started by a person, or
  by a test still running, is never touched.
- **Tests first:**
  - In `serve.rs`, a service with the setting stops when the test closes its input, and says so.
  - Without the setting, an empty input changes nothing.
  - A wrong value is refused with exit 78.
  - In `scripts/tests/tools_test.sh`, the reaper stops an orphan that has the mark, and leaves alone one without the
    mark and one whose parent is alive.
- **Proof end to end:** a test run killed with SIGKILL part way through leaves no service behind (a script in
  `verification/M5`, its log kept).

**Correction to task 1** (7 December 2026, written before its test; built with M7's task 6b):

- **What was found.** The shared helper stops its service when a test lets go of it (`Drop`). `serve.rs` starts the
  service in its own way and stops it only in `stop()`, at a test's end: a test that fails before its end lets go of a
  running service. With the setting that service stops by itself, as its input closes. One test starts a service
  without the setting, on purpose (`without_the_setting_a_closed_input_changes_nothing`): when it fails early, its
  service stays, and the reaper does not know it, as it has no mark.
- **Seen:** after a break run of M1's task 6 ("health does not reach the database" makes that test fail early), one
  `ledgerd serve` with no parent.
- **The fix.** `serve.rs`'s `Service` stops its service when it is let go: killed, and waited for. After `stop()`
  there is nothing left to do. `crash.rs` starts every service with the setting and needs nothing.
- **Test first:** `a_service_whose_test_ends_early_is_stopped`: a service without the setting, let go without
  `stop()`; its process is gone.
- **Break:** the harness lets go of its service without stopping it.

**Task 1b in detail** (written before its tests, 4 December 2026; decision 0009):

- **Every digest the ledger makes, and what happens to each:**

  | Digest | Where it is made | Kept where | This task |
  |---|---|---|---|
  | The event chain: `hash`, `prev_hash` | `kernel.append_event` (SQL) | `kernel.event`, for ever | Switches to SHA-512, labelled per row |
  | A credential's secret: `secret_digest` | `foundation.credential` writes; the sign-in function | `foundation.credential` | New credentials SHA-512; old ones keep working until rotated |
  | A command's inputs: `inputs_digest` | the gate's `digest` (SQL: `sha256` of the inputs' canonical `jsonb` text, 64 hexadecimal digits) | `kernel.event`, a lookup aid for a repeated request, not in the chain; and `control.pending_command`, a held command (M4, task 5) | Switches with the row's label, on both tables; a repeat is compared by the stored row's algorithm |
  | A preview's token | the gate (`token::digest`: 16 bytes of SHA-256 over the request's JSON, inside the token) | carried by the caller for minutes; never stored | The token names its algorithm; one without a name is refused as a stale preview |
  | The gate's sign-in cache key | the gate (`authenticate`) | memory only | Switches; nothing to label |
  | `state.hash`: the last event's hash and every balance | the gate (`state_hash`) | never stored; the case runner compares two within one run ("the record is unchanged") | Switches; nothing to label (added 4 December, found while writing the tests) |
  | `tql apply`'s file mark (8 bytes of SHA-256) | `tql` | inside the idempotency keys of the file's lines | **Not switched.** It names a file; it does not protect one. Changing it would make a file applied again run again. Decision 0009 lists it as an identifier |

- **One migration, `0023_hash_alg.sql`. The old migrations are not touched.**
  - `kernel.event.hash_alg`: the algorithm of every digest the row holds, its hash and its inputs digest. It is
    `sha256` or `sha512` and never empty. The rows already there get `sha256`, which is what they are. Their bytes
    are not changed (a case checks this).
  - `inputs_digest`: its check accepts 64 hexadecimal characters for `sha256` and 128 for `sha512`, matching the
    row's label.
  - `control.pending_command.hash_alg`, the label of a held command's inputs digest. A command held before the
    switch and approved after it is recorded by a new event with a new digest, so nothing compares across the two.
  - `foundation.credential.hash_alg`, the same two values (one name for the label everywhere, as decision 0009
    says). The length check on the digest becomes 32 bytes for `sha256` and 64 for `sha512`.
  - `kernel.append_event` is replaced. It writes `sha512`, and the label is part of the hashed text
    (`...|alg:sha512`). A row cannot then be relabelled without breaking its hash. Rows before the switch are hashed
    as they always were.
  - `kernel.verify_chain` is replaced. It hashes each row by its own label: `sha256` rows with the old text, and
    `sha512` rows with the new text and the label. A `sha256` row after a `sha512` row is a fault ("event N goes back
    to an older algorithm"), so there is no way back down.
  - **Credentials:**
    - A new credential is stored as SHA-512, labelled `sha512`.
    - The sign-in function compares by the row's label.
    - An old credential keeps signing in until it is rotated.
    - Nothing re-hashes a secret, because the ledger never keeps one.
- **The gate:**
  - The inputs digest is SHA-512.
  - A repeated request is compared with its stored event by that event's own algorithm, so a request first made
    before the switch is still recognised after it.
  - The preview token's body gains `"a": "sha512"`.
  - The sign-in cache key is SHA-512.
- **Corrected 4 December 2026, while writing the tests:** the first version of the table above took the stored inputs
  digest for the token's digest, and missed `control.pending_command`. Both are fixed above.
- **Cases (added to the catalogue):**
  - **EVT-019:** a chain of `sha256` rows, then `sha512` rows, verifies end to end, and the latest hash is a SHA-512.
  - **EVT-020:** the owner relabels one `sha512` row as `sha256`, and verify fails at that row. The owner then puts a
    `sha256` row after a `sha512` row, and verify fails, naming the step back.
  - **EVT-021:** the migration changes no byte of the hashes and digests already there, and labels each `sha256`.
  - **ACC-025:**
    - a credential made before the switch still signs in;
    - one made after it is stored as 64 bytes, labelled `sha512`, and signs in;
    - a wrong secret fails for both, and is logged as before (ACC-022).
  - **GAT-027:** a command first sent before the switch, sent again with the same key and inputs after it, gets the
    first answer. The same key with other inputs is refused, as in EVT-003 (exit 6).
  - **GAT-028:** a preview token without an algorithm is refused as a stale preview (exit 6, as in GAT-011), and a new one
    carries `sha512`.
- **Breaks that the tests must catch:**
  - the label not hashed;
  - the verifier using one algorithm for every row;
  - a step back to `sha256` allowed;
  - `append_event` still writing `sha256`;
  - the sign-in comparing every credential by SHA-512, or every one by SHA-256;
  - a repeated request compared by the new algorithm only;
  - a token without its algorithm accepted;
  - the migration rewriting an old hash.
- **Proof end to end:** the shop world's first 14 days, run on M4's schema and then migrated, followed by its last 14
  days:
  - `tql audit verify` passes over all 28 days;
  - the answer key still holds;
  - a credential from day 1 and one made on day 20 both sign in through `tql`.
- **As built (4 December 2026; verification/M5/T1b-crypto-agility.md):**
  - The feed names each event's `hash_alg`.
  - The event's label has no default, so every insert must name it. The credential's label defaults to `sha256`,
    held by its length check.
  - The event's hash length is not tied to its label by a constraint: the verifier guards the chain.
  - `crates/ledger-kernel/build.rs` rebuilds the kernel when a migration changes.
- **Not in this task (decision 0009, later phases):** TLS with hybrid key exchange, signatures, password hashing with
  Argon2id. The ledger has no passwords today: credentials are random secrets, which SHA-512 covers.

**Task 1c in detail** (written before its tests, 4 December 2026):

- **The fault.**
  - A break on a migration changes the text of a function as that migration defined it.
  - When a later migration replaces the function (`create or replace function` of the same name), the database runs
    the later definition, so the break changes nothing that runs and no test can fail.
  - BLD-012 checks only that the break's text is found.
  - The M2 task 1 re-run found seven such breaks.
- **The fix in `scripts/check-break-anchors`.** For a break whose file is a migration (`NNNN_name.sql`):
  - It finds the function its line is in: the nearest `create [or replace] function <schema.name>(` above it, before
    the end of that function's body.
  - If any later migration in the same folder defines that name again, the break is named:
    "'<description>': <name> in <file> is replaced by <later file>".
  - A line outside any function (a table, a check, a grant) is left as it is.
- **Then every break the check names is re-pointed** to the definition in force, where its text is found once there.
  The script that holds it is run again, and every re-pointed break must be caught.
- **M1's break "a preview needs a key":** the default in `serve.rs` is redundant since M2 task 4, so it is removed and
  the break retired. Nothing is kept that no test can reach.
- **Tests first (`scripts/tests/tools_test.sh`, BLD-013):**
  - a break on a function that a later migration replaces is named, with both files;
  - a break on the latest definition is accepted;
  - a break on a line outside any function is accepted;
  - the repository as it is: every break on a migration names a definition in force.

**Task 2 in detail** (written before its tests, 5 December 2026):

- **The crate `ledger-expr`.**
  - Ring 1C, with no dependency in the workspace and none outside it but the standard library.
  - Nothing depends on it yet; `ledger-control` will in task 6. DEP-001 reads the allowed edges from `DEPENDENCIES.md`,
    which already names this crate.
- **What task 2 builds (the language only; types, values and evaluation are task 3):**
  - `parse(text, &Limits) -> Result<Expr, ParseError>`: the grammar of section 6.1, into a tree whose every node
    keeps its span (the byte offsets of its text).
  - A number is kept exactly as written: its digits and its scale (`12.50` is 1250 at scale 2). Task 3 adds the
    arithmetic.
  - `ParseError` holds the position as a line and a column (counted in characters, from 1), what was expected, and
    what was found. Its text reads "line 1, column 9: expected a value after `+`, found the end".
  - `Limits`: at most 2,000 characters and 200 nodes, refused at parse time (EXP-004); the 100,000 steps are
    task 3's.
  - `Display` for a tree prints it back as text that parses to the same tree. The property test leans on this.
  - `words(&Expr) -> String`: a sentence for each node, from the tree alone, for example `amount > 500.00` reads "the
    amount is over 500.00". Task 3 adds what only types know, such as the currency.
- **Tests first (unit tests in the crate, all level 0):**
  - **EXP-007, order of operations:** `2 + 3 * 4` parses as `2 + (3 * 4)`, and `(2 + 3) * 4` as written. The same for
    `||` under `&&`, `!` over a comparison, `-` over a member, and `?:` lowest of all.
  - **EXP-004, the size limits:** 2,000 characters accepted and 2,001 refused; 200 nodes accepted and 201 refused,
    each with the limit in the message.
  - **EXP-005, the words:** a reference set of expressions, one of each kind of node, with their sentences.
  - **Parse errors with their position:** an empty text; a lone operator; an unclosed bracket and an unclosed text; an
    unknown character; input left after a whole expression; two lines, with the error on the second.
  - **The whole grammar:** text escapes (`\"` and `\\`), lists, calls, member calls over lines, `in`, and the choice.
  - **A property test:**
    - a thousand random valid trees print and parse back to the same tree;
    - a thousand random strings, each up to the size limit, never panic the parser, and any error names a position
      inside the text.
  - **A guard:** no `f32` or `f64` in the crate's source (EXP-003's guard, in place before any arithmetic exists).
- **Breaks that the tests must catch:**
  - `*` parsed at the level of `+`;
  - `&&` at the level of `||`;
  - `!` binding only its name;
  - a column off by one;
  - the character limit off by one;
  - a list's items not counted as nodes;
  - a comparison's words reversed;
  - the escape `\"` taken as the end of the text;
  - input left after an expression accepted;
  - the float guard blind to `f64`.

**Task 3 in detail** (written before its tests, 5 December 2026):

- **What task 3 builds:** the types, the exact numbers and evaluation, all in `ledger-expr`, still with no dependency.
  Four new modules: `decimal`, `date`, `check` (the types, the schema, the typed tree) and `eval` (values and the
  interpreter). `lib.rs` keeps the parser and re-exports the rest.
- **The decimal (`Decimal`, section 6.2):**
  - A signed 128-bit whole number of units and a scale from 0 to 18. Its size is at most `i128::MAX` units either
    way, so negation never overflows.
  - It is made from text exactly (`Decimal::parse("1234.50")`, a sign allowed). The gate and the calculator will
    read the database's numbers this way.
  - `+` and `-` bring both sides to the larger scale. `*` adds the scales, and over 18 rounds half-even to 18. `/`
    gives scale 18, rounded half-even.
  - `*` and `/` work through a 256-bit intermediate of our own, so a result that fits is never lost to an
    intermediate overflow.
  - Every result outside the range is an error, never a wrapped value (EXP-015). Division by zero is an error
    (EXP-013).
  - Comparison and equality are by value: `1.0 == 1.00`. A value keeps its scale when printed: `0.1 + 0.2` prints
    `0.3`, and `10 / 4` prints `2.500000000000000000`.
  - `round(x, n)` is half-even, to `n` places from 0 to 18.
- **The date (`Date`):**
  - A day of the proleptic Gregorian calendar from 0001-01-01 to 9999-12-31, read and printed as `YYYY-MM-DD`, and
    nothing else.
  - `days_between(a, b)` is `b - a` in days. `years_between(a, b)` is the full years from `a` to `b`, by anniversary:
    15 March 2025 to 1 January 2027 is 1 (EXP-011).
  - A date of 29 February reaches its anniversary on 1 March in a common year.
  - A `b` before `a` gives the negative of the other way round.
- **The types.** Boolean; number; money with a currency; text; date; a list of one type; a record (named fields of
  their types); and a list of records (the lines of a command, the changed fields).
  - **One number type.** A whole number is a number at scale 0. Section 4.2 listed "whole number" apart, but nothing
    needs it as a type: where only a whole number fits (the places of `round`), the check asks for a whole number
    written in the expression.
  - **Money** is a decimal with a currency: its code and its places (`SGD`, 2). Two currencies never meet: `+`, `-`,
    comparing, `in`, a choice's two sides, `min` and `max` of SGD and USD are refused when saved (EXP-008).
  - **A number written in the expression takes the currency of the money beside it** (`amount > 500.00`), and its
    places: `0` beside SGD is SGD 0.00. It must fit them: `500.001` beside SGD is refused. A number fact beside money
    is refused, because only the schema can say what it means.
  - **`*` and `/` with money:** money times a number is money. Money divided by a number is money. Money divided by
    money of its currency is a number. Money times money is refused, and so is a number divided by money.
  - **Text** is compared exactly, byte for byte, with `==`, `!=` and `in` only (EXP-009). **Dates** compare in order.
    **Booleans** take `!`, `&&`, `||`, `==`, `!=`. **Lists and records** are not compared.
- **The schema (`Schema`)** is what the check reads:
  - each fact's name and type;
  - each rate table's name, its keys in order with their types, and its values by name with their types.
- **The check:** `check(text, &Schema, &Limits) -> Result<Checked, CheckError>`. It parses and checks, and the error
  names the line and column of the node at fault.
  - **An unknown fact** is refused with the list of the facts it may use (EXP-014); an unknown field, with the fields
    of that record; an unknown rate table, with the tables.
  - **The functions are the fixed set of section 6.1,** each with its count and types of arguments. Any other name
    with brackets is refused.
  - **The variable** of a function over a list of records must be a bare name that is not also a fact.
  - **Folded when saved:** `date("…")` with written text is checked and folded to a date when saved, so a bad date is
    refused at its position.
  - **An empty list `[]`** may stand only to the right of `in`, where it takes its type from the left.
- **`Checked`, the typed tree,** is what runs. It cannot be made except by the check, so an unchecked tree never runs.
  It gives:
  - its type;
  - the facts it reads, as paths (`amount`, `actor.kind`, and `lines.amount` for `l.amount` over `lines`);
  - the rate tables it reads;
  - its words with what only types know: `amount > 500.00` reads "the amount is over SGD 500.00".
- **Evaluation:** `Checked::evaluate(&Facts, &Rows, &Limits) -> Result<Value, EvalError>`.
  - **Facts** are values by name.
  - **Rows** are, for each rate table, the rows the caller has already chosen by date: each with its keys and its
    values.
  - **A value** is a boolean, a number, money, text, a date, a list, a record or a list of records.
  - **Steps (EXP-004):** each node evaluated is one step, and so is each record a function over a list visits and
    each item `in` compares. Over the limit, the evaluation stops with an error.
  - **Short-circuits:** `&&` and `||` stop at the first side that decides, and a choice runs only the side it
    chooses.
  - **The errors, each with the position of its node:**
    - no row for a key (EXP-012), or two rows for one key;
    - division by zero (EXP-013);
    - a number out of range (EXP-015);
    - over the step limit;
    - the smallest or largest over no records (EXP-010);
    - text that is not a date;
    - a fact not given, or not of its schema's type: the caller's fault, still an error and never a value.
  - **Over no records:** a sum is zero (in the money's currency), a count is 0, `all` is true and `any` is false.
- **What evaluation never does (RUL-010, CAL-002):**
  - reads a clock, a file, the network, the environment or a random number;
  - iterates a hash map.
  - A guard reads the crate's source for `std::fs`, `std::io`, `std::net`, `std::env`, `std::time`,
    `std::process`, `std::thread`, `HashMap` and `HashSet`. It has a self-test on a sample, as the float guard
    has.
- **Tests first (all level 0, in the crate):**
  - **EXP-001, the reference set:** a file of expressions, each with its value as printed, evaluated over one fixed
    set of facts and rows. It holds at least one of each operator, each function and each type, written as an owner
    would read them.
  - **EXP-002, EXP-008, EXP-014:** refused when saved, each with its line and column and the words of the clash.
  - **EXP-003:** `0.1 + 0.2 == 0.3` is true, and `0.1 + 0.2` is `0.3`. The float guard stays.
  - **EXP-004, steps:** a small limit and an expression of a known count of steps: the count passes, one fewer is
    refused. A sum over 60,000 lines is refused at the default limit, and a nested function over 400 lines too.
  - **EXP-006:** three thousand random expressions, well typed over a fixed schema, each with random facts. Each one
    checks, and each evaluation returns a value or one of the errors above. It never panics and never runs past its
    limit.
  - **EXP-009 to EXP-013, EXP-015, EXP-016:** each as the catalogue states it. That includes half-even at the 18th
    place (1 / 2,000,000,000,000,000,000 is 0; 3 / 2,000,000,000,000,000,000 is 0.000000000000000002); `round` of
    2.5, 3.5 and -2.5; and products and quotients at the edge of the range.
  - **RUL-010 and CAL-002 at unit level:** the same checked tree, facts and rows give the same value, or the same
    error, a thousand times. The purity guard is there too.
- **Breaks that the tests must catch:**
  - division rounding half-up instead of half-even;
  - a product over scale 18 cut instead of rounded;
  - an addition or a product that wraps;
  - scales compared without being brought together;
  - a step not counted for a visited line;
  - two currencies allowed to meet in `+`;
  - a number written beside money not checked against its places;
  - an unknown fact allowed when saved;
  - `in` ignoring the case of text;
  - `years_between` counting blocks of 365 days;
  - the smallest over no lines given as 0;
  - a lookup with no row giving the first row;
  - division by zero giving 0;
  - the purity guard blind to `HashMap`;
  - the words without the currency.
- **Not in task 3:**
  - storing a checked tree in the database, and which facts each command gives (task 6);
  - a calculation's output scale and its declared inputs (task 8).
- **As built** (5 December 2026, `verification/M5/T3-values.md`):
  - `lines.count()` with no variable visits no record: it is one step and its list, whatever the count.
  - `in` stops at the first item that matches; each item compared is a step.
  - A list of records may be a side of a choice; both sides must be the same list type.
  - Two sums that wrap past `i128::MIN` were added to EXP-015. `i128::MAX + 1` alone wraps to `i128::MIN`, which is
    refused anyway, so it could not tell a checked addition from a wrapping one.

**Task 4 in detail** (written before its tests, 5 December 2026):

- **Changed from section 5.2: custom values in their own tables, not a column.**
  - `kernel.entry_line` and `kernel.document_line` refuse every update (M2, task 6). A journal line's values must
    therefore be written beside the line, not on it.
  - A column on the version rows would also mean replacing `kernel.add_record`, `kernel.add_version` and
    `kernel.write_entry` in a new migration. That would silently retarget dozens of M1 to M4 breaks (task 1c's
    lesson).
  - So two tables, both append-only (the `refuse_change` trigger):
    - `kernel.record_custom (business_id, kind, record_id, version, custom, created_event_id)`: one row per version of
      an item or a party, keyed `(business_id, kind, record_id, version)`;
    - `kernel.line_custom (business_id, entry_id, line_no, custom, created_event_id)`: one row per journal line.
  - `custom` is a JSON object from slot to value. A row is written only by the event that made its version or line.
- **The record types of task 4:** `item`, `party` and `line` (a journal's lines, which are its entry's lines).
  - A document's own header fields wait for a case that needs them (M8's trade documents).
  - Personal values (`custom_personal`), classes and `editable_by` are task 5. Task 4 stores `field_class` and
    `editable_by` and does not enforce them yet.
- **`foundation.field_def`, as section 5.2,** with `data_type` one of: `text`, `whole`, `decimal` (with a `scale`, 0 to
  4), `money` (with a `currency`; a decimal at the currency's places), `date`, `yes_no`, `choice` (with
  `allowed_values`). It also holds `required`, `default_value`, `origin`, `status` and `version`.
  - **Core fields** are seeded for every business, with origin `core` and no slot. They are the inputs of the record's
    own commands: an item's `code`, `name`, `kind`, `unit`, ...; a party's `code`, `name`, `kind`, `roles`, `phone`,
    `email`, ...; a line's `account`, `amount`, `quantity`, `variant`, `description`, `dimensions`, ...
  - So no custom field can take a core name.
  - A core field cannot be renamed, retired or changed: refused, exit 2, rule `field.core` (DIC-003).
- **Slots** (`f1`, `f2`, ...) count up per business, under a lock on the business's dictionary row. They are never
  reused, not even after a field is retired.
- **`foundation.field_name`** holds each name a field has had, and the event that ended it.
- **`foundation.dictionary_epoch`:** one row per business, made with the business (a trigger) and for those that already
  exist. Every `field.*` command adds one, and the clock query reads it with the access epoch.
- **The commands** (group `configuration`; kernel functions in the style of `define_dimension`, each writing in the
  command's event):
  - `field.add` (record type, name, data type and what it needs, required, default, allowed values). The default must
    fit the type and the allowed values.
  - `field.rename` (record type, name, new name). The old name goes to `field_name`; no stored value is touched
    (DIC-002).
  - `field.retire` and `field.restore`. A retired field keeps its slot and values; restored, it takes values again.
  - `field.update` (required, default, allowed values, data type). A data type change is refused, exit 2, rule
    `field.type-in-use`, while any value of the field is stored. Values already stored stay readable when the allowed
    values change.
  - Read `field.list` (a record type, or all): each field's name, slot, type, status, origin and old names.
  - A name used by a live field of the same record type (core included) is refused, exit 2, rule `field.name-unique`.
- **The record commands** are `item.add`, `item.update`, `party.add`, `party.update`, and `journal.post` for its lines.
  - **The inputs:** a command's inputs are its own plus the live custom fields of its record type, by name. A journal's
    lines gain the line fields. Each input is marked `custom` and has its kind:
    - text: Text;
    - whole: Integer;
    - decimal and money: Decimal, with no more places than the field's scale;
    - date: Date;
    - yes_no: Flag;
    - choice: Choice of its values.
  - **Required** applies only on `add`. On `update`, what is not given is kept.
  - **Defaults:** on `add`, a field not given takes its default.
  - **The checks before the transaction,** with the other inputs:
    - a value of the wrong kind: exit 4, naming the field (DIC-007);
    - a missing required field: exit 4 (DIC-005);
    - a value outside the allowed values: exit 4 (DIC-006);
    - a line's fault names the line, as `lines[2].season` (DIC-010);
    - an old name: exit 4, "season is now called collection" (DIC-009);
    - a retired field: exit 4, "collection is retired: it takes no new value" (DIC-002).
  - **Writing:** in the same transaction, after the record's own kernel function:
    - `kernel.set_custom` writes the version's values, turned from names to slots. On an update it merges them over
      the previous version's.
    - `kernel.set_line_custom` writes each line's values.
  - **The event** keeps the inputs as given, by name.
- **The guard below the gate.** `set_custom` and `set_line_custom` refuse, exit 4:
  - a slot that is not a live field of the record type;
  - a value whose JSON type does not fit its field: a string for text, decimal, money, date and choice (a decimal
    string within the scale, a real date, one of the allowed values); a whole number for whole; true or false for
    yes_no;
  - a version or line not made by the current event.
- **Reads:**
  - `record.get` of an item or a party gives `fields` (name to value, by the names they have now, retired fields
    included) and `retired_fields` (DIC-002: old data read under the new name; a retired value kept and readable).
  - `document.get` gives each line's `fields`.
- **The registry and describe** are the business's: `tql describe item.add` and `tql`'s flags (`--season SS26`) show
  a field as soon as it is added. The gate keeps the definitions per business with the dictionary epoch they were read
  at, and reads them again when the epoch moves.
- **Tests first** (level 2, through the gate, `crates/ledger-gate/tests/dictionary.rs`; and the kernel's guard, level 1):
  - **DIC-001:** a field added to items; the next `item.add` takes and checks it; describe shows it at once.
  - **DIC-002:** `season` with values renamed `collection`: the value reads under the new name. Retired: still
    readable, no new value taken. Restored: takes values again. Its slot is never reused.
  - **DIC-003:** a core field retired, renamed or retyped: exit 2 each.
  - **DIC-005:** a required field missing: exit 4, naming it.
  - **DIC-006:** `XX99` refused; no value takes `SS26`.
  - **DIC-007:** text in a whole number, a wrong date, too many places: exit 4 each.
  - **DIC-009:** `season` after the rename: exit 4, pointing to `collection`.
  - **DIC-010:** a journal with one good line and one bad: exit 4, naming line 2; nothing written.
  - **DIC-011:** `agent-b`, whose role may only propose configuration: `field.add` is held, exit 3.
  - **The guard:** each refusal of `set_custom` and `set_line_custom`; both tables refuse an update.
  - **A data type change** while values are stored: exit 2.
- **The proof, through `tql` and the real service:** a field added, a record with it, renamed, retired, restored;
  `tql describe` shows each change at once.
- **Breaks that the tests must catch:**
  - the old name accepted;
  - a retired field taking a value;
  - a renamed field's values lost (read by the old name only);
  - a core field retired;
  - a slot reused;
  - the default not applied;
  - required checked on update;
  - a line's fault not naming its line;
  - the epoch not moved by `field.add`, so describe is stale;
  - the kernel guard taking an unknown slot;
  - a value of the wrong JSON type stored;
  - an update losing the previous version's values.
- **As built** (5 December 2026, `verification/M5/T4-dictionary.md`):
  - **An update that gives only fields makes a version too.** `kernel.update_record` passes the record's current name
    to `kernel.add_version`, which is unchanged. `item.update` and `party.update` call it.
  - **The dictionary epoch is read by its own small query,** only for the record commands, describe and the registry,
    not in one query with the access epoch as section 6.7 has it. A field's change is seen by the next request, as
    planned.
  - **`check_custom` is a door of the service role,** a check that writes nothing, so the guard can be tested on its
    own.
  - **The registry version is `m5.4`.**

**Task 5 in detail** (written before its tests, 5 December 2026):

- **A field's class is chosen when it is added.**
  - `field.add` and `field.update` take `field_class` (public, internal, personal, cost or bank) and `editable_by`
    (role codes of the business; an unknown one is refused, exit 4).
  - The default class becomes `public`: a field anyone who may read the record sees. Task 4 gave no choice and stored
    `internal`, which only the owner holds, so the fields made before this task become `public`.
  - `personal` is for party fields only (section 13); on another record type it is refused, exit 4.
- **The class `bank`** joins the four of M3. A permission `class:bank` grants it; `group:*` gives it, as it gives the
  others.
- **Personal values are kept apart (DIC-004):**
  - **Storage:** `kernel.record_custom_personal`, a party's personal fields by slot for each version, beside
    `record_custom`. `set_custom` splits the values it is given by class and merges each part over the version before.
  - **Who reads them:** the service role cannot read the table. It reads `kernel.record_custom_personal_seen`, which
    gives the values only to a session that holds `personal`, as `party_version_seen` does for the name (M3).
  - **Not in the event:** the event keeps no personal value. The gate takes the personal fields out of the inputs it
    records and adds their names to `personal_fields_given`, as for the name, phone and email (EVT-005).
  - **Redaction:** when a party is redacted, its personal custom values are blanked with its name and phone. A trigger
    on `kernel.party` does it when `redacted_at` is set, and the table refuses every other change.
- **The class filter is in the database (ACC-005).**
  - The service role can no longer read `record_custom` and `line_custom` themselves.
  - It reads `kernel.record_custom_seen` and `kernel.line_custom_seen`, which give only the slots whose field's class
    the session holds (`foundation.holds_class`). A fault in the gate cannot show a hidden value.
  - `record.get` and `document.get` read through them, in the reader's session. A read that returns a personal value
    is logged (ACC-021).
- **Who may set a field (DIC-008).**
  - A field whose `editable_by` is not empty may be set only by an actor holding one of those roles, or `group:*`. For
    an agent, its person must hold one too.
  - The check comes after permission to run the command and before the transaction. A refusal is exit 5, naming the
    field and the roles.
- **"Fields only" (ACC-011).** The starter role `manager` may run the `field.*` commands and no other configuration.
  The permissions are added for the businesses that exist and for each new one (a trigger after the starter roles).
- **Tests first:**
  - **At the gate** (`crates/ledger-gate/tests/field_classes.rs`):
    - DIC-004: the value is not in the event, not in `record_custom`, read only with `personal`, blanked by redaction;
    - DIC-008: staff refused, exit 5, naming the field; a manager sets it;
    - ACC-005: `cost_note` absent from staff's reply, present in the manager's;
    - a `bank` field: hidden from a manager, seen by the owner;
    - the service role refused a direct read of each custom table;
    - an unknown role in `editable_by`; `personal` on an item.
  - **Through `tql`** (the access table, `crates/ledgerd/tests/access_table.rs`): a new column "change fields": the
    owner and the manager 0, every other starter role 5. The manager's "change configuration" stays 5.
- **Breaks that the tests must catch:**
  - a personal value written into the event;
  - a personal value stored with the others;
  - the personal view showing values without the class;
  - the class filter missing from the view;
  - `editable_by` not checked;
  - an agent passing on its own role alone;
  - `group:*` not giving `bank`;
  - redaction not blanking the personal values;
  - the manager without the field permissions.
- **As built** (5 December 2026, `verification/M5/T5-classes.md`):
  - **Task 4's functions are unchanged.**
    - `kernel.define_field` and `kernel.change_field` wrap `add_field` and `update_field` and set the class and
      `editable_by`; `field.add` and `field.update` call them.
    - A trigger on `kernel.record_custom` refuses a personal value, whoever writes it.
  - **The `editable_by` check runs in the command's transaction,** before anything is written, through
    `control.may_set_field`. It gives a held command's approval the same check.
  - **The views filter with `kernel.custom_seen`**, a function the service role may call (a view's functions run as
    its reader).

**Task 6 in detail** (written before its tests, 5 December 2026):

- **`rule.set` takes a condition.**
  - With `condition` (an expression's text) instead of `fact` and `over`, the rule is of the kind `expression`. An
    optional `currency` types the fact `amount`.
  - The gate checks the text with `ledger-expr` against the facts of what the rule applies to, before the
    transaction: an error is exit 4 with its line and column (EXP-002, 008, 014). The condition must be true or false.
  - It then calls `control.set_expression_rule`, which keeps the text, the currency, and the facts and tables the
    check found it reads. M4's `set_rule` stays as it is, for thresholds.
  - A rule never allows. Its effect is refuse, approval or warn; follow-up is task 7.
- **The read `rule.check`** (`tql rule check`) checks and words a condition for what it would apply to, without
  saving it. It gives the type, the words and the facts read, or the error with its place.
- **The facts of a command (section 6.4).** The gate builds them in the command's transaction, after the landing, as
  `ledger_expr::Facts`.
  - **Every command:**
    - `command` (text);
    - `date`: its effective date, the day of `effective_at` as written, or the business's today;
    - `unit`: the code of the unit it landed in;
    - `actor`: a record of `kind` and `roles`, its live role codes.
  - **`journal.post` and `hold.post`:**
    - `amount`: when the rule names a currency, money in it, the sum of the positive lines of that currency at two
      places;
    - `quantity`: the sum of the positive quantities;
    - `lines`: each line's `account`, `currency`, `amount` (a number at two places), `quantity`, `party`, `unit`,
      and the business's line fields by name.
  - **`party.update` and `item.update`:** `changed`, a list of the fields the command gives, each with its `name`,
    its `class` (a core field's own class, a custom field's) and its `new` value as text. "old" waits for a case that
    needs it.
  - **A group or `*`:** a rule for a group, or for every command, may read only the facts every command it reaches
    gives. The schema is the facts common to them all.
- **Judging.** M4's `control.judge` keeps the thresholds. A new `control.expression_rules(facts)` lists the live
  expression rules that apply, with M4's filters (what they apply to, the unit and below, the roles), and the
  command's date in place of today (RUL-002, 007, 008). The gate evaluates each on the command's facts:
  - **true:** the rule's effect;
  - **false:** nothing;
  - **an evaluation error:** a refusal naming the rule and the error (RUL-011: a rule that cannot be evaluated never
    allows), and so is a condition that no longer checks against today's schema.

  Both lists become one verdict; the strictest effect wins (RUL-003).
- **Layers (RUL-004, 009).**
  - **Who sets them:** `rule.set` writes business rules only; a `layer` other than business is refused, exit 5. Rules
    of the module, country and trade layers are written by the installer at set-up:
    `control.install_rule(rule)`, which only the database's owner may call (fixtures now, packs in M7). It writes its
    own event, by the owner.
  - **Order:** a refusal names every rule that refused, the stricter layer first (module, country, trade, business),
    each with its words (RUL-009).
- **A refusal explains itself (RUL-006).** For each rule: its code, its layer, its sentence (the condition's words,
  "the amount is over SGD 500.00", with the effect), and the values of the facts it read for this command. For a
  condition of one comparison, or several joined by `&&`, it also says what would satisfy it: "the amount would have
  to be at most SGD 500.00". `ledger-expr` gains `Checked::to_satisfy()`. The facts go in the error's `facts`, the
  words in its message.
- **RUL-012:** `changed.any(f, f.class == "bank")` on `party.update`, effect approval: a manager's change of a bank
  field is held, exit 3.
- **RUL-013:** `agent-b`, whose role may only propose configuration: `rule.set` is held, exit 3.
- **Tests first** (`crates/ledger-gate/tests/expression_rules.rs`, through the gate; one at level 0 in `ledger-expr`
  for the words that satisfy):
  - **The dates and the unit:** RUL-001 (499.99, 500.00, 500.01: exit 0, 0, 3); RUL-002 (two dated rules); RUL-005
    (at `SHOP-BUGIS` and below); RUL-007 (valid to 30 November); RUL-008 (valid from next month).
  - **Layers and refusals:** RUL-003 (warn, approval and refuse together: exit 2); RUL-004 (the installer's module
    rule refuses, the business rule only warns: exit 2, the module rule named first); RUL-006 (the refusal's code,
    layer, sentence, facts and what would satisfy it); RUL-009 (two refusing rules both named, the stricter first);
    RUL-011 (a lookup with no row, a division by zero: exit 2).
  - **The rest:** RUL-012; RUL-013; a condition that does not check (exit 4, with its place); `rule.check`; a `layer`
    set by `rule.set` (exit 5); a group rule reading a fact not every command gives (exit 4).
- **Breaks that the tests must catch:**
  - an evaluation error taken as false;
  - the strictest effect not winning;
  - rules not ordered by layer;
  - the command's date not used (today instead);
  - a rule applied outside its unit;
  - `rule.set` writing a module rule;
  - the facts' amount counting negative lines;
  - the condition not checked when saved;
  - the second refusing rule left out;
  - the words to satisfy it reversed;
  - a group rule allowed a fact one of its commands lacks.
- **As built** (5 December 2026, `verification/M5/T6-rules.md`):
  - **Every command of the group `journal` gives the journal facts,** with no lines and an amount of zero where it
    has none, as M4's thresholds count it. Without that, a rule for the group could read almost nothing.
  - **The expression lives in `ledger-control`.** `ledger-control::expressions` checks, builds the facts and judges;
    the gate, which may not depend on `ledger-expr` (DEPENDENCIES.md), gives it plain data.
  - **The condition is kept as its text and currency.** The gate checks it again when it judges (rules are few and
    small), and a rule whose condition no longer checks refuses.
  - **`kernel.forbid` (LG005)** is the kernel's "forbidden", read by the gate as exit 5.

**Task 7 in detail** (written before its tests, 5 December 2026):

- **The effect `follow-up`.** `rule.set` takes `effect: follow-up` with `follow_command` (a command of the catalogue)
  and `follow_inputs` (named texts).
  - **The inputs:** a text written `{name}` is the input of that name of the command that caused it; anything else
    is the text as written.
  - **Never a block:** a follow-up neither refuses nor holds. The command it follows is done, and its reply warns "a
    follow-up will run: <the rule's words>".
  - **Storage:** `control.rule` gains `follow_up` (the command and inputs), and its effect check gains `follow-up`.
- **`control.follow_up`, as section 5.2,** written in the command's own transaction by `control.add_follow_up`:
  - what it holds: the rule's code, the cause event, the command, its inputs (the templates filled in), the key
    `follow:<cause event>:<rule code>`;
  - its status: waiting, done or refused, with the event that ran it or refused it.
- **The job runs each once.** Every round of the job worker (`Gate::follow_up_due`) runs each waiting follow-up as its
  own command by the actor `job`, with its key, and with the source `{kind: follow-up, ref: <cause event>}`, so its
  event names the first as its cause.
  - **Done:** in the follow-up's own transaction, `control.follow_up_done(key)` marks it done by that event. A crash
    before the commit leaves it waiting, and a crash after leaves it done. A second round finds it done, or replays
    its key, and writes nothing.
  - **Who may mark one done:** only a command of the actor `job` can.
- **A refused follow-up opens a task (section 8.4).**
  - When the gate refuses it (a rule, a permission, an input), the job runs `followup.close` {`follow_up`, `reason`}:
    the follow-up becomes refused and a `control.task` opens with a sentence for a person, in an event by `job`.
  - It is not run again by itself.
  - `control.task` is section 5.2's table: kind (`follow-up` now, `flag` in task 8), subject, sentence, status, and
    the events that opened and closed it.
  - The read `task.list` gives the open tasks; `task.close` is task 9's.
- **The job's permissions:** the starter role `job` may run `followup.close`. The role `job` is built in (M3), and its
  permissions do not change, so a follow-up's own command is permitted by the rule that asked for it.
  - The rule was set by one who may configure the business.
  - The gate gives the actor `job` a permit only for the command of a follow-up still waiting under that key, with
    the source of a follow-up.
  - A follow-up the gate refuses for any other reason (a rule, an input) opens a task.
- **Tests first:**
  - **At the gate** (`crates/ledger-gate/tests/follow_ups.rs`): RUL-014 (the command done with its warning; one
    round of the job runs the follow-up: its event's source names the first; a second round writes nothing); a
    refused follow-up (the job without the permission) opens one task and is not run again; the templates filled in;
    a follow-up rule without its command refused when saved; a command of another actor cannot mark a follow-up done.
  - **Through the real service** (`crates/ledgerd/tests/follow_ups.rs`): the service stopped between the command and
    its follow-up, then started again: the follow-up runs once.
- **Breaks that the tests must catch:**
  - a follow-up run twice (no key, or done not marked);
  - the follow-up blocking its command;
  - the cause not named;
  - a refused follow-up opening no task;
  - a refused follow-up run again;
  - the templates not filled in;
  - any actor marking a follow-up done.
- **As built** (5 December 2026, `verification/M5/T7-follow-ups.md`):
  - **The job's permit is the rule's** (see above): `Gate::follow_up_permit`.
  - **`followup.close` takes `why`, not `reason`:** `reason` is `tql`'s own flag for every command.
  - **A held follow-up is treated as refused:** a task opens.
  - **The job's round** runs at start and every 15 seconds.

**Task 8 in detail** (written before its tests, 5 December 2026):

- **A field's time (section 6.6).**
  - `field_def` gains `time_kind`: `effective` (the default: a grade from a date) or `fact` (a join date). `field.add`
    and `field.update` take it.
  - The calculator reads an effective field from the version in force on the date it computes as of, and a fact
    field from the latest version.
- **Rate tables.**
  - `ratetable.define` {`code`, `name`, `keys` and `values`, each as named types: `text`, `number` or `date`} writes
    `control.rate_table`. A table's code is lower-case letters, digits and underscores, so an expression can name it
    (`lookup(leave_days, record.grade)`), and its keys are in the order of their names.
  - `raterow.set` {`table`, `keys`, `values`, `valid_from`, `valid_to`?} writes `control.rate_row`, its values checked
    against the table's types.
  - **When a row takes over:** an open row of the same keys that began earlier is closed the day before the new one
    begins (section 5.4).
  - **No overlap (CAL-009):** a row that would overlap another of the same keys is refused, exit 2, rule
    `raterow.overlap`. `control.set_rate_row` checks under a lock on the table's row, and a constraint trigger checks
    again.
  - **Rows are never changed** but for closing.
  - **The read `raterow.find`** {`table`, `keys`, `on`} gives the row of those keys on a date (CAL-001).
- **Calculations.** `calculation.define` {`code`, `formula`, `record_type` (party in M5), `fields`, `tables`, `period`
  (`year`), `output_scale`, `on_input_change` (adjust, keep or flag), `valid_from`} writes `control.calculation`.
  - **Versions (CAL-013):** a code's next version takes over from its `valid_from`, and the one before ends the day
    before.
  - **The check, when it is defined (CAL-010):** the formula is checked with `ledger-expr` against only what it
    declares:
    - `record`, a record of the declared fields with their types;
    - `period` (`start`, `end`);
    - `as_of`;
    - the declared tables.

    A field or table it does not declare is refused, exit 4, naming it. The formula must give a number.
- **`calculation.post` (CAL-003)** {`calculation`, `for` (a party), `as_of`, `to`, `from`, `sku`}. In the command's
  transaction:
  - **The version** is the one in force on `as_of`.
  - **The fields:** effective fields come from the party's version in force on `as_of`, fact fields from its latest
    version.
  - **The rows** are those of the declared tables on `as_of`.
  - **Evaluate and round:** evaluate, then round half-even to the output's scale.
  - **Post:** a quantity entry, `from` minus the value and `to` plus it under the party (as the office world credits
    leave).
  - **Record:** a `control.derivation` (the calculation, its version, the party, the date, the value, the event)
    and a `control.derivation_read` row for each party version and rate row read.
  - **The reply** gives the value and the derivation with all it names.
  - **Errors:** an evaluation error refuses the command, naming the calculation and the error (a lookup with no row
    is never zero).
- **What task 9 adds:** a value over a period whose inputs change inside it, in parts by days (CAL-004), comes with the
  recheck. Task 8 computes as of one date.
- **Tests first** (`crates/ledger-gate/tests/calculations.rs`, through the gate):
  - **The cases:** CAL-001 (`raterow.find` either side of 1 January 2027); CAL-003 (P-MEI's 2027 entitlement: 15.0
    days; the derivation names `leave_entitlement` version 1, P-MEI's party version and the `G2` row; the entry is
    on `LEAVE-ANNUAL` under P-MEI); CAL-009 (an overlapping row: exit 2; a row that takes over closes the old one);
    CAL-010 (a formula reading an undeclared field or table: exit 4); CAL-013 (version 2 from 2028: a 2027 post names
    version 1, a 2028 post version 2).
  - **The rest:** an effective field read as of the date and a fact field read as known now; a lookup with no row
    refuses the post; the output rounded to its scale.
- **The proof, through `tql` and the real service:** the office set-up's fields, the rate table and the calculation,
  then `calculation post` crediting P-MEI 15.0 days, with its derivation in the reply.
- **Breaks that the tests must catch:**
  - two rate rows covering the same day;
  - the old row not closed;
  - a lookup with no row taken as zero;
  - an undeclared input allowed;
  - a fact field read as in force on the date;
  - an effective field read as known now;
  - the version not chosen by date;
  - the value not rounded;
  - the derivation not naming what it read.
- **As built** (5 December 2026, `verification/M5/T8-calculations.md`):
  - **"In force on a day"** is at 00:00 of that day in the business's time zone, for a party's version and the
    entry's `effective_at` alike.
  - **`ledger-expr` says which rows it read** (`Checked::evaluate_reading`). The calculator hands back the database's
    own rows, so the derivation names them exactly.
  - **A derivation also keeps** what it posted (`posting`: to, from, sku) and the values it read (`inputs`), which
    task 9's adjustments and `explain` need.
  - **`calculation.post` is a journal command** (it writes an entry). An evaluation error refuses it, exit 2, rule
    `calculation.evaluate`.
  - **Not built in task 8:** `calculation.retire` and `raterow list`. `raterow.find` answers CAL-001.

**Task 9 in detail** (written before its tests, 5 December 2026):

- **A value over its period, in parts (section 6.6, CAL-004).**
  - **The parts:** the period of a value is cut into parts by each day inside it on which an effective input changes:
    - a party version taking effect;
    - a row of a declared table beginning, or the day after one ends.
  - **Each part** is computed with the inputs in force on its first day. Fact fields are as known now in every part.
  - **The value** is Σ (the part's value × its days) / the period's days. The sum is exact, divided once (half to
    even at scale 18), then rounded to the output's scale.
  - **CAL-004's numbers:** P-MEI's 2027 is 15 × 181 + 17 × 184 = 5,843, over 365 days, so 16.0.
  - **`calculation.post` computes this way too.** Task 8's test of a promotion known before the post (1 January:
    16.0) becomes the period's value: 16 × 181 + 18 × 184 over 365 = 17.0. Its expectation changes, with this note.
  - **What is kept:** task 8's derivation already keeps `posting` and `inputs`. `inputs` gains `parts` (each part's
    first and last day, days and values read), and there is a read for each version and row used.
- **When a recheck is due.**
  - **The triggers:** a trigger on a new party version and on a rate row closing writes, in the command's
    transaction, one follow-up per event: rule `calculation.recheck`, command `calculation.recheck`, key
    `recheck:<event>`, inputs `{cause: <event>}`. It does so only if a derivation read that party, or that row's
    table.
  - **The job runs it** as task 7's follow-ups run (the job's permit, refused opens a task).
  - **One per event:** two inputs changed by one command give one recheck (CAL-012).
- **`calculation.recheck` {`cause`?, `party`?, `calculation`?}.**
  - **The values it rechecks:** each value (a first derivation and its adjustments) of the parties the cause changed
    (or of the party named, or every value).
  - **For each value:**
    - compute it again, with the version in force on its `as_of` (CAL-013) and what is known now;
    - compare it with the value posted so far: the first derivation plus its adjustments.
  - **By the version's policy:**
    - **adjust:** a difference is posted as an entry between the same accounts (`posting`), with a derivation that
      `adjusts` the first and names the cause (CAL-004, CAL-015); no difference, nothing (CAL-011);
    - **keep:** nothing (CAL-005);
    - **flag:** one open task naming the value, the old and the new, unless one is already open for that value
      (CAL-006).
  - **The cause, when none is given:** the latest event that superseded a version, or closed a row, that the value
    read.
  - **The reply:** each value rechecked, with its old value, new value and what was done.
  - **`--dry-run`** is the gate's dry run: the same reply, nothing written (CAL-007).
- **`calculation.explain` (read) {`derivation`} or {`account`, `party`, `sku`?}, and `tql explain`.**
  - **For one value:** its calculation and version, the formula as text and in words, each input and its value (per
    part), the rows and their values (CAL-008, CAL-013).
  - **For a balance:** the chain of derivations behind it, the first and each adjustment, each with its cause in
    words (the command and its day) (CAL-014).
  - **`tql explain`** is `calculation explain` under the short name.
- **`task.close` {`task`, `note`}:** closes an open task with a note, by its own event.
- **Tests first** (`crates/ledger-gate/tests/recheck.rs`):
  - **Recheck:** CAL-004 (promotion from 1 July 2027: +1.0, its cause the update); CAL-005 (keep: nothing);
    CAL-006 (flag: one task, nothing else; a second recheck opens no second task); CAL-007 (dry run: the difference
    shown, balance unchanged); CAL-011 (again: nothing written); CAL-012 (grade and join day in one command: one
    adjustment); CAL-015 (join day corrected to 15 March 2024: +1.0, linked to the correction).
  - **Explain:** CAL-008, CAL-013 (version 2 from 2028; a 2027 value explained shows version 1), CAL-014 (the
    chain).
  - **Tasks:** `task.close`.
- **The proof, through `tql` and the real service:**
  - the promotion, then the job's recheck adjusting by 1.0 day;
  - the corrected join day adding one;
  - a second recheck writing nothing;
  - `tql explain` on the balance showing the chain.
- **Breaks that the tests must catch:**
  - the parts not weighted by days;
  - a fact field read as in force in each part;
  - the adjustment posting the new value instead of the difference;
  - a zero difference still written;
  - one recheck per input instead of per event;
  - keep writing anything;
  - a flag opening a second task;
  - a dry run writing;
  - an adjustment not naming its cause;
  - explain naming the latest version instead of the one that made the value.
- **As built** (5 December 2026, `verification/M5/T9-recheck.md`):
  - **A part before the party's first version** is left out: it counts for nothing, so a party who joins in the
    year gets a share by days.
  - **`derivation_read` is unique by version too:** a value over parts reads several versions of one party.
  - **The adjustment's entry is dated as the first value's** (the start of its day).
  - **One version per command and an idempotent recheck** give CAL-012 together. No break separates the per-event
    key alone, since no M5 command writes two versions at once.
  - **The arithmetic of a recheck is `ledger-control`'s** (`difference`), as the gate may not depend on
    `ledger-expr`.

**Task 10 in detail** (written before its tests):

- **The set-up gains**, in `ledger-sim`'s `Setup`:
  - `fields`: record type, name, data type, choices, default, class, time kind;
  - `tables` with their rows, and `calculations`;
  - `rules`: code, applies to, effect, condition, currency, and the dates it is valid between;
  - each item's and party's field values.
- **Replay writes them through `tql`, in order:**
  - the tree;
  - the fields, before the records that carry them;
  - accounts;
  - items with their values;
  - parties with their values, each in force from 1 January of the world's first year (so no part of a period
    lacks a version, whatever day the replay runs);
  - tables and rows;
  - calculations;
  - rules;
  - openings.
- **The shop world** (fixtures, section 11):
  - **Items:** `season` (choice SS26, AW26, default SS26; the 39s are AW26), `cost_note` (class cost) and
    `warranty_months` (whole, 6).
  - **Parties:** `bank_account` (class bank) on the supplier.
  - **Rules:** `journal.limit.nov` (`amount > 500.00`, SGD, approval, to 30 November 2026) and `journal.limit.dec`
    (`amount > 300.00`, from 1 December 2026).
  - **The answer key** holds any journal whose SGD amount (its non-negative SGD lines, as the gate counts it) passes
    the limit in force on its day: a new outcome `Held { rule }`. The replay expects exit 3 naming that rule, and the
    key does not apply the journal.
  - **Order:** a kernel refusal comes first, as in the gate: a journal the kernel refuses is refused, whatever its
    amount.
- **The goods-free world:**
  - **Fields:** `grade` (choice G1 to G3, effective) and `joined` (date, fact) on parties.
  - **Rates:** the table `leave_days` (G2 14, G3 16 from 1 January 2026).
  - **Calculations:** `leave_entitlement` (adjust) and `sample_keep`, `sample_flag` (the same formula).
  - **Day 1** credits each person with `calculation post` (as of the first day) instead of a journal with the number
    written in. The command carries the movement the answer key expects from its own `leave_days` (M2, sharing no
    code with the calculator), and the replay checks the reply's value against it (CAL-003 against the key's own
    formula).
  - **A planted promotion:** one person promoted from 1 July of the year, then `calculation recheck` for that
    person. The answer key's own pro-rata function, written for this task in `ledger-sim` (days in ten-thousandths,
    half-even to 0.1), gives the adjustment the balance must show at day end.
- **Tests first** (`crates/ledger-sim/tests/`):
  - the world's set-up lists the fields, tables, calculations and rules;
  - `steps` writes them in order;
  - the shop's answer key holds the journals over the limit (at the edge: 300.00 recorded, 300.01 held);
  - the office's day 1 is calculation posts whose movements equal `leave_days`;
  - the pro-rata function by hand (15 × 181 + 17 × 184 over 365 = 16.0);
  - SIM-* of both worlds again through the real service: every day end's balances equal the answer key's.
- **Breaks:**
  - the key not holding over the limit;
  - the key holding at exactly the limit;
  - the set-up writing a field after the records;
  - a calculation post's expected movement taken from the reply rather than the key;
  - the pro-rata not weighted by days.
- **As built** (5 December 2026, `verification/M5/T10-worlds.md`):
  - **`tql apply` reads the registry again after each `field` line:** a world's own fields were refused as unknown
    inputs.
  - **Held journals are not approved in the worlds** (one credential). The shop's own sums count them as waiting.
  - **The record is compared with the answer key** at the end of the last day, with every step's outcome on the
    way.

**Breaks that the tests must catch**, at least:
- a float anywhere in the evaluator;
- division that is not exact at its scale;
- an overflow that wraps;
- a step limit not counted over lines;
- a type check that lets two currencies meet;
- an unknown fact allowed when saved;
- a rule that cannot be evaluated taken as false (so it allows);
- the strictest effect not winning;
- a lower layer able to loosen a higher;
- a rule applied outside its dates or unit;
- a refusal naming only one of two rules;
- a follow-up run twice;
- a renamed field's values lost;
- an old name accepted;
- a retired field taking a new value;
- a personal value written into an event;
- a hidden class shown in a read;
- `editable_by` not checked;
- two rate rows covering the same day;
- a calculation reading an undeclared input;
- a fact field read as in force on the date (so a corrected join date changes nothing);
- an effective field read as known now (so a promotion reaches back);
- `adjust` posting the whole value again instead of the difference;
- `keep` changing the past;
- a recheck writing a second adjustment for the same change;
- `explain` naming the newest version instead of the one that made the value.

**Estimate.** M1's re-estimate gave M5 five of the lead's days. It has twelve tasks. T2 and T3 (the evaluator) are the
largest and the newest; T8 and T9 hold the most cases. The summary at T11 says whether M6 (the end of the foundation)
can come before the end of December.

## 13. Decisions to settle in this design

Each was written here first with the option I leaned to, then settled in the sections above and in decision 0008. The "Leaning" column is now the decision.

| Question | Leaning | Why |
|---|---|---|
| Where an expression rule is judged. M4's thresholds are judged in the database (`control.judge`) | In the gate, in Rust, inside the command's transaction: the database lists the rules that apply (command, unit, date, roles) and gives the facts; the evaluator judges; thresholds keep their SQL judge, and the two verdicts merge as one (strictest wins) | One evaluator only. A second one in SQL would drift from it, and the evaluator's limits, words and exact numbers are its own |
| How numbers are exact | A decimal type of our own on a 128-bit integer with a stated scale; overflow is an error, never a wrap; division rounds half-even to the scale the expression states | No floating point can enter; the value is the same on every machine (EXP-003, 015, 016). The alternative, an outside decimal crate, is weighed against `DEPENDENCIES.md` |
| How custom values are stored | One `custom` object on each version row (party, item) and on documents and lines, keyed by the field's stable id, not its name | A rename then changes no stored row (DIC-002), and history is never rewritten |
| A personal custom value | Stored apart from the event, as the core personal fields are, and readable only with the personal class | DIC-004, and the same erasure path as M2's redaction |
| Where module, country and trade rules come from before packs exist | Rules of those layers are written only by the installer role at set-up (fixtures in M5, packs in M7); a business can add business rules only | RUL-004 needs a module rule; packs arrive in M7 |
| How a follow-up runs | After the commit, as its own command by the job actor, with a key made from the first event, so it runs once even after a crash | RUL-014; the same job path as approval expiry |
| What a calculation may read | Only its declared inputs: fields of the record it is about and rate tables, as of the effective date; a lookup with no row is an error, never zero | CAL-010, EXP-012; the derivation records exactly what was read |
| How a recheck finds what to redo | Derivations index the record versions and rate rows they read; a change to one is found by that index | CAL-004, 011, 012, 015 |
| Orphaned test services | Each end-to-end test starts the service in its own process group and stops it on drop; a reaper at the start of a run stops any left from a killed run | The fault behind task 9's hook failure (M4) |
| How a computed value is posted before any module exists | A core command, `calculation.post`: run a calculation for a record as of a date and post the value as an entry between the accounts the command names. M9's leave commands will call the same calculator | CAL-003 needs a credited entitlement in M5; the core stays free of any trade |
| Rate rows that must not overlap, with no database extension | Checked under a lock on the table's row by the set function, and again by a constraint trigger. No extension is added (none is used so far) | CAL-009; an exclusion constraint would need `btree_gist` |
| Where a personal custom value may be | Parties only, in M5 | DIC-004 is on parties; documents and lines hold no personal class until a case needs it |
| What "flag" writes | A row in `control.task` and its event, nothing else | CAL-006; notifications of tasks come with the agent's gateway in phase 1 |
| How a calculation reads a field whose value changed | Each field says whether it takes effect on a date (a grade) or is a fact about the record (a join date). Effective fields are read as in force on the date; facts are read as known now | A promotion from 1 July must not touch January (CAL-004); a corrected join date must correct the past (CAL-015). Without the distinction one of the two is wrong |
| A value over a period when an input changes inside it | The calculation declares its period; the value is the sum of each part's value in proportion to its days, rounded at the end | CAL-004: "only the difference for the rest of the year" |
| RUL-012's "a field of class bank" | A fifth field class, `bank` (payment details), beside public, internal, personal and cost; M3's permission check gains it | The case needs a class that marks sensitive master data |
| How a digest can change algorithm without rewriting history (added 3 Dec 2026, after the US joint statement of 2 Dec) | Every stored digest names its algorithm; new digests use SHA-512; one chain across the switch; rules for TLS, signatures and passwords in later phases (decision 0009) | Ledger uses only SHA-256 today and no public-key cryptography, so nothing is exposed; but an unlabelled digest could only be replaced by rewriting history |
