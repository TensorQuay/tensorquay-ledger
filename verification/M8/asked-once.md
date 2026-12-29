# Verification report: M8: a price that moved is asked about once, also where only the owner may say yes

| | |
|---|---|
| Milestone | M8 |
| Task | An owner alone was asked about the same price at every delivery |
| Cases | STK-048 |
| Date | 30 December 2026 |
| Base | ``a634a07`` (main) |
| Verdict | PASS |

## What was wrong

Goods received by an agent or by staff at under half or over twice what they cost until now wait for a person. "Until now" is the last cost that another person typed or approved, so that nobody walks a cost down in small steps. In a business
where nobody else may say yes there is no such person: the point stayed at the owner's very first receipt. Beans opened at 8.00 that cost 17.00 for good were asked about at every delivery, for ever, and a question that always comes is answered without reading.

## What it does now

Where nobody else may say yes, the owner's own yes to their agent counts, in a business of one or with staff who may not approve. The gate already writes into an event that the person who asked and the one who decided are the same, as nobody else in the business may decide. `mod_stock.cost_until_now` counts such a yes to a cost as it counts another person's: asked once,
and the new price is the known one until it moves again by as much.

- **Never who asks writes the mark:** the gate does, and beside anybody else who may decide it refuses the owner's yes to their own agent.
- **A yes to something else,** as to a large delivery by a rule of the owner's own, says nothing about the cost.
- **A delivery that passes unasked** moves nothing for the agent, as before: small steps lead nowhere.

## Evidence

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/asked-once.red.log` | 3 fail on main's sources |
| Green | `evidence/asked-once.green.log` | 106 pass, none fails |
| Breaks | `evidence/asked-once-breaks-*.red.log` | 3 of 3 caught |
| Older breaks | `evidence/asked-once-older-*.red.log` | those over the function that is restated: 32 of 32 caught |
| A shop's whole life | `evidence/asked-once-walk.green.log` | every step holds |
| The whole check | `evidence/asked-once-workspace.green.log` | `check: all passed`: 2,444 tests pass, none fails, 6 are ignored; 3,845 break anchors, each on one line |

## Not done

- **The owner's own receipt, typed by hand,** is told ("far from what they cost until now"), not held. It has no yes, so it is told each time, and it moves nothing for the agent.
- **A yes from before this version** may lack the gate's mark, and nobody can add it. Such a price is asked about once more after the upgrade.

## Run it again

```
cargo test -p ledgerd --test receive_guard
verification/M8/asked-once-mutations.sh     # exits 1 when every break is caught
```
