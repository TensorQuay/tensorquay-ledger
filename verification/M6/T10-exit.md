# Verification report: M6, task 10: the exit

| | |
|---|---|
| Milestone | M6 Foundation exit |
| Task | T10 of `docs/design/m6-foundation-exit.md` (section 1, the exit test and the checkpoint) |
| Cases | JOB-001, JOB-002, JOB-003, JOB-005, JOB-006 through `tql`; the hand check |
| Date | 5 December 2026 |
| Verdict | **Verified.** The nightly jobs, as an operator sees them through `tql` and `ledgerd`, do what M6 promised. The exit test found that the status did not show the hash the verification recorded; it does now, with where and why a broken chain broke. The hand-check sheet was rehearsed exactly as written |

## What it must do

| Case | Test | Result |
|---|---|---|
| JOB-005: clean data, a reconciliation writes no event and raises no task | `m6_exit_the_nightly_jobs_through_tql` | Passed |
| JOB-001: a balance changed by the administrator is found; one task names its account; the report is the job's event; a second run raises nothing more | the same | Passed |
| JOB-003: the nightly verification's latest hash is in the status, and the chain verifies | the same | Passed |
| A changed event: the verification is not ok; the status names the event and why | the same | Passed |
| JOB-002, JOB-006: a hold past its time is voided by the job's event, and what it reserved is free again | the same | Passed |
| The hand check, rehearsed as written | `HAND-CHECK-rehearsal.sh`, `evidence/HAND-CHECK-rehearsal.green.log` | Passed |
| Every earlier case | `scripts/check`: 642 Rust tests, 60 guard tests, 50 tool tests, 656 break anchors | Passed |

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T10-exit.red.log` | Before the fix: the status's last verification has no `latest_hash` |
| `evidence/T10-exit.green.log` | After: the exit test and the operations tests |
| `evidence/T10-exit-mutations.red.log` | Two breaks, two caught: the status leaves out the latest hash; the status does not say where the chain broke |
| `evidence/HAND-CHECK-rehearsal.green.log` | The sheet's 20 command lines, run as written |

## What self-verification found

- **The status showed when the chain was verified, and whether it held, but not the hash it reached.** An operator
  could not compare it with anything. It now shows the latest hash, and for a broken chain the event and the problem.
- **The release gate, green when task 9 was checked, is red on `main`.** Task 9's own tests planted an e-mail address
  at a real mail provider and a real-looking phone number as plain text. They entered the history when task 9 merged,
  and the publish check finds them there, as it should.
  - The tests now build such values at run time, so the file holds none.
  - The two already in the history are left flagged, not allowed by name: the address may be a real person's.
  - How to publish without them is the founder's decision (`SUMMARY.md`).
- **The summary first named a team that is on the machine's list of private names.** The commit's guard refused it,
  and it now names the agent's maintainers.
- **The hand check's crash stops at a different line each run** (61 of 108, then 82). The sheet says so, and shows the
  answers of the recorded run.
