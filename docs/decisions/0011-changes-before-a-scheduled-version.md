# 0011. A change before a scheduled version is carried into it

| | |
|---|---|
| Date | 5 December 2026 |
| Status | Decided, before the code of milestone M6's task 7a |
| Concerns | The kernel's versions of parties and items (M2, task 1; M5, tasks 4 and 9); `../design/m6-foundation-exit.md`, task 7a |

## Context

A party or an item keeps its history as versions, each in force from a moment, so the record can be read as it was on
any date (F-HI-2). A change can be scheduled: a promotion from 1 July, written in January.

Until now, a version could not take effect before the latest one. Once a promotion was scheduled, every change before
it was refused: a corrected join date, a new phone number, a name. W2-011, a year in the office, found it: P-MEI's
promotion from July was written in January, and the correction of her day of joining in March was refused.

## Decision

1. **A change that takes effect before the latest version is accepted.** It applies from its own date. It is carried
   into every version that starts after that date, except for a field that later version set itself.
2. **It is done by appending versions, never by changing one** (F-HI-1):
   - first a version from the change's date, a copy of the version then in force with the change;
   - then, oldest first, a copy of each later version with the change carried in.

   Every reader already takes the highest-numbered version in force on a date, so each reads the right one without
   being changed.
3. **A field a later version "set itself" is one whose value differs from the version before it.** A scheduled grade
   stays as scheduled; a join date, a phone or a name carried from before stays carried.
4. **Custom values follow the same rule,** written for each version the change made.
5. **A change before the record's first version is refused.**

## Consequences

- A business can schedule a change and still correct or change the record before it takes effect, as people do.
- The version numbers no longer follow the order in which the changes were written. They follow the order of start
  within each change. The superseded versions stay in the history, readable by their number, and the chain still
  verifies.
- A record's history can hold two versions with the same start: the earlier is shadowed by the later. History reads
  that list every version show both, each with the event that made it.
