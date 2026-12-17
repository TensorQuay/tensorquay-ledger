# Verification report: M5, task 6: rules of the expression kind

| | |
|---|---|
| Milestone | M5 Dictionary, rules, calculations |
| Task | T6 of `docs/design/m5-dictionary-rules-calculations.md` ("Task 6 in detail"; sections 6.4, 6.5) |
| Cases | RUL-001 to RUL-009, RUL-011 to RUL-013 (RUL-010 at unit level is task 3's; RUL-014 is task 7's) |
| Date | 5 December 2026 |
| Verdict | **Verified.** A rule's condition is an expression, checked when it is saved against the facts every command it applies to gives, and refused with its place when it does not check. The gate judges it on each command's facts, by the command's own date, at its unit and below, for its roles, beside M4's thresholds. The strictest effect wins. A rule that cannot be evaluated refuses. A business writes business rules only; the installer writes the other layers. A refusal names every refusing rule, the stricter layer first, with its words, the facts it read and what would satisfy it |

## What was built

- **`ledger-expr`:** `Checked::to_satisfy()`, the words of what would make a condition false. It covers one comparison,
  or several joined by `&&`, any one of which would do.
- **`ledger-control::expressions`** (the evaluator's only user; the gate gives it plain data):
  - the facts of each command;
  - the schema of what a rule applies to (the facts all its commands give);
  - `check_condition`, `described` and `words_of`;
  - `judge`, which evaluates the rules that apply and turns an error into a refusal.
- **`ledger-control::rules`:** refusing rules are ordered by layer. A refusal's message holds every refusing rule's
  words, and its facts list each rule with what it read and what would satisfy it. A hold carries the same.
- **Migration `0026_expression_rules.sql`:**
  - `kernel.forbid` (LG005, exit 5);
  - `control.set_expression_rule` and `control.set_any_rule`. A business writes business rules only, and M4's
    `set_rule` is unchanged;
  - `control.install_rule`, which only the database's owner may call, writing its own event;
  - `control.expression_rules`, with M4's filters and the command's own date;
  - `control.command_context`: unit codes, live roles, the business's today.
- **The gate:**
  - `rule.set` takes `condition` and `layer` and checks the condition before the transaction;
  - the read `rule.check`;
  - judging beside the thresholds, in the command's transaction;
  - `rule.list` says an expression rule from its condition;
  - LG005 is read as forbidden;
  - the registry version is `m5.6`.

## What it must do

All in `crates/ledger-gate/tests/expression_rules.rs` (through the gate), and `crates/ledger-expr/tests/satisfy.rs`
(level 0).

| Case | Test | Result |
|---|---|---|
| RUL-001: 499.99, 500.00, 500.01 by a manager: exit 0, 0, 3 | `rul_001_around_a_limit` | Passed |
| RUL-002: 400.00 dated 30 November under the November rule, and 1 December under the December one: exit 0; exit 3 | `rul_002_a_rule_changes_on_a_date` | Passed |
| RUL-003: warn, approval and refuse together: exit 2; approval over warn: exit 3 | `rul_003_the_strictest_effect_wins` | Passed |
| RUL-004: the installer's module rule refuses 120 lines, the business rule only warns: exit 2, the module rule named; `rule.set` with a module layer: exit 5 | `rul_004_a_lower_layer_cannot_loosen_a_higher` | Passed |
| RUL-005: a rule at `SHOP-BUGIS`: 200.00 there, exit 3; in `WHOLESALE`, exit 0 | `rul_005_a_rule_at_a_unit_and_below` | Passed |
| RUL-006: the code, the layer, the sentence, the facts read (`SGD 600.00`) and what would satisfy it | `rul_006_a_refusal_explains_itself`, and the three tests of `satisfy.rs` | Passed |
| RUL-007: a rule valid to 30 November: exit 3, then exit 0 | `rul_007_a_rule_ended_on_a_date` | Passed |
| RUL-008: a rule valid from 1 January 2027: exit 0, then exit 3 | `rul_008_a_rule_not_yet_in_force` | Passed |
| RUL-009: a trade rule and a business rule both refuse: both named, the trade rule first | `rul_009_every_refusing_rule_is_named_the_stricter_layer_first` | Passed |
| RUL-011: a division by zero in a warning rule: exit 2, naming the rule and the error | `rul_011_a_rule_that_cannot_be_evaluated_never_allows` | Passed |
| RUL-012: a manager's change of a bank field held, exit 3; a phone change done | `rul_012_a_change_to_a_bank_field_needs_approval` | Passed |
| RUL-013: an agent that may only propose configuration: `rule.set` held, exit 3 | `rul_013_an_agent_that_may_only_propose_has_its_rule_held` | Passed |
| A condition that does not check: exit 4 with its place; not true or false: exit 4 | `a_condition_that_does_not_check_is_refused_when_saved_with_its_place` | Passed |
| A rule for a group or every command reads only the facts each gives | `a_rule_for_a_group_or_every_command_reads_only_what_each_gives` | Passed |
| `rule.check` words a condition and saves nothing; an error with its place | `rule_check_words_a_condition_without_saving_it` | Passed |

## Run it again

```
scripts/capped cargo test -p ledger-gate --test expression_rules
scripts/capped cargo test -p ledger-expr --test satisfy
timeout 3500 verification/M5/T6-rules-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T6-rules.red.log` | Before the code: 15 of 15 gate tests fail; 2 of 3 `satisfy` tests fail (the one that expects no words passes on a stub that says none) |
| `evidence/T6-rules.green.log` | After: 15 and 3 passed |
| `evidence/T6-rules-mutations.log` | Twelve breaks, twelve caught |

## The tests were tested

Twelve breaks in `T6-rules-mutations.sh`, each caught (`evidence/T6-rules-mutations.log`):
- **Judging:**
  - a rule that cannot be evaluated taken as false;
  - the strictest effect not winning;
  - refusing rules not ordered by layer;
  - today used in place of the command's date;
  - a rule applied outside its unit.
- **Writing rules:**
  - `rule.set` writing a rule of another layer;
  - a condition not checked when saved;
  - a rule for a group allowed a fact one of its commands lacks.
- **The facts:**
  - the amount counting negative lines;
  - a journal command's plan without its lines.
- **The words:**
  - a refusal naming only its first rule;
  - the words that would satisfy it reversed.

No break of an earlier task names a line this task changed: the anchor check finds all 536 once.

## What self-verification found

- **A rule for `group:journal` could read almost nothing at first.** The group holds `hold.void`, `document.move` and
  `event.reverse` too, which have no lines, so the facts common to the group were only those every command gives.
  M4's thresholds treat such a command as having no lines and an amount of zero. The facts now do the same: every
  journal command gives `amount`, `quantity` and `lines`, empty where it has none.
- **A test key used twice, again.** RUL-012's test used `u1`, which the set-up had used for a unit, as task 5's
  first green run also met. The key was renamed. The lesson is kept: a test's keys should not reuse the set-up's.
- **The kernel had no "forbidden".** A business setting a rule of another layer must be exit 5, and the kernel could
  only refuse (2) or call an input invalid (4). `kernel.forbid` raises LG005, which the gate reads as forbidden.

## Not covered

- **RUL-011's "a lookup with no row":** rate tables come in task 8. The case is proven here with a division by zero,
  the other error a rule can meet now.
- **`changed`** gives the name, class and new value of each field a change gives; its old value waits for a case.
- **A rule reading the business's own line fields** waits for a case; lines give their core fields.
- **Threshold rules** keep M4's "today" for their dates. Expression rules use the command's own date.
- **Follow-ups** (RUL-014) are task 7.
