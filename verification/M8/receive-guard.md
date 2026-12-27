# Verification report: M8, fix: what goods cost is not moved unasked (Stock 1.3)

| | |
|---|---|
| Milestone | M8 |
| Task | A fix: the stock pack's rules judge what a receipt does to the cost of goods, as the sales pack's rule on goods sold under their cost stands on it |
| Cases | The tests below |
| Date | 26 December 2026 |
| Base | `e3a819d` (main, a platform's other files). The red run was taken on `a2b360e`, two merges before, the green run and the breaks on `9572f9e`, one before; the whole check on this base |
| Verdict | **Done.** Shown on the packs before the change. Every break was caught, 31 of 31. The whole check passed on this base: 2,029 tests of the ledger, 5 ignored, and 197 checks of the tools |

## What it is

**A clerk could make a sale under its cost pass by receiving goods first.** Since Sales 1.4 shoes that cost 26.00 can't be sold for 4.00
unasked. But staff may receive goods, and each receipt moves the average. In a practice shop on Stock 1.2, three receipts, each at just over half
of what the shoes cost until then, brought 26.00 down to 3.32 with nobody asked. The same three as lines of one receipt did it too.

## What was changed

- **Stock says two facts of a receipt for the rules.** `cost_moved`: how many times over or under what the goods cost until now, the
  farthest line of the paper. `first_cost`: how many of its goods moved before and never had a cost.
- **"Until now" is a cost the asker didn't type:** that of the last receipt somebody else made, or another person approved. An agent's
  receipts are its person's. Where nobody else ever received the goods, it is one's own first. Several lines of one article count as one, by their weight.
- **The pack 1.3 has the rules.** By staff or the back-office agent, a receipt beyond twice or under half waits for a person, and so does such a first cost.
  A manager and the owner are warned. By an agent, undoing a receipt, a count or a sale waits.
- **`cost_moved` is of the class `cost`:** staff are told in words that the cost is far, and no figure.
- An earlier install gets it with `ledgerd pack upgrade`. `docs/OPERATING.md` says what waits and what this doesn't stop.

## Every way a cost comes in

| Way | |
|---|---|
| `stock.receive` | The rules above |
| `stock.open`, by hand or by a file | Not for staff. Who may is warned |
| Pieces found, or counted over | Come in at the average, or the last receipt's cost: they move nothing |
| Goods back with a refund | At what they cost when they were sold |
| Goods there without a cost | The kernel refuses the receipt, for everybody: `stock open` gives the cost (`stock.no-cost-yet`, since M8) |
| A receipt undone | Is none: the one before it is the measure again. So undoing waits for an agent; staff have no right to it. That an undone receipt stayed the measure would keep a mistake for ever |
| A journal | Moves no goods once the stock pack is in |

## What it must do

| Promise | Tests (`ledgerd`, `receive_guard`) |
|---|---|
| half and twice pass, a cent beyond waits: staff, their agent, a manager's agent | `half_and_twice_pass_and_a_cent_beyond_waits`, `cheap_goods_are_judged_like_dear_ones` |
| small steps lead nowhere, in many receipts or in one | `halves_of_halves_wait`, `lines_of_one_receipt_are_no_steps`, `one_line_is_enough` |
| the measure is another's receipt, or one another person said yes to | `another_s_receipt_moves_the_point`, `a_yes_moves_the_point`, `a_yes_to_one_s_own_agent_moves_nothing`, `one_who_receives_alone_is_measured_by_their_first` |
| honest work goes on: prices that rise by and by | `honest_receipts_between_are_no_steps` |
| a receipt undone is none, and an agent undoes none | `a_receipt_undone_is_none`, `a_first_cost_undone_leaves_them_new`, `an_agent_undoes_no_receipt` |
| a first cost of goods that moved without one waits; new goods pass | `the_first_cost_of_goods_that_moved_before_waits`, `sold_out_they_still_have_a_cost` |
| a manager is warned, at an opening too | `a_manager_is_warned_beyond_the_bound`, `opened_far_from_its_cost_is_warned_of` |
| nobody learns a cost, or another shop's receipts, by it | `a_clerk_learns_no_cost_by_it`, `another_shop_s_receipt_counts_and_is_not_told` |
| the way round the till is shut, start to end | `the_way_round_the_till_is_shut` |
| an install on 1.2 gets it by the upgrade | `an_upgrade_from_1_2` |
| a receipt with no cost is not judged | `no_cost_comes_in_unjudged` |

## Evidence

- **Red** (`evidence/receive-guard.red.log`): 21 of 22 tests fail on the packs before the change. It is the fourth run; the first three showed faults
  of the tests themselves: a journal posted after the packs, a yes asked of staff, a sale of goods that weren't there.
- **One test's red proves nothing by itself:** in that run the test of a first cost stopped at the kernel's own refusal, before it came to the rule. Its proof
  are the breaks "a first cost passes" and "an agent gives a first cost".
- **Two tests were changed after the red run,** for faults of their own. `half_and_twice…` had three people in one shop, whose receipts are each other's
  measure. The test of a first cost was rewritten for the kernel's refusal, used one key twice, and in the first series of breaks let "an agent gives a
  first cost" through: it asked only a clerk's agent, whom the clerk's own role holds. It asks a manager's agent too now.
- **Green** (`evidence/receive-guard.green.log`): these 22, and 73 around them: the till's rules, the packs, the shipped roles, the set-up, the profiles, the two
  modules' own.
- **The whole check** (`evidence/receive-guard-workspace.green.log`): all passed.
- **Breaks** (`evidence/receive-guard-breaks.red.log`): 31 of 31 caught, in the third series, on the code as it is. In the second they were too; the query was made faster after it. One proves little: "an opening tells no fact" makes the pack itself fail to install.
- **The practice shop** from its set-up to its closing, brought up from Stock 1.0 to 1.3 on the way: 540 of 540 checks hold, and all 36 balances are the hand-made ones. No ordinary receipt in
  it was stopped. A draft run: pages in a browser and https weren't tried.

## How much time it takes

One receipt by staff, the middle of 40, in a debug build on two processors:

| | New shop | After 3,000 sales |
|---|---|---|
| Without the two facts (Stock 1.2) | 11 to 12 ms | 17 ms |
| With them, as first written | 13 ms | 40 ms |
| **With them now** (Stock 1.3) | 13 to 14 ms | 20 to 22 ms |

- **The first version read every booking of the shop for each receipt.** The database knew nothing of the tables yet and chose a bad way. The query now goes by key:
  9.6 ms became 0.6 ms. The green run was taken anew after it.
- The facts are worked out for each receipt, whichever version of the pack is installed. A shop that stays on 1.2 pays the same few milliseconds.
- Measured by a test that isn't kept, each row in a run of its own: a millisecond or two between the rows says nothing.

## Not done

- **One large receipt at half brings the cost to about half,** and nobody judges its quantity. Two clerks who receive by turns can go further.
- **The first cost of new goods** is whoever's receives them first.
- **A yes is to the whole paper,** also to a cost its words don't name.
- **A bound can be found by trying** (`--dry-run`): that tells a clerk about what goods cost.
- **One key for a whole shop:** then nobody is somebody else, and the first receipt stays the measure.

## Run it again

```
scripts/capped cargo test -p ledgerd --test receive_guard
verification/M8/receive-guard-mutations.sh     # exits 1 when every break is caught
```
