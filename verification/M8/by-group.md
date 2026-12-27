# Verification report: M8: a command taken away from a role that has it by its group

| | |
|---|---|
| Milestone | M8 |
| Task | taking a command away does it, or says why not and how |
| Date | 28 December 2026 |
| Base | ``603b94d`` (main) |
| Verdict | **Done.** Red first on main's sources, every break caught, the shop's whole life runs, the whole check passes |

## What was wrong

An owner takes `stock.adjust` away from the staff, who have it by the group `stock-losses`. The answer was good, and nothing had changed: a role's permissions add up, and the group still let the command through. The same with a name
that doesn't exist. And a limit set on one command did nothing beside a group without one, unsaid.

## What it does now

- **Refused** (`permission.by-group`) where nothing would change, naming the group. Under `instead` stand the commands that do it, in their order: every other command and read of the group, with the scope, the limits and the inputs the group had; then the group
  away; last the command itself, so that the history says what was taken away. A limit in money is given only where money moves. `tql` prints them at a terminal too, a line each.
- **From everything** (`group:*`) the way gives the other groups, the classes, and the rest of the command's own group.
- **What the role has by itself** is not written over: it is left out of the commands, and named.
- **Who has another role as well** and may still have the command by it is named (`permission.by-another-role`).
- **What a later version adds to the group** the role doesn't get by itself any more: the refusal says so.
- **Where the command has a permission of its own beside the group,** that one goes, as it may have given more than the group does. The answer warns that the role still has the command by its group (`permission.still-by-group`), with the same way. So the
  command an upgrade names, to take the pack's in place of one's own, also works where the pack now gives the whole group.
- **Nothing there to take away:** the answer is good, as the role hasn't got it, and warns (`permission.not-there`).
- **A limit that its group lifts** is set, and warned of (`permission.lifted-by-group`).
- **A pack's own step** is not held up: a version may drop a command and give its group instead.

## Red, green, breaks

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/by-group.red.log` | 9 fail on main's sources |
| Green | `evidence/by-group.green.log` | 2,330 pass, none fails |
| Breaks | `evidence/by-group-breaks-*.red.log` | 23 of 23 caught |
| A shop's whole life | `evidence/by-group-walk.green.log` | every step holds. The owner takes `stock.adjust` from the staff, is refused, and runs each command the answer names; then the staff can't write goods off, and still post a count, which the same group held |
| The whole check | `evidence/by-group-workspace.green.log` | `check: all passed`: 2,216 tests pass, none fails, 5 are ignored; 3,330 break anchors, each on one line |

## Not done

- **A number a day** held for the group together. Given one by one, each command has that number of its own.
- **Another role of the same person** may still give the command: it is said, not refused.
- **Which limit counts** where a role has a command and its group, each with one, hangs on the order of the rows. That comes next, as a change of its own.

## Run it again

```
scripts/capped cargo test -p ledger-gate --test roles --test installer
scripts/capped cargo test -p ledgerd --test kept_permissions
scripts/capped cargo test -p tql --test tql
verification/M8/by-group-mutations.sh     # exits 1 when every break is caught
```
