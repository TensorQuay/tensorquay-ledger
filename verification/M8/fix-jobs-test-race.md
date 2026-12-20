# Verification report: a test of the service's jobs read its runs before the pass was over

| | |
|---|---|
| Milestone | M8 Shop track (the fault is a test of M7's jobs, made wrong by M8 task 4) |
| Found | 20 December 2026: task 5a's whole check failed once on it, under load; it passed alone |
| Date | 20 December 2026 |
| Verdict | **Passed.** The six tests of the service's jobs pass; the whole check passes |

## What was wrong

`without_the_setting_the_service_runs_every_kind_that_is_due` (`crates/ledgerd/tests/jobs.rs`) waited until the
verification had a run that ended, then read the list of runs. Its helper said why: the verification was the last kind
of a pass. Since task 4 of M8 it is not: the stock module's feed consumer and its nightly check run after it. Under load
the test could read the list before the last of them was recorded, and fail with a list one kind short.

No code was wrong: only the test's wait.

## What was changed

- **`the_run_is_done(db, kind)`** replaces `the_verification_is_done`: it waits for a run of the kind given that ended
  `done`, for up to 30 seconds, as before.
- **The test of every kind waits for the last kind it expects** (`stock.reorder-night` with the stock module, the
  verification without it). The test that runs only the verification waits for it, as before.

No code, migration, command or read changed.

## What it must do

| Test | Result |
|---|---|
| The six tests of the service's jobs (`evidence/fix-jobs-test-race.green.log`) | Passed (6 of 6) |

**Not shown by a red run:** the fault was a race, seen once under load; a test that waits for the right kind can't be
made to fail on purpose without a slower machine. A break that makes the test wait for the verification again would
pass on a quiet machine, so it would prove nothing; none is kept.

## The whole check

`scripts/check`, run by the commit's own hook: all passed.
