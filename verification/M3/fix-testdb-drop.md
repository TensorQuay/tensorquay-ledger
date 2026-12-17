# Verification report: a fix to the test databases: each goes when its test does

| | |
|---|---|
| Milestone | M3 (found during task 4; the fault is in M1's `ledger_kernel::testing`) |
| Date | 30 November 2026 |
| Verdict | **Verified** |

## The fault

Every test makes a database of its own (about 10 MB), and only a sweep of the databases older than half an hour
removed them. A morning of break runs made 2,547 within half an hour: 24 GB in the development database's volume, on
a disk other teams share. Free space fell from 93 to 73 GB while another team ran a long test that needs the disk
quiet, and that team asked. The leftovers were dropped in paced batches (about 1 GB, 30 seconds apart, under
`ionice`), as agreed with them; free space went back to 109 GB.

## The fix

`TestDb` drops its database when it is dropped: at the end of the test, and when the test fails and unwinds. The
drop runs on a thread of its own with a runtime of its own (a value cannot wait as it is dropped), and the test waits
for that thread. The half-hour sweep stays, for a test that is killed outright.

## What it must do

| Test (`crates/ledger-kernel/tests/test_databases.rs`) | Result |
|---|---|
| `a_test_database_is_dropped_when_its_test_is_done` (when the test is done; when it panics) | Passed |
| The whole workspace, with the number of test databases counted before and after: 149 and 149 (those left by the check before this fix), none added | Passed |

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/fix-testdb-drop.red.log` | Before the fix: the database outlives its test |
| `evidence/fix-testdb-drop.green.log` | After it: all pass |
| `evidence/fix-testdb-drop-mutation.red.log` | Two breaks, two caught: the drop naming another database; nothing dropped at all |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo test -p ledger-kernel --test test_databases
timeout 1200 verification/M3/fix-testdb-drop-mutations.sh
```

## Not covered

- A test killed outright (by a signal) leaves its database to the half-hour sweep.
- The rule for the developer, kept outside the repository: look at the free space before heavy runs, and clean up in
  paced batches, never in one large delete.
