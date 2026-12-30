# Verification report: M8: a broken text that PostgreSQL refuses proves nothing

| | |
|---|---|
| Milestone | M8 |
| Task | Six planted breaks that had stopped proving anything |
| Cases | BLD-032, SIM-021 |
| Date | 30 December 2026 |
| Base | ``ddf19eb`` (main) |
| Verdict | PASS |

## What was wrong

A break changes one line on purpose, and a test must fail. Broken Rust that does not build is told apart since BLD-020, and counts as not run. Broken SQL wasn't: the migration is refused, no test finds a database, every test fails, and the break counts as caught.

All 1,343 broken texts on migrations were given to PostgreSQL. It refused three:

| List | Break | What was wrong with the text | Had counted as |
|---|---|---|---|
| M8 `T9b-files` | the two figures added up | a row where a sum was meant | caught, 67 tests |
| M8 `before-the-first-day` | a shelf is found only by its code as it is written | a bracket too many | caught |
| M7 `T4-remove` | an object the pack never made leaves it | a bracket too many | caught, 34 tests |

The broken Rust of every list was built too. Three texts didn't build, as the code beside them had changed: M7 `fix-night-services` (the service runs every kind whatever it is told), M4 `T1-handlers` (a command's own check of the request is skipped) and M8 `approval-list` (one past its time is hidden from its approver on the page). Their own lists would have said so at their next run.

**Two of the six were blind when their texts were right again.** One is about money: "the two figures added up". What a platform gave back of an order is said up to three times: by the file in hand, by an earlier file whose figure the books kept, and by a payout. The highest of the three counts. Had they been added, the same refund would have been asked about as two, and no test would have noticed. **The program was right;** nobody had asked it.

The other is M4 `T1-handlers`, "a command's own check of the request is skipped". It was caught once by the test that an erasure needs a reason. That check has a place and a break of its own now, and what the break takes away today are the checks of an upload, of a preview's page and of an account that values stock. The test of the uploads was there, but that list didn't run it. It does now. Here too the program was right.

## What there is now

- **The three figures are never added, and each way has its test and its break:** the same refund in the next file, in a file and a payout, and in a payout and a file that comes after it. One of the tests was there already, without a break.
- **All six say what they meant to say.** Each was run again: see "Older breaks" below.
- **`scripts/check-broken-sql`,** a step of the whole check beside the anchors. It lays the migrations one by one in a database of its own, and before each goes in it tries that migration's broken texts, in transactions that are taken back. It names what is refused, with PostgreSQL's words. About five seconds, no build.
- **One paragraph in the manual, which belongs to `agent-plugin.md` and not to this change:** `docs/OPERATING.md` says now that `scripts/agent-plugin` was tried against a stand-in and not yet with a real Agent. That report said it, the manual didn't.

## Evidence

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/broken-sql.red.log` | 12 fail on main's sources |
| Green | `evidence/broken-sql.green.log` | 190 pass, none fails |
| Breaks | `evidence/broken-sql-breaks-*.red.log` | 10 of 10 caught |
| Older breaks | `evidence/broken-sql-older-*.red.log` | 8 of 8 caught |
| The whole check | `evidence/broken-sql-workspace.green.log` | `check: all passed`: 2,472 tests pass, none fails, 6 are ignored; 3,942 break anchors, each on one line |

## Not done

- **A text that is taken and fails when its function is called** isn't seen. PostgreSQL reads a function's body for its form, not for the tables and columns it names.
- **A text that is taken at its own place and makes a later migration fail** isn't seen either. All 1,345 were tried so once, by hand, on 30 December 2026, each with every migration behind it: none did. That takes five minutes, too long for every check. That the try sees one was shown by renaming a table where it is made: the next migration was refused.
- **Broken Rust isn't built by the check.** For every list that takes more than an hour. A list says it at its own run.
- **`scripts/check --records` doesn't ask,** as it runs without a database.

## Run it again

```
scripts/dev-db up
scripts/check-broken-sql
scripts/tests/broken_sql_test.sh
verification/M8/broken-sql-mutations.sh    # exits 1 when every break is caught
```
