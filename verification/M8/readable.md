# Verification report: M8: a rule says itself in a person's words

| | |
|---|---|
| Milestone | M8 |
| Task | what an owner reads before pressing Approve, and a role granted without a unit |
| Cases | the tests below |
| Date | 25 December 2026 |
| Base | `db6145c` (main, an invoice, a receipt and a refund for every shop) |
| Verdict | **Done.** Red first on main's sources, every break caught, the whole check passes |

## What was wrong

1. **A held request was told in a program's words:** "for some line, the line's discount times 100 is over the line's quantity times ...";
   "true, so it needs approval"; "the date is under the today". Right, and nobody who runs a shop would read it.
2. **A role granted without a unit said nothing.** One that works in units then works nowhere, and the person finds out at the first sale.

## What was changed (registry m8.14, no migration)

- **`rule.set` and a pack's rule take `words`:** one sentence on one line, at most 160 characters. It is kept with the event that set the rule, so
  it is in the audit chain, a company profile hands it on, and a rule set again without words has none.
- **It stands first** in the held answer, on the approval page, in `approval get`, `approval list`, `rule list`, `describe`, `business describe`
  and what an agent's tools say.
- **What the rule does stays in reach:** `worked_out` in `rule list`, `approval list` and `approval get` (its new `held_by`; its `rules` stay the codes); on the page under the sentence, closed,
  "The rule, word for word". A sentence can say less than its rule does, and whoever approves can look.
- **The sentence is data:** inside a message it stands in quotation marks it cannot end. Control characters, line separators and marks that turn
  the direction of writing are refused.
- **A rule that cannot be judged** refuses and says why, as before, not its sentence.
- **Worked-out words:** days are before and after, not under and over; "today", "always", "never".
- **`role grant` warns** (`grant.no-unit`), in a preview too, when the role works in units and none is given, with the units to choose from.

## The packs' sentences, against their conditions (read by hand)

| Rule | Condition | Sentence |
|---|---|---|
| `sale-discount-limit`, `invoice-`, `quote-` | a line's discount x 100 over quantity x price x 20, or the order's x 100 over the lines' sum x 20 | a discount of more than 20 % on a line or on the whole sale (invoice, quote) |
| `refund-limit` | the payments' sum over 150.00 | a refund that pays out more than 150.00 |
| `exchange-limit` | the payments' sum under -150.00 | an exchange that gives back more than 150.00 |
| `sale-back-dated` | the day before today | a sale of an earlier day |
| `stock-needs-approval` | always, for staff and the back-office agent, on what writes stock off or posts a count | stock written off, or a count posted, by staff or an agent |
| `online-seller.journal.limit` | SGD, over 2000.00 | a journal of more than S$2,000.00 |
| the reference packs' | SGD, over 5000.00, 9000.00, 3000.00; more than 50 lines, more than 20 | the same figures |

Sales 1.3, Stock 1.2 and Online seller 1.1 differ from the version before by the sentences only; a test holds that.

## What it must do

| Promise | Tests |
|---|---|
| the sentence first wherever a rule is told, what it does beside it | `a_rule_s_sentence_stands_first_wherever_it_is_told`, `every_kind_and_effect_of_rule_takes_a_sentence` |
| set again without words: none | `a_rule_set_again_without_words_loses_its_sentence` |
| one rule with a sentence beside one without | `a_rule_without_a_sentence_beside_one_with_it` |
| a rule that cannot be judged says so | `a_rule_that_cannot_be_judged_says_so_and_not_its_sentence` |
| one line, at most 160 characters | `a_sentence_is_one_line_of_at_most_160_characters` |
| data inside a message | `a_sentence_stays_within_its_quotation_marks` |
| the page holds both, the second closed | `the_page_says_the_rules_sentence` |
| every rule of our packs, with its condition's figures, and nothing else changed | `pack_rule_words.rs` |
| days, always and never | `days_are_said_as_days`, `a_condition_about_today_and_one_that_always_holds_read_as_english` |
| a grant that works nowhere | `a_role_given_without_a_unit_warns_and_names_the_units` |

## Not done

- **A permission for units added later** to a role somebody already holds without one: nothing is said.
- **The figures of a business's own sentence** are not checked against its condition; those of our packs are, by a test and by hand.
- **Report pages** still have a program's heads and figures.

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/readable.red.log` | on main's sources and packs: 14 tests fail |
| Green | `evidence/readable.green.log` | 1,479 tests: every test of the expressions, the gate, the controls, the services, the service and `tql` |
| Breaks | `evidence/readable-breaks.red.log` | 22 of 22 caught |
| Older breaks | `evidence/readable-older-1.red.log` to `-3.red.log` | 40 of 40 caught: the language, its values and the rules, each series whole |
| The whole check | `evidence/readable-workspace.green.log` | `check: all passed`, on main: 1,803 tests pass, none fails, 5 are ignored; 2,570 break anchors, each on one line |

**One break was missed at first and taken out:** a blank sentence let through. The code had a check of its own for it that never came to be asked, as
the gate refuses a blank text in any command. That check went too, and green and every break ran again on the code without it. The test that a
blank sentence is refused stays.

**An older break had been dead since the agents' sales work, and this change's series found it:** "today is used, not the command's date"
(M5, task 6). The line it aimed at had moved into the gate; the same words stood only in a helper of the unit tests, so the break changed nothing that
runs. It aims at the gate's own line now and is caught. `scripts/check-break-anchors` refuses a text behind `#[cfg(test)]` from here on (case
BLD-024); it named this one and no other. `evidence/readable-anchors.red.log`: the case's tests on main's tool, three fail.

## Run it again

```
scripts/capped cargo build -p tql -p ledgerd     # the tests run the programs that are built
scripts/capped cargo test -p ledger-gate --test rule_sentences
scripts/capped cargo test -p ledgerd --test pack_rule_words --test approval_page
verification/M8/readable-mutations.sh            # exits 1 when every break is caught
scripts/check
```
