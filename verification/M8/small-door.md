# Verification report: M8, task T14a: the small door for agents

| | |
|---|---|
| Milestone | M8 |
| Task | T14a, `docs/design/m8-shop-track.md`, section 29 (decision 0019, point 3) |
| Cases | AGT-021, AGT-022 |
| Date | 26 December 2026 |
| Base | `bab5234` (main, what a tax return is made of). Red and green were taken on `1aad648`, three commits before; the breaks and the whole check on this one |
| Verdict | **Done.** Red first, every break caught, the whole check passes |

## What it is

**An agent that connected was told every command of the ledger, whatever it might do,** and carried that through each talk. Now:

- **`/mcp/compact` has three tools,** the same for everybody: which commands there are, what one asks for, run it.
- **Both doors tell only what the key may use,** by the reading of grants that judges a call, and what somebody may do with a request of their own.
- **What only a person does is told to no agent:** an approval, a key made or taken back. `business describe` said so of all three before.
- **An agent whose shop is not its person's is told that together they reach nothing.** It looked like one that worked, and every sale was refused.

| `tools/list` in a shop with its packs | Tools | Characters |
|---|---|---|
| `/mcp`, before, for everybody | 166 | 198,000, in a practice shop on 25 December |
| `/mcp`, the owner | 139 | 151,866 |
| `/mcp`, a clerk's assistant agent | 34 | 31,839 |
| `/mcp/compact`, anybody | 3 | 1,795 |

## What it must do

Section 29.2 names each promise and its test. The one that carries the rest: `the_list_and_the_gate_agree` asks the gate for every command and read, as
the owner, a manager, a clerk, an accountant, somebody without a role, two clerks of one shop, and the agents of each, and holds the list to its answers.

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/small-door.red.log` | on main's sources: all 10 tests of the small door fail, and the older one that listed every command to everybody |
| Green | `evidence/small-door.green.log` | 106 pass: 56 of who may do what, 31 of the program itself, 10 of the small door, 8 of the other, 1 of `business describe` |
| Breaks | `evidence/small-door-breaks.red.log` | 31 of 31 caught. In the first run two were not: one guard was needless and is gone, one test was wanted and is there |
| The whole check | `evidence/small-door-workspace.green.log` | `check: all passed`, on main: 1,908 tests pass, none fails, 5 are ignored; 2,817 break anchors, each on one line. The practice shop: 540 of 540 |

- **Two faults of the draft were found by a second person before it was built:** agents were told of making and taking back keys, which no agent may ever do; and
  a command was hidden where an agent's permission and its person's are narrowed differently, though the gate takes what both allow.
- **One by the tests:** that an agent reaches nowhere was not seen at first, as everybody's right to their own keys reaches everywhere.

- **The practice shop's run failed once where nothing was wrong with this:** its check of a reorder point leaned on the service not having read the bag's last
  move yet. The nightly look at every point is asked now as well.

## Not done

- **It knows no places.** What is told may be refused at a shop out of reach: `the_list_and_the_gate_agree` tells that refusal apart by its words.
- **Words are looked for as they are written** in a command's name and in what it does: "discount" finds nothing. The answer then names the areas.
- **A client that asks for the tools once** keeps the old list at `/mcp` after its rights change; OPERATING says to connect it anew.
- **No agent program was tried at the new door yet.** The evaluation's runs use `/mcp` and `tql`; the small one joins them with the agent's plugin.

## Run it again

```
scripts/capped cargo build -p ledgerd -p tql
scripts/capped cargo test -p ledgerd --bin ledgerd --test small_door --test mcp
scripts/capped cargo test -p ledger-control --lib may_run
verification/M8/small-door-mutations.sh     # exits 1 when every break is caught
```
