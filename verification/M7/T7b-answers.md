# Verification report: M7, task 7b, part 1: the set-up's questions, its answers and the opening balances

| | |
|---|---|
| Milestone | M7 Shared services |
| Task | T7b of `docs/design/m7-shared-services.md` ("Task 7 in detail"), part 1 of 2 |
| Cases | P1-01 ("a new business answers a few questions"), F-IN-4; SET-007 to SET-011, SET-019 to SET-021 |
| Date | 10 and 11 December 2026 |
| Verdict | Passed. The eight set-up cases pass; 34 breaks of 34 caught, and 252 of 252 in five earlier import scripts run again. `tql setup` and its reads are part 2 |

## What was built

- **The set-up's questions are data** (`ledger-control::setup::QUESTIONS`): the currency, the first day of trading,
  where stock is kept, where money is kept, the staff's roles, and the money in each place on the first morning; each
  with its code, its words, its shape and its default (`SGD`; tomorrow by the business's clock; none; `CASH`; both
  roles; none).
- **Answers are a TOML file** (`Answers::parse`, format 1), each fault named by its question: a currency the set-up
  does not know, a date that does not read, a place's code not in capital letters or given twice, a role it does not
  offer, an opening for a place money is not kept, an amount with more places than its currency.
- **The answers become a company profile** (`profile_of`): a unit under `ROOT` and a stock account `LOC-<code>` for
  each place; a money account for each place money is kept, in the currency; `SALES`, `OPENING` (may go below zero:
  the owner's capital put in) and the boundary accounts `BND-OPENING`, `BND-CUSTOMERS`, `BND-SUPPLIERS`; the role
  `cashier` (journal at its location, items read everywhere). `manager` is the core's own role: nothing is made for
  it. The profile is applied by task 7a's `profile.apply`.
- **The openings are postings** (`openings_of`): one `journal.post` per place with money in it, out of `OPENING`, at
  the start of the day before the first day by the business's offset, with the key `setup:<digest>:opening:<account>`.
  An amount of 0 posts nothing.
- **The answers' digest** is SHA-512 over their meaning, not their layout: the same answers in another order give the
  same digest (`hash_alg` SHA-512, decision 0009).
- **The currencies the set-up knows** (`ledger-control::currencies`) with their minor digits (ISO 4217): `VND` and
  `JPY` have none.
- **Opening balances are an import** (task 6's planner): a row names an account, and either a SKU and a quantity
  (stock, out of `BND-OPENING`) or an amount (money, out of `OPENING`); when they take effect is given by
  `--fixed "effective_at:..."`. A row of the wrong shape is a fault at its column, with its header. The gate reads the
  business's accounts to check a row. `--on-duplicate update` is refused in an opening's words.
- **`status.get` names the business:** its name, its time zone, its today by its own clock, its offset now.
- **Where it lives:** `ledger-control`, beside the import planner, because the set-up's answers are checked with the
  expression crate's decimals, which `ledger-services` may not use (`scripts/check-crate-graph`). The fault and the
  digest that packs, profiles and the set-up share moved to `ledger-control::files`. `ledger-services::setup`
  re-exports it.

## What it must do

| Case | Test | Result |
|---|---|---|
| SET-007: the questions are data: their order, words, shapes and defaults; the starting roles and the currencies | `set_007_the_questions_are_data` | Passed |
| SET-008: each answer is checked by its question; every fault named by its question; a format this build does not know refused | `set_008_answers_are_checked_by_their_question` | Passed |
| SET-009: the answers become a profile that `profile.apply`'s planner takes: units, accounts, the role `cashier` and its permissions; only the roles answered | `set_009_the_answers_become_a_profile` | Passed |
| SET-010: the openings are `journal.post`s out of `OPENING` at the start of the day before the first day, with the answers' key; none for 0 | `set_010_the_openings_are_postings_on_the_day_before` | Passed |
| SET-011: the same answers give the same digest, in any order; other answers another | `set_011_the_same_answers_give_the_same_digest` | Passed |
| SET-019: an opening row becomes two lines out of the opening accounts; a row of the wrong shape is a fault at its column | `imports::tests::set_019_an_opening_row_becomes_two_lines_out_of_the_opening_accounts` | Passed |
| SET-020: opening balances cannot update duplicates, in an opening's words; the gate maps them only with when they take effect | the same, and `import_mapping.rs` | Passed |
| SET-021: `status.get` names the business, its zone, its day and its offset (Singapore `+08:00`, Kolkata `+05:30`, Bogota `-05:00`) | `set_021_status_names_the_business_its_zone_its_day_and_its_offset` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo test -p ledger-services --test setup_answers
scripts/capped cargo test -p ledger-control --lib
scripts/capped cargo test -p ledger-gate --test describe --test import_mapping
CARGO_INCREMENTAL=0 timeout 14000 verification/M7/T7b-answers-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T7b-answers.red.log` | Before the set-up's code: its five tests fail |
| `evidence/T7b-answers.green.log` | After: the five pass |
| `evidence/T7b-openings.red.log` | Before the opening rows: SET-019 fails |
| `evidence/T7b-openings.green.log`, `T7b-openings-gate.green.log` | After: the planner's tests and the gate's mapping pass |
| `evidence/T7b-status.red.log` | Before: `status.get` names no business |
| `evidence/T7b-status.green.log` | After: the gate's describe tests pass |
| `evidence/T7b-part1.green.log` | The whole workspace, built again from clean: 907 passed, 0 failed (1 ignored: the scored runs on a real model, by hand) |
| `evidence/T7b-answers-mutations.red.log` | Thirty-four breaks, thirty-four caught (the second run; the first, of 32, missed one, see below) |
| `evidence/T7b-rerun-*.red.log` | Five import break scripts run again: 252 of 252 breaks caught (51 + 53 + 97 + 43 + 8), the same totals as when each was first run |

## The tests were tested

Thirty-four breaks in `T7b-answers-mutations.sh`, each caught by a test that fails (none by a build that fails):

- **The questions (3):** the currency's default is another; the first day has no default of tomorrow; the starting
  roles are not both offered by default.
- **The answers, checked by their question (8):** a format this build does not know, a currency not known, a date
  that does not read, a place's code in small letters, two places of the same code, a role the set-up does not offer,
  an opening for a place money is not kept, an amount that is not of the currency: each read.
- **The profile (8):** a place's unit not under the business; its account not `LOC-<code>`, or not in its unit; a
  money account not in the currency; `OPENING` may not go below zero; a cashier holds the journal everywhere; the
  core's `manager` made again; the core's roles not left out.
- **The openings (4):** on the first day, not the day before; an opening of 0 posted; a key not the answers'; money
  put into `OPENING`.
- **The digest (1):** it follows the file's order of places.
- **The currencies (3):** `VND` has two minor digits; an amount with more places than its currency read; an amount
  below zero read.
- **The opening balances as an import (5):** a stock opening comes out of `OPENING`; an amount on a place that holds
  things read; an opening of no quantity read; a money opening of 0 read; an opening's update refused in a variant's
  words.
- **The business named by `status.get` (2):** no business named; the offset always ahead of UTC.

**Five earlier scripts were run again,** each because this task changed a file it breaks (the import planner, the
gate's mapping and preview):

| Script | Caught | Why again |
|---|---|---|
| M7 `T6a-import-upload` | 51 of 51 | The import planner gained the opening rows |
| M7 `T6b-import-mapping` | 53 of 53 | Opening balances are a kind the mapping takes |
| M7 `T6c-import-preview` | 97 of 97 | Its break on a row fault's header re-pointed to `header_of`; the preview checks an opening row against the business's accounts |
| M7 `T6d-import-apply` | 43 of 43 | The same planner applies the rows |
| M7 `T6e-import-guards` | 8 of 8 | An opening's update is refused in its own words |

- **Gentle on the shared disk:** after the first runs stalled another team's long test, the rest ran one at a time,
  with debug info off and a watchdog that pauses the compilers while the disk is busy.
- **After each run:** no file left broken, no service left running.

## What self-verification found

- **The crate graph refused the first home of the set-up.** It was written in `ledger-services`, which may not use the
  expression crate's decimals; the check refused it. It moved to `ledger-control`, beside the import planner, with the
  fault and the digest the packs share.
- **The anchor check refused a duplicated line:** the planner's new opening rows named a column's header the way an
  existing fault did, so a task 6c break matched two lines. A helper (`header_of`) holds it once; the break was
  re-pointed and is caught by two tests.
- **A filter no break could reach:** amounts of 0 were dropped both when the answers were read and when the openings
  were made. The first was removed: the answers keep what was written, the openings post none for 0.
- **The first break run missed one break,** "a money opening of 0 is read": no test gave the import planner a money
  row of 0 (a row below zero is refused earlier, by the currency's reader). A row of 0 was added, and the script run
  again.
- **The core ships `manager`:** the set-up made its own `manager`, and the service refuses a second role of that code.
  Found by part 2's end-to-end test through `tql` and the service; the starting role now says it is the core's, and
  nothing is made for it.
- **My background wrapper took a break run's exit 2 (a break missed) for red as expected:** `scripts/verify` accepts
  any failing exit for red. Each break run's last line is now read, not only its exit.

## Not covered

- **`tql setup` and the three reads that reach the set-up:** part 2, with the end-to-end cases SET-012 to SET-018,
  SET-022 and SET-023.
- **The gate's accounts read for an opening's row** is not broken by this script: SET-019's end-to-end run through
  the service, in part 2, reaches it.
- **Install** (task 7c) and the shop's packs (M8).
