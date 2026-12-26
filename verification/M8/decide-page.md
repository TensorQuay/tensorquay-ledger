# Verification report: M8: what a request comes to, and who can decide it

| | |
|---|---|
| Milestone | M8 |
| Task | the approval page and the connect page, as a person reads them on a phone |
| Cases | APR-017, CON-005 (`crates/ledgerd/tests/approval_page.rs`) |
| Date | 26 December 2026 |
| Base | `5b0ad2f` (main). Red, green and the whole check ran on it, the breaks on `e3a819d`: main has changed one line since in a file of this change, the registry's number |
| Verdict | **Done.** Red first on main's sources, every break caught, the whole check passes |

## What was wrong

Seen by playing the owner and a clerk on a phone:

- the page of a request showed the inputs as a program has them, amounts in cents among them; the discount had to be worked out by whoever read it;
- the button Approve stood there also for who may not approve, and refused when it was pressed;
- the connect page asked for the agent's code to be typed, made a second key when a form was sent again, and ended a key at the first press.

## What was changed

- **First what it comes to:** "S$19.00 for goods of S$59.00: S$40.00 off, 68 %", with "tax added" where it is added to the prices, "S$10.00 for shipping" where some was paid, "given back" for a refund, and of several
  lines the one with the most off. It is the amount kept when the request was asked, not worked out anew. No figure where the goods' cost would be in it.
- **Then why it waits,** in one form for a business's rule and the ledger's own, and whose words the inputs are: an agent's are marked as the agent's.
- **The inputs in the order and words a person uses,** the customer by name for who may read it, each such reading kept. The request as it was sent stands at the end, closed.
- **Only the buttons that work for who reads,** by the gate's own judgement; else who can approve it. One's own request can be taken back.
- **Connect:** a choice of one's agents; one form makes one key; before a key ends the page says whose it is, what stops with it and who gives a new one.

## What it must do

| Promise | Tests |
|---|---|
| what it comes to, who can decide, no cost, no name for who may not read it | `the_page_says_what_a_sale_comes_to_and_who_can_approve_it` |
| the figures: discounts, tax on top, the line with the most off, shares never 0 or 100 where they aren't | five of the gate's own (`said.rs`) |
| what stands where, each amount once, whose words, the buttons, a request past its time | six of the page's own (`page.rs`) |
| an agent is chosen; one form makes one key; what stops is said before a key ends | `which_agent_is_a_choice`, `what_stops_is_said_before_a_key_ends`, and the older tests of connect |

## Looked at

At 390 px in a practice shop, by who made it and by somebody who didn't: a sale of yesterday by an agent, a discount, a loss, an invoice with 40 lines and a long name, two reasons at once, a refund, a
clerk's own request, connect with two agents, the question before a key ends, a new key. None is wider than the screen, at 360 px neither.

## Not done

- **A loss says no sum,** as it is the goods' cost: who may read costs could be told it.
- **What it says of the customer** is their name, not what is known of them.
- **No install was made with this build:** its browser's checks at 360 px, the same words of the page in them, were not run.

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/decide-page.red.log` | the service's tests on main's sources: 6 fail. The page's and the gate's own tests stand in the sources they test and are not in it: their proof are the breaks |
| Green | `evidence/decide-page.green.log` | they pass, with the other tests of the pages, the keys and the agents |
| Breaks | `evidence/decide-page-breaks.red.log` | 36 of 36 caught. A first series, on an earlier main, caught 32 of 33: no test saw the day explained a second time. The test was mended, and all were run again by the tests that had caught them |
| Older breaks | `evidence/decide-page-older-1.red.log` to `-3` | those of the phone's page and of connect, all; and the one of the list that is aimed at the new code |
| The whole check | `evidence/decide-page-workspace.green.log` | `check: all passed`, on main: 2,054 tests pass, none fails, 5 are ignored; 3,088 break anchors, each on one line |

## Run it again

```
cargo test -p ledgerd --test approval_page
verification/M8/decide-page-mutations.sh        # exits 1 when every break is caught
```
