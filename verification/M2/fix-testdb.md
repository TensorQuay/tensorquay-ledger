# Verification report: a fix to the test databases

| | |
|---|---|
| Milestone | M2 Kernel (found during task 7; the fault is in M1's `ledger_kernel::testing`) |
| Date | 29 November 2026 |
| Verdict | **Verified** |

## The fault

Every test database (`ledger_t_<time>_...`) begins by dropping the test databases older than half an hour. It found
them with `datname like 'ledger_t_%'`, but in SQL `LIKE` the `_` matches any one character, so the pattern also matched
the template, `ledger_tpl_<hash>`. The template's "time" (its hash) seldom reads as a number, and a name whose time did
not read as one was taken as made at time 0, so stale. Every new test database therefore dropped the template, with
force, while other tests might be making it or copying it.

It showed as a rare failure ("database ledger_tpl_... does not exist") once in task 4 and, with more tests, in the
check run by the commit of task 7, which it refused.

## The fix

`crates/ledger-kernel/src/testing.rs`: the pattern escapes its underscores (`'ledger\_t\_%'`), and a name whose time
does not read as a number is not a test database and is left alone. Either half alone would have kept the usual
template; each is tested on its own.

## What it must do

| Test (in `crates/ledger-kernel/tests/test_databases.rs`) | Result |
|---|---|
| `making_a_test_database_drops_no_template` (a template whose hash has letters survives a new test database) | Passed |
| `each_half_of_the_cleanup_rule_keeps_what_is_not_a_stale_test_database` (a template whose hash reads as an old time; a name that matches but carries no time) | Passed |

## Evidence

| Evidence | What it shows |
|---|---|
| `evidence/fix-testdb.red.log` (29 Nov, 13:03 UTC) | The first test before the fix: the template is dropped |
| `evidence/fix-testdb.green.log` (29 Nov, 13:04 UTC) | Both pass |
| `evidence/fix-testdb-mutation.red.log` (29 Nov, 13:04 UTC) | Two breaks, one for each half of the fault, each caught |
| `evidence/fix-testdb-check.green.log` | The whole check |

## What self-verification found

- The first test alone would not have caught either half broken on its own: each half keeps a template with letters in
  its hash. The second test gives each half a case only it handles.

## Screenshots

`evidence/fix-testdb.red.png`, `evidence/fix-testdb.green.png`, `evidence/fix-testdb-mutation.red.png`,
`evidence/fix-testdb-check.green.png`.
