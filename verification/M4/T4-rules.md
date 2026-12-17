# Verification report: M4, task 4: rules

| | |
|---|---|
| Milestone | M4 Gate and `tql` |
| Task | T4 of `docs/design/m4-gate-tql.md` (GAT-023; the edges of the threshold kind) |
| Date | 30 November 2026 |
| Verdict | **Verified**: rules of the business, set and retired by commands, refuse a command, hold it for approval, or warn of it, each only over its bound, for its roles, at its unit and on its days; the strictest effect wins; a preview answers as the commit would |

## What was built

- **The rule store** (migration 0019): `control.rule` with its final columns: layer, unit, what it applies to, kind,
  condition, effect, roles, dates, how long a held command waits. The kind `threshold`: a fact (`amount_minor` in a
  currency, or `quantity`) over a bound. A rule is changed by a new version: setting a code again retires the live one.
- **The doors**: `control.set_rule`, `control.retire_rule`, and `control.judge`, which gives every live rule that
  applies to a command (its command or group, its roles held by the actor or the person an agent acts for, its unit
  reaching where the command lands, its days) and whose condition holds. The sums are taken there, from the command's
  lines: the gate computes with no number.
- **The verdict** (`ledger-control`, `rules.rs`): refuse over approval over warn; a refusal names the first rule and its
  facts (the fact, its value, the bound) and lists every refusing rule; a hold answers `needs_approval`, exit 3 (task 5
  will keep the request); warnings go in the reply. Every rule in words: "journal.limit: a journal command over SGD
  500.00 by a manager needs approval".
- **The pipeline**: where a command lands is now found for every command (rules apply there), and the rules are judged
  after the check of reach, before the preview or the commit, so a preview answers as the commit would.
- **Commands and a read**: `rule.set`, `rule.retire` (group configuration), `rule.list` (each rule with its words).
  Registry version `m4.4`.

## What it must do

| Case | Test (`crates/ledger-gate/tests/rules.rs`) | Result |
|---|---|---|
| Set, listed in words, retired | `a_rule_is_set_listed_in_words_and_retired_by_commands` | Passed |
| Refuse around its bound | `a_refusal_around_its_bound` (999.99 and 1,000.00 done; 1,000.01 exit 2, the rule's code and layer, `over` in the facts, nothing written) | Passed |
| Approval around its bound, for its roles | `approval_around_its_bound_and_only_for_its_roles` (the fixtures' `journal.limit`: 499.99 and 500.00 done, 500.01 exit 3; the owner, not a manager, done) | Passed |
| GAT-023 | `gat_023_a_warning_is_in_the_reply_and_the_command_is_done` | Passed |
| Its unit and its dates | `a_rule_has_its_unit_and_its_dates` | Passed |
| Strictest wins; preview as commit | `the_strictest_effect_wins_and_a_preview_answers_as_the_commit_would` | Passed |
| Who may set, and what | `setting_a_rule_is_configuration_and_its_inputs_are_checked` (staff exit 5; an unknown effect, fact, currency-less amount, or command exit 4) | Passed |
| Its currency (added before the breaks ran) | `a_rule_in_one_currency_does_not_judge_another` | Passed |
| M3's contract kept | `crates/ledger-gate/tests/handlers.rs`, `the_contract_of_m3_is_kept`: from this task on, commands are added, so the test of task 1 now checks that every definition and group of M3 is still there, in its place | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up && scripts/capped cargo build
scripts/capped cargo test -p ledger-gate --test rules
timeout 3600 verification/M4/T4-rules-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T4-rules.red.log` | Before the code: every test fails at `rule.set`, which does not exist (captured again after the bounds were made strings, as limits are) |
| `evidence/T4-rules.green.log` | After it: the eight pass |
| `evidence/T4-check.green.log` | The whole check: 347 Rust tests, 44 guardrail tests, 39 tool tests, 346 break anchors found once each, the secret scan, the evidence audit |

## The tests were tested

| Evidence | What it shows |
|---|---|
| `evidence/T4-rules-mutation.red.log` | Thirteen breaks, thirteen caught on the first run: a refusal not winning over a hold; the bound itself counting as over; a rule for some roles applying to everyone; a rule at a unit applying everywhere; dates ignored; a retired rule still applying; one currency judging another; a warning lost; a held command done; the rules seeing no lines; a rule naming a command that does not exist; and the two moved breaks of M3 and M1 (a command landing anywhere; a dry run called a result) |

## What self-verification found

- **A break with no test, seen before the breaks ran**: every test was in SGD, so a rule that ignored its currency
  would have passed. A test was added first.
- **Four break anchors moved with this task** (where a command lands is now found for every command; a reply is built
  from what was done), found by the check of anchors; each points at its fault in its new place, and two of them are
  run again here.
- **The bound is a string**, like the limits of M3: the gate does no arithmetic, and a quantity's bound may have
  decimals. My first tests sent numbers; they were changed before the code, and the failing run captured again.

## Not covered

- A held command is answered `needs_approval` and nothing is kept: task 5 keeps the request and decides it.
- The layers' order (F-RU-5) and expressions: M5. Every rule of M4 is of the business layer.
- An amount's words assume two decimal places, as SGD has; currencies with none or three come with M5's dictionary.
