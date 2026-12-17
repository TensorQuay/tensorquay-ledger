# Verification report: M6, task 7a: a change before a scheduled version is carried into it

| | |
|---|---|
| Milestone | M6 Foundation exit |
| Task | T7a of `docs/design/m6-foundation-exit.md` ("Task 7a in detail"); decision 0011 |
| Cases | F-HI-2 with a scheduled change; CAL-004 and CAL-015 together; what W2-011 needs |
| Date | 5 December 2026 |
| Verdict | **Verified.** A change that takes effect before a version already scheduled is accepted. It applies from its own date and is carried into the scheduled version, except for a field that version set itself. Custom values follow, each version its own. A change before the record's first version is still refused. A leave year with a promotion scheduled in January and a join date corrected in March gives 15.0, then +1.0, then +1.0 |

## Why

W2-011, a year in the office (task 7), found that a party with a scheduled change could not be changed at all until that
change took effect. P-MEI's promotion from 1 July, written in January, made the correction of her join date in March
impossible: "a version cannot take effect before the one it follows". A business that schedules a promotion and then
corrects a phone number, a name or a date would meet the same refusal.

## What was built (migration 0034)

- **`kernel.add_version` and `kernel.add_item_version`:** a change that takes effect before the latest version
  APPENDS versions, in order of start:
  - one from the change's date, a copy of the version then in force with the change;
  - then a copy of each version that starts later, with the change carried in where that version did not set the
    field itself.

  No version is changed. Each new one supersedes the one made before it, and the last is the current. A change before
  the record's first version is refused.
- **Every reader takes the highest-numbered version in force on a date.** That covers the gate's reads as of a date, the
  calculations' parts and the state token, so they read the right version without being changed.
- **`kernel.set_custom` and `kernel.set_custom_personal`, through one new function, `kernel.custom_for_versions`:** the
  custom values of every version the event made, each from the version it stands for. On a change that went back
  before a later version, a row is written for every version made, an empty one included, so that no shadowed row shows
  through.

## What it must do

| Case | Test | Result |
|---|---|---|
| G3 scheduled from July; the join date and the phone corrected now: as of now G2, joined 2024, the new phone; from July G3, joined 2024, the new phone; before the correction, as it was | `a_change_before_a_scheduled_version_is_carried_into_it` | Passed |
| G3 scheduled from July; G1 from now: G1 until July, G3 from July | `a_scheduled_version_keeps_what_it_set_itself` | Passed |
| A change before the record's first version: exit 4, nothing written | `a_change_before_the_record_existed_is_refused`; M2's `a_version_cannot_take_effect_before_the_party_existed` | Passed |
| An item renamed from July, its unit changed now: from July, the new name and the new unit | `an_item_s_scheduled_name_keeps_a_unit_changed_before_it` | Passed |
| An item's season scheduled for July, its unit changed now: the season does not show in January | `a_value_scheduled_for_later_does_not_show_before_its_day` | Passed |
| The leave year: 15.0 posted; G3 scheduled from July, rechecked: +1.0; the join date corrected, rechecked: +1.0 | `a_join_date_corrected_before_a_scheduled_promotion_counts_in_every_part` | Passed |
| Every earlier case | `scripts/check` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo test -p ledger-gate --test versions --test parties --test items
CARGO_INCREMENTAL=0 timeout 3500 verification/M6/T7a-versions-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T7a-versions.red.log` | Before the code: every change before a scheduled version refused ("a version cannot take effect before the one it follows") |
| `evidence/T7a-versions.green.log` | After: the versions', parties' and items' tests |
| `evidence/T7a-versions-mutations.red.log` | Five breaks, five caught |
| `evidence/T7a-rerun-*.red.log` | The three earlier break scripts that pointed at the replaced functions, re-pointed to 0034 and run again: M2 task 1, 12 of 12; M2 task 2, 10 of 10; M5 task 4, 16 of 16 |

## The tests were tested

Five breaks in `T7a-versions-mutations.sh`, each caught:
- a later version is not copied;
- a core value is not carried into a later version;
- the change does not reach its own version's values;
- a later version loses a value it set itself;
- a later version's values show through before its day.

## What self-verification found

- **The kernel's history guard allows a version's "superseded" mark to be set, never cleared.** The first draft marked
  every new version superseded and cleared the last one's mark, and was refused. Each version is now marked when the
  next one is made.
- **A custom value scheduled for later could show before its day.** The rule "the highest-numbered row at or below the
  version" meets an older, lower-numbered scheduled version's row when the new version has none. Every version made by a
  change that went back now gets its own row, empty if need be. A test holds it.
- **Seven earlier breaks pointed at the replaced functions** (M2 tasks 1 and 2, M5 task 4; BLD-013 named them). They were
  re-pointed to 0034. One describes a rule that no longer holds: "a version may take effect before the one it follows".
  It now breaks the new rule instead, "a change may take effect before the record existed". M2's test of the old
  refusal now holds the new one.

## Not covered

- **The current version can be one that has not started yet** (a scheduled version is the last made). That was so before
  this task: reads without a date return the latest version. Reads as of a date are right.
- **A history read that lists every version** shows the shadowed versions too, each with the event that made it.
