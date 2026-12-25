# Verification report: M8: a held request is recorded on the day it was asked

| | |
|---|---|
| Milestone | M8 |
| Task | what a request stands on when somebody approves it days later |
| Cases | the tests below (`crates/ledgerd/tests/agents_sell.rs`, `dated_commands.rs`) |
| Date | 25 December 2026 |
| Base | `d677978` (main, with the end-to-end run); red, green and the breaks ran on `4c3d4c8`, with the same crates, migrations and packs |
| Verdict | **Done.** Red first on main's sources, every break caught, the whole check passes |

## What was wrong

1. **What was approved later stood on the wrong day.** A refund asked on Monday and approved on Wednesday was recorded on Wednesday, in the
   takings, the tax and the stock of a day on which nothing was given back.
2. **Waiting made a sale back-dated.** One that named its day and was held for its discount was held again the next day, by the rule on
   back-dated sales.

## What was changed (the gate; no migration, nothing new is stored)

- **An approved command gets the moment its request was made,** where it takes a day (`effective_at`) and the request named none.
- **Who asks is told the day** (`recorded_for`); the page, `approval list` and `approval get` say it while the request waits.
- **The event says whose word the day is:** `recorded_for` and `because` in its result, only where the gate gave the day.
- **Rules about today** judge an approval by the day it was asked.
- **Each command says what its day dates,** an entry or a record: a test over all commands asks it of a new one.

| A command that | Stands on |
|---|---|
| takes a day and records what happened (a sale, a refund, an exchange, a journal, a reversal, opening stock) | the day it was asked, or the day it named |
| changes a record (an item, a customer, a party) | its approval: kept to the day it was asked, it would lie behind a change made since |
| takes no day (an invoice, a payment, a stock adjustment) | its approval; the page and the answer say when it was asked |

## What it must do

| Promise | Tests |
|---|---|
| the day it was asked, said before, after and in the event | `a_request_is_recorded_on_the_day_it_was_asked` |
| waiting makes no back-dated sale | `waiting_makes_no_back_dated_sale` |
| a day that was named stays | `a_day_that_was_named_stays` |
| a change of a record holds from its approval | `a_change_of_a_record_holds_from_its_approval` |
| a command without a day says where it stands, on the page too | `a_command_without_a_day_says_where_it_stands`, `one_asked_earlier_says_so_above_what_was_sent` |
| the stock is asked at the approval | `the_stock_is_asked_when_it_is_approved` |
| every command with a day says what it dates | `every_command_with_a_day_says_what_it_dates` |

## Not done

- **A stock adjustment with a day of its own:** goods lost on Monday and written off by an approval on Wednesday stand on Wednesday.
- **A closed period:** the Ledger has none yet, so nothing is tested for a request that waited past one.

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/asked-day.red.log` | on main's sources: 3 tests fail |
| Green | `evidence/asked-day.green.log` | 1,419 tests: every test of the controls, the gate, the services, `tql` and the service |
| Breaks | `evidence/asked-day-breaks.red.log` | 11 of 11 caught |
| Older breaks | `evidence/asked-day-older-1.red.log` to `-6.red.log` | 6 of 6 caught: the day an agent names, approvals and what a request says of its rules, those near the changed lines |
| A shop's whole life | `evidence/asked-day-shop.green.log` | the end-to-end run in a practice shop on this build: 526 of 526 |
| The whole check | `evidence/asked-day-workspace.green.log` | `check: all passed`, on main: 1,814 tests pass, none fails, 5 are ignored; 2,599 break anchors, each on one line |

**What red doesn't show:** `waiting_makes_no_back_dated_sale` passes on main. A test cannot wait a day; it moves the moment of the request back, and on
main that moment is not looked at. That a sale naming its day was held a second time there was read in the code. The break of it is caught.

**One break was missed at first:** the page keeping to itself that a request was asked earlier. The gate's answer was tested, the page's line was not. Its test
(`one_asked_earlier_says_so_above_what_was_sent`) came after red and green had run; all breaks ran again with it, and the whole check has it.

## Run it again

```
scripts/capped cargo build -p tql -p ledgerd     # the tests run the programs that are built
scripts/capped cargo test -p ledgerd --test agents_sell --test approval_page --test dated_commands
verification/M8/asked-day-mutations.sh           # exits 1 when every break is caught
scripts/check
```
