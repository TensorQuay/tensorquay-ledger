# Verification report: M6, task 5: the backup and restore drill, and the hard stop

| | |
|---|---|
| Milestone | M6 Foundation exit |
| Task | T5 of `docs/design/m6-foundation-exit.md` ("Task 5 in detail"; sections 10.2 and 10.3; decision 0010) |
| Cases | OPS-001, OPS-006 |
| Date | 5 December 2026 |
| Verdict | **Verified, with a fault found and fixed.** A week of the shop is backed up, refused when damaged, and restored into a new database server with an empty data folder. There the chain verifies over every event, the balances equal their entries, every balance and document equals what was backed up, and a new command follows the last event. The service killed three times in the middle of the shop's 14 days: the run completes equal to the answer key, the chain verifies, nothing is half-written and no key is used twice. **The hard stop found that a held command sent again with its key was answered as a conflict;** it is now held still, by the same request |

## What was built

- **`scripts/backup <file>`:** `pg_dump` in its custom format, as the schema's owner, with the file's SHA-256 beside it.
  On this machine it runs in the development database's container. The password goes through the environment.
- **`scripts/restore <file> <name>`:**
  - refuses a file that does not match its SHA-256;
  - starts a new PostgreSQL container from the same pinned image, with an empty data folder, on a free local port;
  - makes the two roles with new passwords, kept in `.dev/<name>.env` (its owner only; git ignores it);
  - creates the database and restores the file, grants included.

  `--remove <name>` takes it all away.
- **`verification/M6/T5-restore-drill.sh`:** the drill, step by step, each step a check (below).
- **The gate:** a command held for approval, sent again with its key by the same actor with the same inputs, answers
  as held, by the same request, marked as a replay, and writes nothing. A held request now records its rule's layer,
  so the repeated answer names it.
- **The test service** can be killed at once (`kill_now`, SIGKILL).

## What it must do

| Case | Test | Result |
|---|---|---|
| OPS-001: a week of the shop (60 steps) is backed up. A damaged copy is refused ("does not match its SHA-256"). The backup restored in a new server gives the same digest of every balance and document and the same last event; `job run verify` is ok over all 59 events; `job run reconcile` finds nothing; a new command takes event 61, after the checkpoint (60); the chain verifies again | `T5-restore-drill.sh`, in the green log | Passed |
| OPS-006: the service killed with SIGKILL when the record reaches 20, 50 and 80 events, started again each time, the run started again. In the end: PASSED against the answer key; the chain verifies; reconciliation finds nothing; no key on two events | `ops_006_killed_three_times_mid_run_the_run_completes_and_nothing_is_half_written` | Passed |
| A held command sent again with its key: exit 3, the same request, a replay, nothing written; with other inputs, a conflict (GAT-021) | `a_held_command_sent_again_with_its_key_is_held_still_by_the_same_request` | Passed |
| Every earlier case | `scripts/check` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo build -p ledgerd -p tql -p ledger-sim
scripts/capped cargo test -p ledgerd --test hard_stop
scripts/capped cargo test -p ledger-gate --test approvals a_held_command
verification/M6/T5-restore-drill.sh
CARGO_INCREMENTAL=0 timeout 3500 verification/M6/T5-restore-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T5-held-replay.red.log` | Before the fix: the held command sent again is a conflict (exit 6), and the hard stop's run fails on it ("the key shop-tiny-7-00041 was used for another request") |
| `evidence/T5-restore-drill.red.log` | Before the scripts: the drill stops at the backup (no `scripts/backup`) |
| `evidence/T5-restore.green.log` | After: the held command, the hard stop, and the drill, PASSED |
| `evidence/T5-restore-mutations.red.log` | Four breaks, four caught |

## The tests were tested

Four breaks in `T5-restore-mutations.sh`, each caught:
- a held command sent again is a conflict;
- a backup without its checksum;
- a damaged backup is restored;
- the grants are not restored.

## What self-verification found

- **A held command sent again with its key was answered as a conflict** (exit 6) instead of "held" (exit 3). The key was
  recorded on the request's event (`approval.request`), so the check of a repeated key found another command under it.
  A run restarted after a crash, or anyone resending a held command, was told the key had been used for another
  request. Nothing earlier sent a held command twice: the shop has held journals only since M5's task 10. **Fix:**
  the replay check knows a held request for the same command, actor and inputs, and answers as held.
- **The hard stop's first form killed by time.** After the first kill, each new run replayed the finished steps so fast
  that it ended before the next kill: only one kill landed. It now kills when the record reaches a number of events,
  each time in the middle of new work.
- **The first form also hung:** a run's output went to a pipe nobody read until the end. A run that will be cut short
  now says nothing.
- **The drill's first red was for the wrong reason** (a shell helper ran in a subshell, so the service's process id was
  lost). It was fixed and the red recorded again; it now stops where it should, at the missing backup script.
- **The drill first had no damaged file,** so a restore that skipped the checksum would have passed. It now restores a
  damaged copy and expects the refusal.

## Not covered

- **Continuous archiving of the write-ahead log** is not drilled. The drill covers the dump, and the operator notes
  (task 9) describe archiving for a shop that wants a recovery point closer than the last dump.
- **The clean machine is a new container on this machine,** not another machine. It shares nothing with the source
  server but the image and the dump file.
- **The roles' passwords are new on the restored server.** The service's settings must be pointed at them; the drill does
  so from the settings file the restore writes.
