# Verification report: M8: the agents sell, and an entry for another day waits

| | |
|---|---|
| Milestone | M8 |
| Task | What the first end-to-end run and the first real answers of an agent showed: agents in a shop with the packs |
| Cases | AGT-014, 015, 016, 018, 019, 020 (`docs/design/test-cases/phase-1-first-shop.md`), and the tests below |
| Date | 23 December 2026 |
| Base | `d534056` (main, a setting's value can be taken back) |
| Verdict | **Done.** The faults were shown first on the sources before the change. Every break was caught: 37 new, 64 older. The whole check passes. What is still open is under "Not done" |

## What was wrong

1. **An agent could not sell.** The design gives both agent roles their part of a shop's day (phase 1, section 8); no pack gave them the
   permission. Nor could anybody but the owner add a customer's consent, a note or a contact.
2. **An agent recorded today's sale in July.** It had its own idea of the date. The entry stood in a month long past, and no answer said so.
3. **An agent had to guess** how a sale is paid and taxed: `business describe` said nothing of either.
4. **A day that does not exist** (31 November) was answered as a fault to try again: a program does so for ever.
5. **Right answers scored as wrong:** the evaluation did not find a word that was set in bold.

## What was changed

- **The packs stock, sales and customers, version 1.1.** The assistant agent sells and quotes, and only proposes a refund or an exchange.
  The back-office agent also invoices, takes payments, refunds and does the day's stock work. The rules that hold staff's large
  discounts, refunds over S$150.00 and losses hold it too. It refunds and exchanges five times a day each. What undoes an invoice, a payment or a refund stays with people.
  Neither ever does more than its person may.
- **An agent's entry for another day than the business's today waits for its person,** on every install, beside whatever rule holds it.
  Where a rule asks for somebody else's approval, that stands. A page of an import is refused at once, not a request for each row.
- **Everybody is told the day in words** when it isn't today ("recorded for 9 July 2026, 166 days ago"), in a preview and on the approval page.
- **The day is the business's own,** whatever offset a time was written with. The rule on back-dated sales compared the date as written.
- **A day that does not exist is a wrong input,** for every command. **Rules that cannot be judged stop the command:** they were read as no rules.
- **`business describe`** says today's date, the ways to pay and the tax codes of a sale with their rates.
- **The skill:** a sale is one command; no price is made up; a refund that is refused or waits is not made by a journal.
- **The evaluation** knows the packs of a task's shop, the agent's role and the day of an entry; six new tasks.

## What a business may notice

- **An agent that keeps the books can pay money out by a journal,** past the limits on refunds. It could before; now that refunds have a
  limit it must be said. The limits guard against mistakes. `docs/OPERATING.md`, "What your agent may do", gives the rule that asks a
  person first. A test reads that line from the notes and runs it.
- An agent that enters yesterday's takings asks now: its person approves. Staff approve nothing, so what waits for a member of staff
  waits for a manager or the owner.
- The permissions come with version 1.1 of the packs: `ledgerd pack upgrade`. The day of an entry needs no pack.

## What it must do

| Promise | Tests |
|---|---|
| each agent does what its role may, and no more than its person | `agents_sell`: the first twelve tests |
| the upgrade from 1.0 brings the permissions | `an_upgrade_from_1_0_gives_the_agents_their_permissions` (`agents_sell`) |
| another day waits for the agent's person, and a rule's hold is not theirs to decide | `an_agent_s_sale_of_another_day_waits_for_its_person`, `a_rule_s_approval_is_not_given_by_the_agent_s_person` (`agents_sell`) |
| a new command's day is not forgotten | `every_date_of_a_command_is_known` (`agents_sell`) |
| the notes' rule does what they say | `an_agent_s_journal_pays_out_until_the_rule_of_the_notes_is_set` (`shop_from_nothing`) |
| the tasks score as their plays say | `every_task_scores_as_its_plays_say` (`agent_eval`) |

## Run it again

```
scripts/capped cargo build -p tql -p ledgerd -p ledger-sim     # the tests run the programs that are built
scripts/capped cargo test -p ledgerd --test agents_sell --test agent_eval --test agent_skill
verification/M8/agents-sell-mutations.sh         # exits 1 when every break is caught
verification/M8/other-day-mutations.sh
scripts/check
```

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/agent-sales.red.log` | on main's sources and skill, the packs 1.1 with what 1.0 says: 27 tests fail: `a_customer_s_phone_keeps_its_class`, `a_day_is_not_what_the_offset_makes_of_it`, `a_day_that_does_not_exist_is_invalid`, `a_page_of_today_stands_and_the_rest_waits_for_a_person`, `a_person_is_told_the_day`, `a_rule_s_approval_is_not_given_by_the_agent_s_person`, `a_shop_with_no_way_to_pay_is_told_so`, `a_task_s_packs_must_be_there`, `an_agent_records_a_sale_for_one_who_may`, `an_agent_s_file_of_another_day_is_refused_once`, `an_agent_s_sale_of_another_day_waits_for_its_person`, `an_impossible_day_does_not_open_the_gate_for_its_page`, `an_upgrade_from_1_0_gives_the_agents_their_permissions`, `every_example_is_answered_by_the_service`, `every_task_scores_as_its_plays_say`, `no_rule_takes_the_gate_s_own_codes`, `rules_that_cannot_be_judged_stop_the_command`, `the_assistant_agent_has_no_invoices_no_payouts_and_no_stock`, `the_assistant_agent_only_proposes_a_refund`, `the_back_office_agent_does_the_day_s_stock_work`, `the_back_office_agent_refunds_five_times_a_day`, `the_back_office_agent_works_within_the_limits`, `the_business_described_says_how_a_sale_is_paid_and_taxed`, `the_business_described_says_its_own_day`, `the_page_says_the_day_and_the_agents_person_decides`, `the_rules_of_the_architecture_are_there`, `who_serves_customers_may_keep_their_notes`. `every_date_of_a_command_is_known` is left out here: it names a list that main does not have, and the file would not compile |
| Green | `evidence/agent-sales.green.log` | 1,408 tests: every test of the service, the gate, the kernel, `ledger-control` and `ledger-sim` |
| Breaks | `evidence/agent-sales-agents-sell.red.log` | 20 of 20 caught: the packs, what a business says of its sales, the evaluation, the skill |
| Breaks | `evidence/agent-sales-other-day.red.log` | 17 of 17 caught: the day of an entry, and the rule of the notes. The first run had 18 and missed one: the query that counts the rows of other days passed over days that do not exist, but the plan makes such a row a fault before the query sees it. The filter did nothing, so it was taken out, its break with it; the green run and these breaks were made again after that. The other breaks ran before it |
| Older breaks | `evidence/agent-sales-older-1.red.log` to `-21.red.log` | the breaks of the packs, made in 1.1; those with new text; three scripts whole: 64, all caught |
| The whole check | `evidence/agent-sales-workspace.green.log` | `check: all passed`, on main: 1,698 tests pass, none fails, 1 is ignored; 2,335 break anchors, each on one line |

## Not done

- **Every limit is for one command.** Ten refunds of S$149 pass where one of S$1,490 waits, for staff; an agent is stopped at five a day.
  The notes' rule looks at each journal alone too. A bound on a day's sum needs a design of its own.
- **`payment.record` by the back-office agent has no limit:** a debt marked as paid that isn't. A business can set one.
- **Staff's exchanges have no limit** in the packs.
- **The known issues** lose the line on who can add customers and gain two, found on main while this was built: an erased customer's data
  stay in imported files and held requests, and a change made directly in the database isn't always found, not even one of money.
  `SECURITY.md` promised that it is; it now says what is true today. Neither is of this change; the fixes are next.
- **No scored run of a real model is in this report.** The plays show that the tasks score rightly, not how well a model does.
