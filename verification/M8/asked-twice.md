# Verification report: M8, the same thing asked twice

| | |
|---|---|
| Milestone | M8 |
| Task | Who approves hears of what is like it; an agent's proposal is decided on the page |
| Cases | GAT-035 to GAT-037 |
| Date | 30 December 2026 |
| Base | ``e25cedb`` (main) |
| Verdict | **Done.** Red first on main's sources, every break caught, the shop's whole life runs, the whole check passes |

## What was wrong

A command sent again under another key is a second command. An agent that lost its answer, or two people who enter one sale, make two requests, and nobody said so: whoever decides alone confirmed one sale twice. And what an agent may only
propose could be approved with its person's stored key, which often lies on the same computer.

## What it does now

- **Like it** is the same command at the same place, for the same sum and the same goods, on the same day by the shop's clock. A command without goods goes by its inputs. How it is paid, a note, or a discount written otherwise don't count; two customers, two orders or two bank references are two things.
- **What still waits counts from any day.** What was undone, ran out or was taken back by its asker doesn't. A person's no to their own agent does.
- **An order rejected before** that stands in the next file again says who rejected it, and when.
- **It is said, and nothing is refused:** on the approval page under the sum, in `approval.get` and `approval.list`, and in the answer to who asks, with the command that takes the request back. If that look fails, the request is kept and the answer goes without.
- **A page that is open while one like it is booked** approves nothing yet: it is shown again, once, and the next press decides, whatever is booked in between: at a counter the same is sold every minute. That is judged under the lock of the booking, so of two presses in one second the second sees the first.
- **From ten booked on, one line stands for all:** "Like it 200 times the same day, last S-000812 today at 14:02".
- **A row of a file** is held without the look: the import names it by its number alone, and who decides reads the rest.
- **Everybody hears only of what they find anyway.** For a delivery or a loss, whose sum is a cost, the goods alone decide, for every reader the same.
- **What a person's own agent may only propose** is decided on the page where the person is enrolled; the answer to a key gives the link.

## Why the goods count, and not the sum alone

Measured by SQL on a made-up shop with 365,000 sales in two years, 500 a day, its prices in steps of S$5:

| Sales with one like it on the same day | all | S$150.00 and over |
|---|---:|---:|
| same command, place and sum | 97.8 % | 93.0 % |
| and the same goods | 2.8 % | 0.2 % |

The look itself, in the service's own role on that shop with 5,000 requests: 2.5 to 4.6 ms for a request, so 125 to 230 ms for a list with fifty waiting. It reads the papers of the request's day by their index; `an_old_shop_is_not_read_through_for_one_command` holds it to that. It is taken only for a request that waits. No migration.

The same test found an older one: the list of the rules, which a request is shown with, read every event of the shop up to the newest rule. It looks each rule's event up by its id now.

## Evidence

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/asked-twice.red.log` | 15 fail on main's sources |
| Green | `evidence/asked-twice.green.log` | 317 pass, none fails |
| Breaks | `evidence/asked-twice-breaks-*.red.log` | 38 of 38 caught |
| Older breaks | `evidence/asked-twice-older-*.red.log` | those over the condition that changed: 19 of 19 caught |
| A shop's whole life | `evidence/asked-twice-walk.green.log` | every step holds |
| The whole check | `evidence/asked-twice-workspace.green.log` | `check: all passed`: 2,471 tests pass, none fails, 6 are ignored; 3,883 break anchors, each on one line |

## Not done

- **An approval by `tql approval approve`** isn't sent back for one booked since: no page showed anything. `approval.get` says it beforehand.
- **An agent that books the same twice within its limits:** nobody is asked, so nobody reads.
- **The same thing by two commands** (a sale and an invoice) isn't compared, nor a paper that one side names by its number and the other by its key.
- **Who can read a request but no papers** still reads that it was approved after its paper was undone.
- **Who holds the person's key** need not ask at all. No page mends that; the manual says to keep it away from the agent.

## Run it again

```
cargo test -p ledger-gate --lib alike::
cargo test -p ledger-gate --test approval_list --test alone
cargo test -p ledgerd --test asked_twice --test approval_page
verification/M8/asked-twice-mutations.sh     # exits 1 when every break is caught
```
