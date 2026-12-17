# 0008. Our expression evaluator, custom fields by slot, calculations with derivations

| | |
|---|---|
| Date | 1 December 2026 |
| Status | Decided, before the code of milestone M5 |
| Concerns | Milestone M5; `../ARCHITECTURE.md`, decision 7; `../design/EXPLORATION.md`, E6; `../design/phase-0-foundation.md`, sections 4.2, 5 and 9.6; `../design/m5-dictionary-rules-calculations.md` |

## Decision

| Part | Choice | Why | Rejected |
|---|---|---|---|
| Where an expression rule is judged | In the gate, in Rust, inside the command's transaction: the database lists the rules that apply and judges thresholds as in M4; the evaluator judges expressions on the plan's facts; one verdict, strictest wins | One evaluator only, with its limits, its words and its exact numbers | Translating expressions to SQL (a second evaluator that would drift from the first); moving the threshold judge out of the database now (no gain, and M4's proof would have to be redone) |
| Exact numbers | Our own decimal: a 128-bit whole number and a scale from 0 to 18; `/` at scale 18, rounded half-even; overflow and division by zero are errors; no `f32` or `f64` in the crate, checked by a guard | The same value on every machine and every run; money never passes through a float (EXP-003, 015, 016) | An outside decimal crate (its float conversions are one call away, and `DEPENDENCIES.md` asks for few crates on trust-critical paths); 64-bit floats (never, for money) |
| The language | A subset of CEL's syntax with a fixed set of functions, no loop the expression controls, a size limit and a step limit | Every expression ends; a library can replace ours without rewriting a rule (E6) | A larger language (a policy language can say anything, which makes rules hard to read back) |
| Custom values | Stored by a field's stable slot (`f3`), not its name, in a `custom` object on party and item versions, documents and lines; personal values of parties apart, never in an event | A rename touches no stored row and rewrites no history (DIC-002); erasure works as for core personal fields (DIC-004) | A column per field (a migration per business change); values keyed by name (a rename would rewrite history or orphan old values) |
| Module, country and trade rules before packs | Written only by the installer at set-up; a business writes business rules only | RUL-004 needs a rule of a higher layer, and packs arrive in M7 | Letting the owner write any layer (a business could loosen its country's rules by calling them its own) |
| How a calculation reads a changed field | Each field takes effect on a date (a grade) or is a fact about the record (a join date); effective fields are read as in force on the date, facts as known now | A promotion must not reach back (CAL-004); a corrected join date must correct the past (CAL-015) | One rule for both (one of the two cases is then wrong) |
| What a computed value remembers | A derivation: the calculation and version, the date, the value, the entry line that posted it, and every record version and rate row it read, indexed by what it read | Every figure can explain itself, and a later change finds every value it touched (F-RU-8) | Recomputing on read (the past would move silently); keeping only the value (no explanation, no recheck) |
| A change to an input | The calculation's own policy: adjust (post only the difference, linked to the change), keep (nothing about the past), flag (a task for a person); a recheck that finds no difference writes nothing | Nothing is recomputed silently, and a recheck can run any number of times | One policy for all (tax on a past sale must keep; a leave entitlement must adjust) |
| Follow-ups | Written as a row in the command's transaction; the job runs each once, with a key made from the first event | It runs once even after a crash (RUL-014) | Running it inside the first command's transaction (a follow-up's refusal would undo the command that caused it) |

## Consequences

- One new crate, `ledger-expr`, with no dependency in the workspace; the graph check already allows its one edge.
- `foundation.field_def` and `field_name`; `custom` on four kernel tables and `custom_personal` on party versions;
  `control.follow_up`, `rate_table`, `rate_row`, `calculation`, `derivation`, `derivation_read`, `task`.
- A fifth field class, `bank`; M3's permission check accepts it.
- New commands: `field.*`, `rule.check` (a read), `ratetable.define`, `raterow.set`, `calculation.define`,
  `calculation.retire`, `calculation.post`, `calculation.recheck`, `calculation.explain` (a read), `task.list`,
  `task.close`.
- The simulator's goods-free world credits leave with `calculation post`, and its answer key keeps its own formula.
