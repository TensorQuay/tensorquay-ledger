# Verification report: M8: a period that is running ends today

| | |
|---|---|
| Milestone | M8 |
| Task | Two things found by running every test with the clock moved to 2 January and to 7 July 2027: a wrong figure, and tests tied to a date still to come |
| Cases | the tests below; BLD-022, new here |
| Date | 24 December 2026 |
| Base | `62e76bd` (main, an erasure says who else has the same phone) |
| Verdict | **Done.** Red first on main's sources, every break caught, the whole check passes. The moved clock is run once more on the finished commit; this report doesn't have it |

## What was wrong

1. **"The last 4 weeks" of a month that is not over held too little.** The window was counted back from the period's last day, also when
   that day was still to come. 28 pairs sold on 2 December, asked on the 24th for December: "28 sold", and beside it "No sales in 4
   weeks". The weeks of cover were too high in every running month, and missing in its first days. Who buys by them buys too little.
2. **A record's fields were read as of a day still to come.** A grade that begins on the 28th grouped the sales of the 10th.
3. **A dozen tests held only until a date:** two of them until New Year, the others until spring or July 2027.

## What was changed

- **The last day there is** (`last_day_there_is`, one function for both): the period's last day; today, on the business's own calendar,
  while the period is running. A period that is over, or wholly to come, is answered as before.
- **The window ends there too.** A journal may be dated ahead: without an end of its own, the last 4 weeks to today would hold it.
- A period without a last day ends today. Before, a measure with such a window was refused there.
- **The answer says it:** `window_to` as a day and `window_words` in words (`4 weeks to 24 December 2026`), on the page too ("Counted
  over"). A measure's definition says it. The file holds the rows only, as before.
- `period` and `before_period` are what they were. The registry is m8.11, as the words of one input changed.
- **The tests:** 2027 is 2083 and 2028 is 2084 where a test means "later": the same weekdays and the same 29 February. The practice
  office's year is 2027 for good; its two reports of the year ask from 1 January 2027 on, and work out the day read as the ledger does.
- **BLD-022** (`scripts/check-test-dates`, in the whole check): a day still to come in a test is refused, unless its year is 2080 or
  later or the line says why.

## What it must do

| Promise | Tests |
|---|---|
| a window ends today while the period is running, on given days: a running month, its first three days and its last, a month that is over, one to come, no first day, no last day | `a_window_ends_today_while_the_period_is_running` (`ledger-control`, `measure_windows`) |
| the same through the gate, from real postings, some dated ahead | the test of that name in the gate |
| a field is read as of today while the period is running | `a_field_is_read_as_of_today_while_the_period_is_running` (`report_fields`), `rpt_002_...` (`ledger-control`) |
| no other window changed | `only_a_window_that_counts_back_ends_today` |
| it is said | `the_days_a_window_counted_in_words`, `the_filters_the_fields_day_and_the_notes_are_on_the_page` |
| no test names a day still to come | `scripts/tests/test_dates_test.sh`, 13 cases |

## Not done

- **Weeks of cover and a journal dated ahead.** The stock on hand is summed over the period's own days, the sales up to today. So goods
  moved by a journal dated the 28th are in the stock already and not in the sales. Only `journal.post`, `hold.post` and `event.reverse`
  take a day to come. The shop's own commands don't: a sale, a refund, an exchange and the opening of the stock refuse it, and goods
  received, moved, lost or counted and an invoice are of the moment they are recorded.
- **"Up to a day still to come" is answered as of today** (`..2027-06-30`): how a grade will stand on that day is answered for a period
  that has not begun.
- The check doesn't see a date that a test puts together from parts.

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/new-year.red.log` | on main's sources: `a_field_is_read_as_of_today_while_the_period_is_running`, `a_window_ends_today_while_the_period_is_running`, `measure_install_checks_its_filter_and_window`, `rpt_016_sell_through_for_a_season_equals_the_key` fail |
| Red, the tests' dates | `evidence/new-year-dates.red.log` | on main's tests the new check names 216 lines |
| Green | `evidence/new-year.green.log` | 1,262 tests: every test of the service, the gate, `ledger-control` and `ledger-services` |
| Breaks | `evidence/new-year-breaks.red.log` | 21 of 21 caught |
| Older breaks | `evidence/new-year-older-1.red.log` to `-3.red.log` | the three series with a break whose text moved, whole: 44, all caught |
| The whole check | `evidence/new-year-workspace.green.log` | `check: all passed`, on main: 1,726 tests pass, none fails, 2 is ignored; 2,430 break anchors, each on one line |

## Run it again

```
scripts/capped cargo test -p ledger-control --test measure_windows
scripts/capped cargo test -p ledger-gate --test measure_windows --test report_fields
scripts/check-test-dates
verification/M8/new-year-mutations.sh            # exits 1 when every break is caught
scripts/check
```
