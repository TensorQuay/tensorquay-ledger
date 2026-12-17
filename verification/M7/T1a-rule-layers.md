# Verification report: M7, task 1a: a rule belongs to its layer

| | |
|---|---|
| Milestone | M7 Shared services |
| Task | T1a of `docs/design/m7-shared-services.md` ("Task 1a in detail") |
| Cases | RUL-015 to RUL-020 (`docs/design/test-cases/phase-1-first-shop.md`, section 6) |
| Date | 6 December 2026 |
| Verdict | **Verified.** A business can no longer replace or retire a rule of a higher layer by naming its code. A code is in one layer at a time. Each layer still replaces and retires its own rules. The installer has its own door to retire a rule of the pack layers |

## Why

M5 promised that a lower layer cannot loosen a higher one. It held that in two ways: the rules of every layer apply
together, and a business cannot write a rule with a layer above its own (RUL-004, RUL-009).

Reading the code for the packs (task 1) found a third way that was open. A rule was replaced and retired **by its code
alone**:
- `rule.set` by the business under a module rule's code retired the module rule and left a business rule in its place;
- `rule.retire` by the business retired any live rule, whatever its layer.

The red run shows both accepted (exit 0). Packs will put real rules into the higher layers, so this is closed before
the first pack is installed.

## What was built (migration 0036)

- **A trigger on `control.rule`:** a rule is replaced by retiring the live one and writing the new one, both by one
  event. The new one may not be of another layer than the one that event retired. It holds for every function that
  writes a rule, both kinds (the expression kind of M5 and the threshold kind of M4), with none of them copied.
- **`control.retire_rule`** (the business's `rule.retire`): its own rules only; a higher layer's is forbidden (exit 5).
- **`control.retire_installed_rule`** (new, the owner only, as `control.install_rule` is): a rule of the module, country
  or trade layer retired, with its own event `rule.uninstall`. It refuses a business rule.
- **History is untouched:** a retired rule of another layer does not hold its code.

## What it must do

| Case | Test | Result |
|---|---|---|
| RUL-015: a business's `rule.set` under a module rule's code: exit 5, naming the rule and its layer; the module rule is live, and 120 lines are still refused by it | `rul_015_a_business_cannot_replace_a_higher_layer_s_rule` | Passed |
| RUL-016: a business's `rule.retire` of it: exit 5; the rule is live | `rul_016_a_business_cannot_retire_a_higher_layer_s_rule` | Passed |
| RUL-017: the same with a rule of the threshold kind | `rul_017_the_same_for_a_rule_of_the_threshold_kind` | Passed |
| RUL-018: the business replaces and retires its own rule; the installer replaces its own layer's | `rul_018_a_layer_replaces_its_own_rule` | Passed |
| RUL-019: the installer cannot take a code the business holds, nor a trade rule a country rule's; a retired rule frees its code | `rul_019_a_code_is_in_one_layer_at_a_time` | Passed |
| RUL-020: the installer retires a module rule, as its own event; the service's role cannot call that door; it refuses a business rule | `rul_020_the_installer_retires_a_rule_of_a_pack_s_layer` | Passed |
| M5's rules, M4's rules, follow-ups, approvals | `expression_rules`, `rules`, `follow_ups`, `approvals` | Passed |
| Every earlier case | `scripts/check` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo test -p ledger-gate --test rule_layers --test expression_rules --test rules
CARGO_INCREMENTAL=0 timeout 3500 verification/M7/T1a-rule-layers-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T1a-rule-layers.red.log` | Before the fix: the business's `rule.set` and `rule.retire` on a module rule's code are accepted (exit 0, where 5 is required); the installer takes a business rule's code |
| `evidence/T1a-rule-layers.green.log` | After: the six cases, and M5's and M4's rule tests |
| `evidence/T1a-rule-layers-mutations.red.log` | Six breaks, six caught |

## The tests were tested

Six breaks in `T1a-rule-layers-mutations.sh`, each caught:
- a rule of another layer may take a live rule's place;
- the table does not look at a new rule's layer;
- a business retires a rule of any layer;
- the installer's door retires a business rule;
- the installer's retiring has no event of its own;
- the service's role is given the installer's door.

## What self-verification found

- **The gap itself,** in a milestone closed and verified (M5). Its test of layers, RUL-004, showed that layers add and
  that a business cannot write a higher layer. It did not try the business's own commands on a higher layer's code.
- **The reference packs' first rules said the opposite of what was meant.** A rule's condition says when its effect
  applies; `lines.count() <= 50` with `refuse` would have refused every ordinary journal. Found on reading RUL-004,
  before any pack was installed.
- **"A trade pack that loosens" was first designed as a comparison of limits.** There is none in M5, and none is
  needed: layers add. What loosening really is, taking a higher layer's code, is what this task closes; the case
  PCK-007 and the reference pack `ref-trade-loose` now say so.
