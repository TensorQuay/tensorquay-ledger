# Verification report: M8: the approval page on a phone

| | |
|---|---|
| Milestone | M8 |
| Task | a request read and decided on a phone |
| Cases | the tests below |
| Date | 25 December 2026 |
| Base | `61f0743` (main, a rule says itself in a person's words) |
| Verdict | **Done.** Red first on main's page, every break caught, the whole check passes |

## What was wrong

1. **A sale's price couldn't be seen on a phone.** The lines are a table inside a table; the price stood off the right edge, and nothing said that one
   could scroll.
2. **The reason came last,** under the whole table, and so did the day when it wasn't today. The notes say the page begins with it.
3. **A rule's code broke inside a word.**

## What was changed (the page only: its order, its style, a name on each cell)

- **The order:** what it is, why it waits (each rule, what it does closed under it), the day if it isn't today, what stops it; then what was sent;
  then who proposed it and until when; then the buttons.
- **On a screen up to 40 rem wide** a name stands above its value, over the whole width. Each line of an inner table is a block with one name and
  value a row. The row of the columns' names isn't shown there: the style prints the name each cell carries, so it is there once. A cell with
  nothing in it isn't shown.
- **The name is escaped** in its attribute: a field's name may come from a pack.
- **Codes** break at their hyphens, and inside a word only when nothing else fits.
- **On a wide screen** only the order is new. No script; the page's policy is made from the style as before.

## What it must do

| Promise | Tests |
|---|---|
| why, the day and the problem before what was sent | `why_it_waits_stands_before_what_was_sent`; through the service `the_page_says_the_day_and_the_agents_person_decides` |
| each cell names its column, also where two lines have different fields | `every_cell_of_a_line_names_its_column` |
| the name stays within its attribute | `a_column_s_name_stays_within_its_attribute` |

**The width can't be tested without a browser.** Looked at in Chrome with a page of the same style and structure, two lines of a sale, one with a
SKU of 50 characters and a field of the shop's own: at 360 and at 390 px no element is wider than the screen and nothing scrolls sideways.

## Not done

- **On a computer a line with many columns still scrolls inside its table,** as it did: the price can stand off its edge there too.

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/phone-page.red.log` | on main's page: 4 tests fail |
| Green | `evidence/phone-page.green.log` | 678 tests: every test of the service |
| Breaks | `evidence/phone-page-breaks.red.log` | 6 of 6 caught |
| Older breaks | `evidence/phone-page-older-1.red.log`, `-2.red.log` | 3 of 3 caught: the rule's sentence and the day on the page |
| The whole check | `evidence/phone-page-workspace.green.log` | `check: all passed`, on main: 1,806 tests pass, none fails, 5 are ignored; 2,576 break anchors, each on one line |

## Run it again

```
scripts/capped cargo build -p tql -p ledgerd     # the tests run the programs that are built
scripts/capped cargo test -p ledgerd --bin ledgerd page::
scripts/capped cargo test -p ledgerd --test approval_page
verification/M8/phone-page-mutations.sh          # exits 1 when every break is caught
scripts/check
```
