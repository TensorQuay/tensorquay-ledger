# Verification report: a fix after M5's task 9: a recheck locks each value it rechecks

| | |
|---|---|
| Milestone | M5 Dictionary, rules, calculations |
| Fix of | Task 9 (`verification/M5/T9-recheck.md`), found on 5 December 2026 while drafting task 10 |
| Date | 5 December 2026 |
| Verdict | **Verified.** Two rechecks of one value at once adjust it once: the second waits on the value's lock and finds no difference. Without the fix, the same test posts the adjustment twice (`["1.0", "1.0"]`) |

## What was wrong

- **No lock on the value.** The gate's transactions run at read committed. A command locks only the balances its
  handler says it reads, and `calculation.recheck` names none.
- **The race.** Two rechecks of one value at once could each read what was posted for it ("15.0 so far") before the
  other committed. Examples: the job's recheck after a promotion, and a person's run by hand at the same moment.
  Each would find the same difference (+1.0), wait for the other on the balance row, and post it. The value would be
  adjusted twice (17.0, not 16.0).
- **Not seen in task 9's tests:** every one of them rechecks one at a time.
- **How it was found:** drafting task 10, where a world's own recheck runs beside the job's.

## What was built

- **Migration `0030_recheck_lock.sql`:** `control.lock_value` takes the value's own row (its first derivation) for
  update, then reads what was posted for it in a new statement, which sees what an earlier holder of the lock
  committed.
- **The gate:** `calculation.recheck` locks each value first, and takes what was posted from the lock, not from the
  list it read before.

## What it must do

| Case | Test | Result |
|---|---|---|
| Two rechecks at once, held where they post: one adjustment of 1.0, the balance 16.0 | `two_rechecks_at_once_adjust_once` (`crates/ledger-gate/tests/recheck.rs`) | Passed (red without the fix: two adjustments) |

**How the test holds them:** it takes P-MEI's balance row for update in its own transaction and starts both rechecks.
It waits until two backends wait on a lock (one on the balance, the other on the value), then commits. Without the
fix, both have read "15.0 so far" by then, and both post.

## Run it again

```
scripts/capped cargo test -p ledger-gate --test recheck --test calculations
scripts/capped cargo test -p ledgerd --test recheck
timeout 1800 verification/M5/fix-recheck-lock-mutations.sh
timeout 3500 verification/M5/T9-recheck-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/fix-recheck-lock.red.log` | Without the fix (the handler as task 9 left it, no 0030): `left: ["1.0", "1.0"]`, the double adjustment |
| `evidence/fix-recheck-lock.green.log` | With it: the gate's 14 recheck tests and task 8's 8, and task 9's proof through the real service with its job |
| `evidence/fix-recheck-lock-mutations.log` | Two breaks, two caught |
| `evidence/fix-recheck-lock-T9-rerun.log` | Task 9's eleven, one re-pointed to `lock_value`: eleven caught |

## The tests were tested

Two breaks in `fix-recheck-lock-mutations.sh`:
- the value not locked;
- what was posted read before the lock.

## What self-verification found

- **The first red failed for the wrong reason.** The test counted waiting backends in `pg_stat_activity`, but the
  test's role cannot see another role's wait events there, so it saw none and stopped before the adjustments were
  counted. It now counts the requests not granted in `pg_locks`, which any role sees. The second red is the double
  adjustment itself.
- **A task 9 break would have gone vacuous.** "What was posted so far counts the first value only" changed
  `recheck_values`. The handler now takes what was posted from `lock_value`, so that break changed nothing the code
  uses. The anchor check cannot see this: the function is not replaced, only no longer read for it. The break now
  changes `lock_value`'s query, and task 9's eleven were run again.
- **`recheck_values` still lists what was posted,** as read before the lock. Nothing reads it now. It is left as it
  is rather than replacing a merged function for one field.

## Not covered

- **A recheck and a new `calculation.post` for the same party and day** make two values. That is not a race: posting
  twice is a person's choice, and each post is its own value with its own key.
