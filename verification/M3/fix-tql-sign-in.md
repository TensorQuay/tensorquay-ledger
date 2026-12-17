# Verification report: a fix to `tql`: a refused sign-in is exit 5, "not permitted"

| | |
|---|---|
| Milestone | M3 (found by the rehearsal of the hand-check sheet, task 9; the fault is in task 3's `tql`) |
| Date | 30 November 2026 |
| Verdict | **Verified** |

## The fault

`tql` asks the service for its registry before it sends anything, so that it can check the inputs. Since task 3 the
service refuses that question, like every other, without a good credential: `forbidden`, HTTP 403, "not permitted".
`tql` read that refusal as a broken service. It printed "the service did not give its registry (403)", said the
request might work if sent again, and exited 1, not 5.

The service was right throughout, and nothing was ever written. The design says a refused sign-in is exit 5 with the
same words whatever the reason (`docs/design/m3-access-structure.md`, section 5.1). Task 3's tests proved that for the
gate and for HTTP, and they proved that `tql` sends a credential. No test ran `tql` without a good credential against
the real service. The first hand command of the sheet did, and the fault showed.

## The fix

When the registry comes back as a refusal, `tql` passes the service's own answer on: its code, its words and whether
to try again. A refused sign-in is now `forbidden`, exit 5, "not permitted", for every command and read.

## What it must do

| Test | Result |
|---|---|
| `crates/ledgerd/tests/access_table.rs`, `acc_003_a_refused_sign_in_through_tql_is_exit_5_and_says_only_not_permitted`: through `tql` and the real service; no credential, something that is not one, and a revoked one; a read and a command for each. Every one is exit 5, `forbidden`, "not permitted", and nothing is written | Passed |
| The same file's ACC-001 (the can-and-cannot table) and every test of `tql` | Passed |

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/fix-tql-sign-in.red.log` | Before the fix: exit 1, "the service did not give its registry (403)" |
| `evidence/fix-tql-sign-in.green.log` | After it: all pass |
| `evidence/fix-tql-sign-in-mutation.red.log` | Three breaks, three caught: the refusal taken for a broken service; its code made a plain error; the service's words replaced by `tql`'s |
| `evidence/fix-tql-sign-in-check.green.log` | The whole check, all passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up && scripts/capped cargo build
scripts/capped cargo test -p ledgerd --test access_table
timeout 1800 verification/M3/fix-tql-sign-in-mutations.sh
```

## What self-verification found

- **The first green run tested the old `tql`.** The test runs the built program, and a test run does not rebuild it.
  That capture was deleted, `tql` was built, and the run was captured again. The break script builds `tql` before
  each run for the same reason.

## Not covered

- An unreachable service, or an answer that is not an envelope, is still `error`, exit 1, with a try-again flag. That
  is right: it is not a refusal.
