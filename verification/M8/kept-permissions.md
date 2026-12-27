# Verification report: M8: what a business decided on a permission outlives a pack's upgrade

| | |
|---|---|
| Milestone | M8 |
| Task | an upgrade leaves a permission as somebody here decided it, and says so |
| Date | 28 December 2026 |
| Base | ``cd1925d`` (main) |
| Verdict | **Done.** Red first on main's sources, every break caught, the shop's whole life runs, the whole check passes |

## What was wrong

- **An upgrade wrote over what the owner had decided,** without a word. A right taken away from the staff came back when a new version changed its limit; a limit lowered to 5 a day became the
  pack's 30.
- **A whole group came back in parts.** Sales 1.4 dropped `group:sales` for the staff and gives ten single commands instead. Who had taken the group away found the staff selling again.
- **Another company profile gave back** what the owner had taken away.

Rules and settings were tried too and need nothing: a business can neither put away nor replace a pack's rule, a pack that brings a rule under the business's own code is refused before its first step,
and a pack has only a setting's default.

## What it does now (registry m8.22, core migration 0099)

- **What somebody set or took away last stays.** Who that was says the history, asked once for each upgrade.
- **It is said under `kept`,** in the plan and in the answer: who decided and when, what the pack gives, and the command that takes the pack's.
- **What was decided on a whole group holds for its commands:** taken away, none comes back; made narrower, none widens it again. Everything taken away (`group:*`) doesn't come back as one group.
- **Rights add up, so the other way round nothing can be held back:** a version that gives a whole group lets through the single command somebody took away or limited. It is given, said first and asked about.
- **A version that swaps a command for its whole group** asks one question, not two: what the group brings back, or what of the owner's gives more than the group.
- **What is wider comes first, and is a task** until a person closes it or it is no longer wider. The same question is asked once; where the pack or the permission has changed since, anew. Only who sees the
  whole business finds the task. `pack.finish`, the installer's own command, opens and closes it in its event.
- **What an agent asked and a person approved, the person decided.**
- **A profile's word is no decision,** nor the guided set-up's, though both are sent under the owner's name: the event's source tells them apart. Otherwise no pack could take a right away for safety
  in a shop that began with the set-up.

## Red, green, breaks

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/kept-permissions.red.log` | 18 fail on main's sources |
| Green | `evidence/kept-permissions.green.log` | 2,383 pass, none fails |
| Breaks | `evidence/kept-permissions-breaks-*.red.log` | 31 of 31 caught |
| Older breaks | `evidence/kept-permissions-older-*.red.log` | those aimed anew, as their text moved: 8 of 8 caught |
| A shop's whole life | `evidence/kept-permissions-walk.green.log` | every step holds. Its owner takes the sales away from the staff before the packs are brought up, and gives them back with the ten commands the upgrade names |
| The whole check | `evidence/kept-permissions-workspace.green.log` | `check: all passed`: 2,205 tests pass, none fails, 5 are ignored; 3,307 break anchors, each on one line |

An older break said it proved that a profile leaves the business's permissions and settings alone. Its test saw the settings only; the permissions have a test and a break of their own here.

## Not done

- **The first installation of a pack** sets its own permissions, also over the business's own, as before.
- **Another company profile** says first what stays wider or comes back, under `kept`, and opens no task: only an upgrade has a last step that could.
- **A pack that is removed** has the last word on its permissions: what somebody had taken away before is no longer known as decided.
- **A command that moves to another group** between two versions: a decision on the old group isn't found.
- **A permission is compared with the pack's same one.** What another role or a wider group of the same role gives beside it is not looked at.

## Run it again

```
scripts/capped cargo test -p ledgerd --test kept_permissions
verification/M8/kept-permissions-mutations.sh     # exits 1 when every break is caught
```
