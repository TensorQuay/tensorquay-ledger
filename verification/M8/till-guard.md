# Verification report: M8, fix: what a shop gives away is judged, not what leaves the drawer (Sales 1.4)

| | |
|---|---|
| Milestone | M8 |
| Task | A fix: the sales pack's rules judge what a paper gives back in all, which way money goes, and goods sold under what they cost |
| Cases | The tests below |
| Date | 26 December 2026 |
| Base | `d0c73c9` (main, a small door for agents). The red run was taken on `1aad648`, the green and the breaks on the base; the times on `bab5234`, one commit before |
| Verdict | **Done.** Shown on the sources before the change. Every break was caught, 51 of 51. The whole check passes |

## What it is

**A clerk could give away far more than the 150.00 above which a person is asked.** The rules of Sales 1.3 looked at one command and at the
money it paid out. So nobody was asked when somebody with a till's key

- credited an unpaid invoice of any size, or voided it: no money left the drawer;
- gave one sale back in halves, or through a chain of exchanges, each part under the bound;
- paid out in cash what had come in by card;
- paid the money back and left the goods out;
- sold shoes for 1.00;
- or, as an agent, undid a whole sale with `event reverse`, which is a journal's command.

Found by working as a clerk in practice shops, and by a second reader who tried to get round the first version.

## What was changed

- **A command can say facts of its own for the rules** (`Handler::facts` and `known`): worked out by its module once it has run, before
  anything is kept. They stand beside the inputs in a rule's condition; `tql describe` lists them under `facts`.
- **Sales says four:** `given_back` (over all refunds and exchanges of the paper, credited or paid), `other_way`, `goods_not_back` and
  `under_cost`. The journal says one, `undoes_trade`.
- **The pack 1.4 has rules on them,** and 20 a day for each person of a refund, an exchange, a void and what undoes them. A manager and the
  owner are warned with the figure, not stopped.
- **`under_cost` is of the class `cost`:** who may not read costs is told in words that goods go for less than they cost, and no figure, in
  the hold, the request, the list of events and a warning.
- **A request says in words what the paper has given back before,** so that a clerk with 5.00 in hand understands why it waits.
- **An upgrade from 1.3** brings the rules and takes no command away. `docs/OPERATING.md` says what waits, for whom, and what to do in a sale.

## What it must do

| Promise | Tests (`ledgerd`, `till_guard`, unless named) |
|---|---|
| a credit counts like money paid back; so does a void | `a_credit_is_judged_like_money_back`, `a_void_is_a_credit` |
| all that one paper gives back counts together, over exchanges too | `two_halves_are_one`, `a_chain_of_exchanges_is_one_paper` |
| what was undone was never given | `undone_and_given_again` |
| money goes back the way it came, of a sale, an exchange and an invoice | `money_goes_back_the_way_it_came`, `an_exchange_does_not_wash_the_way`, `an_invoice_s_payments_are_its_ways` |
| money without the goods waits over 20.00 | `a_refund_that_keeps_the_goods` |
| goods under their cost wait, to the cent, in each kind of paper; where no cost is known nothing is said | `under_its_cost`, `under_cost_every_way`, `no_cost_says_nothing` |
| a line's discount and its share of the order's are one; an exchange's is judged | `the_discounts_together`, `an_exchange_has_its_discount_judged` |
| a number a day, shared with one's agent | `staff_have_a_number_a_day`, `voids_have_a_number_a_day`, `undoing_has_a_number_a_day`, `a_clerk_and_their_agent_share_the_number` |
| an agent undoes no trade alone, however it names the paper; its own journal it does | `an_agent_undoes_no_sale` |
| a manager is told and decides | `a_manager_is_warned_not_stopped`, `who_decides_reads_the_loss` |
| nobody without the class learns the loss | `a_clerk_learns_no_cost`, `who_decides_reads_the_loss` |
| the words say the whole, and `describe` the facts | `the_words_say_the_whole`, `describe_lists_the_facts` |
| an earlier install gets it | `an_upgrade_from_1_3` |
| a new line in a sale's entry is not taken for a way of paying | `what_a_sale_s_entry_holds` |
| a fact has a name no input has | `a_fact_is_named_once` (`ledger-gate`, `modules`) |

Each bound is tried at the cent and one over it.

## Red, green, breaks

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/till-guard.red.log` | on main's sources: 24 of 26 tests fail, each for want of the change |
| Green | `evidence/till-guard.green.log` | 273 pass, 0 fail: the 27 of `till_guard`, those of sales, invoices, refunds, costs, agents and the approval page, and the gate's `approval_list` and `modules` |
| Breaks | `evidence/till-guard-breaks.red.log` | 51 of 51 caught; the tests pass again after them |
| The whole check | `evidence/till-guard-workspace.green.log` | `check: all passed`: 1,936 tests pass, none fails, 5 are ignored; 2,868 break anchors, each on one line |

- **Two pass before the change:** `no_cost_says_nothing` holds that the rule is not too strict, which only a break can show; and
  `a_figure_in_a_time_is_none` is of the tests' own search.
- **`what_a_sale_s_entry_holds` was written after the red run;** its break shows that it holds something.
- **Three breaks of the first series went unnoticed,** and the code was right in each: the loss in the list of events, and in a warning, read by
  somebody who may not read costs; and a journal's number typed in small letters. Each has its test now. A fourth broke a case that cannot
  come up, as an unknown name is refused before the rule is asked; it was taken out.
- **The first whole check failed** in one test that reads each pack's newest version, `pack_rule_words`: it looked for the condition of 1.3 in the
  rule for exchanges. The rule's sentence was right. The test knows 1.4 now, with three rules more that name a figure.
- **The end-to-end practice** takes the newest packs, so it ran on Sales 1.4: 540 of 540 checks hold.

## What it costs

300 sales by staff; 50 refunds of a plain sale and 50 at the end of 20 exchanges, tried by the manager (`--dry-run`: worked out whole, nothing kept). Through
the gate, in a build for tests, twice with the change and twice without (1.3, no facts asked), on two CPUs of a machine that others used heavily:

| Median | A sale | A refund | A refund after 20 exchanges |
|---|---|---|---|
| with, first and second time | 13.9 and 13.2 ms | 11.8 and 11.3 ms | 13.0 and 15.1 ms |
| without, first and second time | 13.7 and 12.1 ms | 9.5 and 9.8 ms | 10.7 and 9.4 ms |

So about 1 ms more for a sale or less, about 2 ms for a refund, and 2 to 6 ms for one at the end of a long chain. The runs differ among themselves by up to
2 ms: the size is right, the figures are not exact. This was measured with a test that is not kept in the repository.

## Not done

- **Who receives goods can move their cost.** Staff may receive; many pairs at 0.01 bring the average down, and then nothing is under its
  cost. It is to be mended in the stock pack; `docs/OPERATING.md` says to look at the receipts of staff until then.
- **Prices can be tried** with dry runs until a sale no longer waits: that tells about what a piece costs.
- **A sum a day** is not judged, only a number of papers a day: 20 refunds of 150.00 pass.
- **An invoice whose payment was booked by a journal** has no way it was paid by, so each refund of it in money, by staff, waits.
- **The rounding of cash,** when it comes, adds a line to a sale's entry: `what_a_sale_s_entry_holds` will fail until it is said what that line is.

## Run it again

```
scripts/capped cargo build -p ledgerd -p tql
scripts/capped cargo test -p ledgerd --test till_guard
scripts/capped cargo test -p ledger-gate --test approval_list --test modules
verification/M8/till-guard-mutations.sh     # exits 1 when every break is caught
```
