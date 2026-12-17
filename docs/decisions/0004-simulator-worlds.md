# 0004. The simulator's worlds: a hand-worked first day, a seed from the second, and a world that checks itself

| | |
|---|---|
| Date | 24 November 2026 |
| Status | Decided. Written with the code of work package P0-03, second task, not before it: see "A note on order" |
| Concerns | Work package P0-03; `../VERIFICATION.md`, section 4; `../design/test-cases/phase-0-foundation.md`, section 2 |

## Decision

- **A world** is a set-up (units, accounts, items, people), a list of commands in time order, the outcome each
  command must have, and the answer key at the end of every business day.
- **The first day of each tiny world is worked by hand** and is the same for every seed. So one day of each world
  has figures a person has checked, and the day used by the first end-to-end case (W1-001) never moves.
  **From the second day the seed decides.** The same seed always gives the same world.
- **A world checks itself.** While it is built, every command is replayed against the answer key. A command that
  must be recorded and that the answer key refuses, a planted refusal the answer key would accept, a refusal for
  another rule than the one named, and a refusal that is not a planted case: each is a fault of the world, and no
  world is produced.
- **Every refusal in a world is a planted case**, listed with its position and its right outcome. A planted case
  may also be one that must be recorded, when it sits exactly on an edge.
- **The calendar is the simulator's own code.** A day ends at midnight by the business's clock. The offset from
  Greenwich is fixed; the two markets of version 1 do not change their clocks. No time library is added.
- **The kernel's rule against going below zero is called `account.no-negative`.** The design first named it after
  stock. The goods-free world showed that the same rule refuses taking more leave than is left, and the kernel
  knows no trade.
- **A command in a world is neutral text for now**: who, when, which command, which lines. Turning it into the
  arguments of the command line belongs to the milestone that builds the command line, where case SIM-006 checks
  every generated command against the service's own contracts.

## Dependencies added

None.

## Consequences

- A generator that drifts from the answer key cannot produce a world silently; it fails where it drifts.
- A place that changes its clocks in summer needs a calendar with rules for it. That is added when such a market
  is, with its own cases.
- The set-up holds what journals need. Actors with roles, dimensions, rules, limits, custom fields and the rate
  table join it with the milestones that use them.

## A note on order

The development rules ask for a decision record before the code it concerns. This one was written with the code,
in the same change, after the tests. The decisions were made while writing the tests.
