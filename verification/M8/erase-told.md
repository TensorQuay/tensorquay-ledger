# Verification report: M8: an erasure says who else has the same phone

| | |
|---|---|
| Milestone | M8 |
| Task | Two things the review of the erasure asked for, and a sentence about the upgrade |
| Cases | the tests below (`crates/ledgerd/tests/erased.rs`) |
| Date | 24 December 2026 |
| Base | `262019f` (main, erased means erased) |
| Verdict | **Done.** Red first on main's sources, every break caught (one that broke nothing was replaced: see the table), the whole check passes |

## What was wrong

1. **The same person recorded twice, and nobody was told.** Shops have a customer from a file and again from the counter, under two codes.
   Erasing one leaves the other. What both have then counts as shared and stays in the notes. That is right by the rule, but the answer
   said nothing.
2. **An address was taken for a date.** "7 Marina Boulevard 018956" and "12 Mayflower Avenue 568888" begin like a month and end with
   digits, so they named somebody only beside the party's code. An e-mail such as `may.2001@example.com` in a personal field was too.
   And a day written with the year first and the month as a word (`2026-Dec-01`) was not known as a date: it could name a person.
3. **OPERATING.md did not say that the upgrade deletes the rows of imported files that are done,** and ends old ones in its first night.

## What was changed

- **`party.redact` and its dry run name the other parties that have the same phone or e-mail,** in any version, and say what to do: merge
  them first, or erase that one too. By code only to who holds the class `personal`; anybody else learns how many.
- **The event keeps only how many** (`same_contact`). It is for ever, and would tie two people to each other.
- **A date with a month's name** is the whole name or its short form, with a year of four digits beside it, before or after. A text with
  an `@` is none.
- **One comparison:** what is shared and who shares it come from the same function (`control.others_holding`).
- OPERATING.md: the two above, and what the upgrade does.

## Not done

- **A personal field that two parties share,** such as an address, is not said when their phones and e-mails differ.
- **Nothing is merged or erased by itself.** A couple may share a phone.

## A series left out before

The breaks of the approval link (`M7/T10b-link-mutations.sh`) were not run with the erasure's own commit, though the skill had changed, and
its report did not say so. They need an install. They were run now, in two parts, as the script can now run a part of itself (`PARTS`).

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/erase-told.red.log` | on main's sources and migrations: `a_day_or_an_amount_names_nobody` and `the_same_person_recorded_twice_is_said` fail |
| Green | `evidence/erase-told.green.log` | 1,173 tests: every test of the service, the gate and the kernel |
| Breaks | `evidence/erase-told-breaks.red.log` | 64 of 65 caught. The one missed was a break that broke nothing: it took any word that begins like a month, but a year was still four digits. Two examples in the test and two breaks take its place, one for each of the two rules (`evidence/erase-told-month-1.red.log`, `-2.red.log`): both caught. So 66 breaks: 12 new; of the 54 of the erasure, 8 point to the functions that 0081 replaces |
| The approval link | `evidence/erase-told-T10b-link-install.red.log`, `evidence/erase-told-T10b-link-page.red.log` | 7 of 7 breaks of the install, and 11 of 11 of the page and the skill, caught |
| The whole check | `evidence/erase-told-workspace.green.log` | `check: all passed`, on main: 1,720 tests pass, none fails, 2 is ignored; 2,409 break anchors, each on one line |

## Run it again

```
scripts/capped cargo build -p tql -p ledgerd     # the tests run the programs that are built
scripts/capped cargo test -p ledgerd --test erased
verification/M8/erased-mutations.sh              # exits 1 when every break is caught
scripts/check
```
