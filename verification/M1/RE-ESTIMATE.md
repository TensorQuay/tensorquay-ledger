# The plan re-estimated at the end of M1

`DEV-PLAN.md`, section 7: "M0 and M1 measure the real pace. The plan is re-estimated at the end of M1 and again at the
end of M6." This is the first re-estimate. The plan's own table is left as it is, so that the next re-estimate can be
compared with both.

## The pace measured

| Milestone | Planned effort | Built | Real time |
|---|---|---|---|
| M0 Ground | 9 working days | 23 November, evening, to 24 November, 10:55 | Under one working day |
| M1 Walking skeleton | 10 working days | 24 November, 11:15 to 11:37 (tasks 1 and 2, task 3 written); paused by the founder until 27 November; 27 November (task 3); 28 November, 08:00 to 17:16 (tasks 4 to 8) | About one and a half working days |

The times come from the commits and the work log. Both milestones were built by the lead alone, in the same days as
other work (the films, the business), so "a working day" here is a day of the lead's time, not a person's full day.

Measured: about **0.1 to 0.15** of the planned effort.

## Why the new estimates are not the plan divided by ten

- **M0 and M1 were the most designed in advance.** Their designs, cases and answer keys were written before the code.
  M5 (our own expression evaluator, rules with dates, calculations) and M10 (connectors to systems we do not control)
  have more design still open, and design waits on decisions.
- **Calendar time does not shrink.** A pilot in shadow mode (M8) and four weeks live (M10) are weeks of a real
  business, whatever the pace of the code.
- **The founder's checkpoints wait for the founder.** Each milestone ends with one.
- **Usage is shared.** Every team on this machine uses the same limits; a busy week for the films is a slow week here.
- **Two milestones are a small sample.**

So the new estimates use **a quarter of the planned effort** for building (about twice the measured pace, as margin),
and keep calendar time apart.

## The new estimates

| Milestone | Planned (working days) | Re-estimated (lead's days) | Calendar time that does not shrink |
|---|---|---|---|
| M2 Kernel | 7 | 2 | |
| M3 Access and structure | 8 | 2 | |
| M4 Gate and `tql` | 7 | 2 | |
| M5 Dictionary, rules, calculations | 20 | 5 | |
| M6 Foundation exit | 10 | 3 | The backup and restore drill, measured performance |
| **Phase 0 remaining** | **52** | **14** | |
| M7 Shared services | 44 | 11 | |
| M8 Shop track, version 1 | 40 | 10 | A pilot shop in shadow mode: weeks, and a shop willing to do it |
| M9 People track | 8 | 2 | |
| M10 Connected and live | 72 | 18 | Four weeks live with a pilot |
| M11 Platform | 48 | 12 | Hosting costs money: the founder decides when |

**What this means in the calendar.** At about half of each day on the Ledger (the rest goes to the films and the
business), 14 days of the lead's time is about four weeks: **the foundation exit (M6) around the end of December
2026**, if the pace holds. The next re-estimate, at M6, says whether it did.

## What would change this

- A decision that takes longer than a day: the first one is whether to make the repository public (`CHECKPOINT.md`).
- M5's evaluator turning out larger than its design: it is the largest single piece of phase 0.
- More hands: the plan is written for one builder. The owner's rule is one lead and no extra sessions, so the estimate
  assumes that.
