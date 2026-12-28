# Verification report: M8, task 11: a business of one person

| | |
|---|---|
| Milestone | M8 |
| Task | A rule that asks for another person's approval, in a business where there is no other |
| Cases | GAT-031 to GAT-034; section 34 of the design |
| Date | 28 December 2026 |
| Base | ``c87b36e`` (main) |
| Verdict | **Done.** Red first on main's sources, every break caught, the shop's whole life runs, the whole check passes |

## What was wrong

A rule asks for **another** person's approval: neither who asked, nor the person an agent asked for. In a business of one nobody is left.
- **What the owner's agent asked waited for nobody:** a refund over the shop's limit, a large discount, a loss of stock. After seven days it expired.
- **The owner's own entry did too,** such as a journal over the online seller's pack's S$2,000.00. A pack's rule can't be loosened, so nothing helped but a second person.

## What it does now

- **What an agent asks is decided by its person where nobody else could:** nobody who may approve where it lands, and may run it within their own limits.
- **It is asked when it is decided.** As soon as a second person joins who could, the request is theirs, and the first is told who.
- **A person's own command goes through where nobody else may approve,** the answer warns with the rule's own words, and the event keeps `nobody_to_ask`.
- **Unchanged:** a rule that refuses, an effect this program doesn't know, what somebody may only propose, and an agent, which never approves.
- **An own command that waits for somebody who turns out not to be able to** is decided by who asked.
- **On the approval page,** where there is one and the person is enrolled: a key alone gets the link and decides nothing. Without a page it decides, and the answer says so.
- **The page, the list and `business describe` say it;** the event keeps `nobody_else`.
- **It loosens nothing below the owner:** the built-in owner is in every business, never disabled, never without the role. A test names both refusals.
- **Who may approve nothing is asked nothing** (core migration 0101): a request that lands in no shop, such as a new customer, named every active person.
- No new command, no new version of a pack: what is installed works at once.

## Evidence

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/alone.red.log` | 8 fail on main's sources |
| Green | `evidence/alone.green.log` | 2,716 pass, none fails |
| Breaks | `evidence/alone-breaks-*.red.log` | 19 of 19 caught |
| Older breaks | `evidence/alone-older-*.red.log` | those over the same lines, aimed anew: 15 of 15 caught |
| A shop's whole life | `evidence/alone-walk.green.log` | every step holds |
| The whole check | `evidence/alone-workspace.green.log` | `check: all passed`: 2,245 tests pass, none fails, 5 are ignored; 3,370 break anchors, each on one line |

## Older tests

An owner alone was held in `packs.rs`, `pack_online_seller.rs`, `m5_exit.rs` and where the simulator's small shop is replayed. Each has a manager now, who may approve. The manager of the small shop does nothing, so its
books must stay the same: what they should be comes from the simulated world, which this change doesn't touch, and the replay compares the real books with it at every day's end.

## A break that proved nothing

Without the first look at who proposed a request, somebody who may only propose is refused all the same, in other words: their permission doesn't run the command, and the owner, who is always there, could decide.
That permission has its own break, "one who may only propose the command decides it" in `M4/T6-expiry-propose-mutations.sh`, which was run again here. So the one made for that look was taken out.

The word of an agent has two locks: it is no person, and its own person is always one who may approve. The break opens both at once, as either alone changes nothing.

## Not done

- **A key can enrol anew:** whoever holds the owner's key can make a new sign-in link for the owner, open it, and decide on the page. The page keeps out an agent that errs, by itself or by a line in a customer's mail, not somebody who took the key.
- **The answer to a held command** names who may approve by their role, not whether their limit is enough. The list and the page name only who could.
- **An owner who takes a manager's role away, decides, and gives it back** isn't stopped. The three events stand in the history.
- **The page doesn't show what would happen now,** the result of a dry run beside the inputs.

## Run it again

```
scripts/capped cargo test -p ledger-gate --test alone --test import_apply
scripts/capped cargo test -p ledgerd --test approval_page who_is_alone
verification/M8/alone-mutations.sh     # exits 1 when every break is caught
```
