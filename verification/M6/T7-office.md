# Verification report: M6, task 7: the office over four weeks and over a year

| | |
|---|---|
| Milestone | M6 Foundation exit |
| Task | T7 of `docs/design/m6-foundation-exit.md` ("Task 7 in detail"; section 10.5) |
| Cases | W2-010, W2-011 |
| Date | 5 December 2026 |
| Verdict | **Verified.** The office's four weeks and its whole year (2027) run through `tql` and the real service and equal the answer key at every day end: 28 and 365. Leave is asked for as a hold two working days before it is taken, then posted on the day or cancelled the day before. The year holds P-MEI's promotion from July (written in January) and the correction of her join date in March, each rechecked by the difference only. The year found a fault in the kernel: a change could not be made before a scheduled one. It is fixed in task 7a (PR #78) |

## What was built

- **The answer key:** what a party has available of an item (posted, less what open holds reserve). Holds themselves were
  there since M2.
- **The world (`from_script`):**
  - a pending journal places a hold under its key; `hold.post` posts it; `hold.void` drops it;
  - a hold is named by its place in the script, and becomes its key when keys are given;
  - a script made from another world's commands has its keys renamed with them.
- **The replay** sends a hold as `journal post --pending`.
- **The office's generator:**
  - leave is asked for as a hold, posted two working days later, or cancelled the working day before (one request in
    five);
  - an overdraw asks for one day more than is available;
  - a full day of leave works no hours and a half day four;
  - in March, P-MEI's join date is corrected (dated at its moment of the world's time) and her leave rechecked by the
    answer key's own difference.

## What it must do

| Case | Test | Result |
|---|---|---|
| The answer key keeps a hold apart until it is posted; voided, it reserves nothing; available is posted less reserved | `the_answer_key_keeps_a_hold_apart_until_it_is_posted` | Passed |
| In four weeks every request is a hold, asked for on a working day, resolved once on a later day; most posted, some cancelled; no leave by a plain journal but a planted overdraw | `leave_is_asked_for_as_a_hold_and_posted_on_the_day` | Passed |
| In the year, the join date corrected on 1 March 2027, then the recheck, its movement one day | `the_year_corrects_a_join_date_and_rechecks` | Passed |
| W2-010: the office's 28 days through `tql`, PASSED at 28 day ends | `the_office_month_credits_leave_by_calculation_and_agrees_with_the_answer_key` | Passed (78 steps) |
| W2-011: 365 days through `tql`, PASSED at 365 day ends; the promotion and the correction each adjusted P-MEI's leave | `w2_011_a_year_in_the_office` | Passed (749 steps) |
| Every earlier case | `scripts/check` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo build -p ledger-sim -p tql -p ledgerd
scripts/capped cargo test -p ledger-sim --test m6_office --test world
scripts/capped cargo test -p ledgerd --test office_world
CARGO_INCREMENTAL=0 timeout 3500 verification/M6/T7-office-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T7-office.red.log` | Before the code: the simulator's office tests do not build (no `available_quantity_of`) |
| `evidence/T7-office.green.log` | After: the simulator's office and world tests, and the office through the real service, four weeks and a year |
| `evidence/T7-office-mutations.red.log` | Five breaks, five caught |

## The tests were tested

Five breaks in `T7-office-mutations.sh`, each caught:
- what is available ignores what open requests reserve;
- the answer key posts a request at once;
- a request is sent as a plain journal;
- every request is cancelled;
- the corrected join date's difference is worked out wrong.

## What self-verification found

- **A change could not be made before a scheduled one** (a kernel fault, found by the year). P-MEI's promotion from July,
  written in January, refused the correction of her join date in March. It was fixed as its own task, 7a, with
  decision 0011 (PR #78).
- **The correction was first dated by the service's clock.** The service's "now" (December 2026) is before the world's
  first day (January 2027), and the change was refused as "before the party's first version". Every change of a
  simulated world is dated at its moment of the world's time, as the promotion already was.
- **Two earlier world tests met the new commands:** the list of command names a world may hold, and a world rebuilt from
  another's commands, whose holds named keys that changed. Both are handled: the list names `hold.post` and `hold.void`,
  and a rebuilt world renames the keys it carries.
- **The design named a test of the overdraw against what is available.** It is held by W2-010 instead (the service
  refuses on what is available, and so must the answer key, or the replay fails) and by the break "what is available
  ignores what open requests reserve".

## Not covered

- **Hours are kept as quantity journals on an hours account,** as phase 0 says. Rules on hours (overtime, a week's
  limit) are the People track's (M9).
- **The year is one seed (7).** The simulator's own tests build forty seeds of four weeks.
