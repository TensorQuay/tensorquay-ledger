# Verification report: M8: Enter in the reason field decides nothing

| | |
|---|---|
| Milestone | M8 |
| Task | what a press on the approval page does is what was meant, and what the page shows is true when it is pressed |
| Date | 27 December 2026 |
| Base | `1c47090` (main), with the quick break lists and the page that says what a request comes to under it |
| Verdict | **Done.** Red first, every break caught, the whole check passes over both changes |

## What was wrong

1. **Enter in the reason field approved.** A browser presses a form's first submit button when Enter, or Go on a phone, is pressed in its field, and that was Approve. The request was booked,
   and the reason was dropped without a word. Tried in a real Chrome, by keyboard and as a touch screen: the old form sends `decision=approve` with the reason, the new one sends nothing.
2. **Who can approve it** named only those noted when it was asked. Somebody made a manager since was not among them, though they can.
3. **The sum on top** is the one of when it was asked. On another day, for a quote and for a refund of all that is left, another may be booked.
4. **A line at 0.00** has no discount, so nothing spoke of it.

## What it does now

- **The form's first button is one that is off,** so Enter does nothing. An approval that comes with a reason all the same decides nothing: the page asks which it is, with the reason still in
  the field. Blanks are no reason. The other forms have one button each, and Enter means what it says.
- **Who can approve it is asked anew** each time the page is shown.
- **"As it was when it was asked. What is booked is worked out when it is approved."** stands beside the sum where it may be another.
- **"Line 2, CAP-1: for nothing"** stands under the sum.

## Red, green, breaks

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/page-enter.red.log` | 2 of the service's tests fail on the page before. The page's and the gate's own tests stand in the sources they test: their proof are the breaks |
| Green | `evidence/page-enter.green.log` | they pass, with the other tests of the page |
| Breaks | `evidence/page-enter-breaks.red.log` | 10 of 10 caught |
| Older breaks | `evidence/page-enter-older.red.log` | the one of `decide-page` whose text moved |
| The whole check | `evidence/page-enter-workspace.green.log` | over the three changes together: `check: all passed`, on main: 2,082 tests pass, none fails, 5 are ignored; 3,146 break anchors, each on one line |

## Not done

- **The sum that is booked is not compared with the one shown.** The page says that it may be another; showing the page again when it is, is a change of its own.
- **What is off a quote** stands in the quote, not in the request, and is not on the page yet.
- **Go on a real phone** was not tried.

## Run it again

```
scripts/capped cargo test -p ledgerd --test approval_page
verification/M8/page-enter-mutations.sh     # exits 1 when every break is caught
```
