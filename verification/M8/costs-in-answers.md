# Verification report: M8, fix: what goods cost is told only to who may read costs

| | |
|---|---|
| Milestone | M8 |
| Task | A fix: every answer of the ledger leaves out what goods cost for who may not read the class `cost` |
| Cases | The tests below |
| Date | 25 December 2026 |
| Base | `47a3bba` (main, two shops played by five people). The red run, the green one, the breaks and the times were taken on `b8f7e85`, three commits before; the whole check on this one |
| Verdict | **Done.** Shown on the sources before the change. Every break was caught, 32 of 32. The whole check passes |

## What it is

**A clerk who sold a pair of shoes was told what the shop had paid for it.** The class `cost` kept costs out of reports and
fields, but not out of the answers of commands. Whoever held a till's key read, with nothing more than their daily work,

- the cost of every line sold, returned or exchanged, and the value of the whole stock before and after;
- the average cost, after goods received, lost or counted;
- the cost of any goods without writing anything, by trying a loss (`--dry-run`) under a rule or a limit on an amount;
- the value of the stock, from a task of the nightly comparison.

So did the assistant agent, also over MCP. Found by reading the answers in a practice shop.

## What was changed

- **A command says which parts of its answer are of a class,** beside its inputs (`Handler::classed`), and the gate leaves them
  out at the one place an answer leaves it: a first answer, a dry run, one sent again, a file of commands, a decision, MCP.
- **It is judged now.** An answer sent again follows what its reader may read today. For an agent both it and its person must hold
  the class. If the classes can't be asked, costs are left out and the service's log says why.
- **What is left out leaves no trace,** and `describe` lists such parts under `left_out`.
- **A refusal says that it is over the limit or the bound, not by what.** The same for the reason kept with a request.
- **Events and tasks** are shown without costs; so is the cost somebody typed into a request that waits.
- **Nothing in the books changes.** Events, their hashes, entries and valuations are written as before, with every cost.
- `docs/OPERATING.md` says who is told costs, and what a program with a clerk's key no longer gets.

## What it must do

| Promise | Tests (`ledgerd`, `costs_in_answers`, unless named) |
|---|---|
| no command and no read tells a cost, or what follows from one, to staff, to their two agents, or to a role with every group and without the class | `nobody_without_the_class_is_told_a_cost` |
| a new command that the net doesn't work fails it | the same |
| who may read costs is told them | `who_may_read_costs_is_told_them` |
| an answer sent again is judged anew | `an_answer_sent_again_is_judged_anew` |
| an agent and its person must both read costs | `an_agent_and_its_person_must_both_read_costs` |
| a file of commands, and MCP | `a_file_of_commands_tells_no_cost`, `an_agent_over_mcp_is_told_no_cost` |
| a limit, a rule on an amount (done or only tried), the reason of a request | `a_refusal_over_a_limit_tells_no_cost`, `a_rule_on_an_amount_tells_no_cost`, `a_request_s_reason_tells_no_cost` |
| a task of the night, and a request in the events | `the_night_tells_staff_no_cost`, `a_held_receipt_in_the_events_tells_no_cost` |
| the page after a decision, and the customer's papers as text and PDF | `the_approval_page_tells_no_cost`, `a_paper_tells_no_cost` |
| `describe` says what is left out | `describe_says_what_is_left_out` |
| goods opened without a cost: the warning in words for its reader | `goods_without_a_cost_are_asked_for_and_then_given_one` (`shop_from_nothing`), unit tests in `classed.rs` |

The net sells, returns, loses, counts and receives goods at costs no price in the shop resembles, then searches every answer,
also as text, for each cost, its multiples, and the price with the cost added or taken away.

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/costs-in-answers.red.log` | on main's sources: 13 of 46 tests fail, 12 of the 14 in `costs_in_answers` and the one of goods opened without a cost |
| Green | `evidence/costs-in-answers.green.log` | 51 pass, 0 fail: the same 46 and the 5 unit tests in `classed.rs` |
| Breaks | `evidence/costs-in-answers-breaks.red.log` | 32 of 32 caught; the tests pass again after them |
| The whole check | `evidence/costs-in-answers-workspace.green.log` | `check: all passed`: 1,870 tests pass, none fails, 5 are ignored; 2720 break anchors, each on one line. One line of the new test file was written anew for the linter after the runs above, with the same meaning |

- **The two that pass before the change:** the approval page and the customer's papers told no cost. They are there so that it stays so;
  the page's break writes a cost into the page itself, to show that the test sees one.
- **One break went unnoticed at first:** that a warning alone is reason enough to ask what its reader may read. The only command that warns
  of a cost has costs in its result as well. A unit test holds it now.

- **On the main that came after,** the net asked at once for a command it didn't know, `grant.list`: it tells roles, and stands in the list of those
  without goods. And one test failed for nothing: a hash of the chain held the six digits it looked for. A figure counts only where it stands as one
  now (`a_figure_in_a_hash_is_none`). With both, on `848d08b`: 1,877 tests pass, none fails, 5 are ignored; 535 of 535 checks hold in a practice shop.

## What it costs

One more question to the database for each answer that holds a cost. 300 sales each by the owner, a clerk and the clerk's agent,
through the gate, in a build for tests, twice with the change and twice without, on two CPUs of a machine that others used too:

| Median of a sale | Owner | Clerk | Clerk's agent |
|---|---|---|---|
| with, first and second time | 12.3 and 12.1 ms | 12.8 and 12.5 ms | 12.8 and 12.6 ms |
| without, first and second time | 11.0 and 11.7 ms | 11.4 and 12.2 ms | 11.6 and 12.1 ms |

So between 0.3 and 1.5 ms more for a sale. The two runs without the change differ by up to 0.8 ms among themselves: the size
is right, the figure is not exact. This was measured with a test of its own that is not kept in the repository.

## Not done

- **Whoever reads the journal can work out costs.** Decided: the books stay whole for who holds `group:journal-read`, so
  `document get` and the page of goods received show them there. A role that should only print invoices needs that group today.
- **A limit on an amount still tells about what a piece costs** to who tries more and more pieces until it holds. `docs/OPERATING.md`
  says to give staff a number a day, not a limit in money on what is lost.
- **Who decides on a request sees all of it,** the typed cost too: they must see what they decide.
- **A database that fails between the command and the question for the classes** was not tried end to end; that no class known means no
  costs is held by the unit test.

## Run it again

```
scripts/capped cargo build -p ledgerd -p tql
scripts/capped cargo test -p ledger-gate --lib classed
scripts/capped cargo test -p ledgerd --test costs_in_answers --test shop_from_nothing
verification/M8/costs-in-answers-mutations.sh     # exits 1 when every break is caught
```
