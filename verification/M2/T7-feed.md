# Verification report: M2, task 7: the feed

| | |
|---|---|
| Milestone | M2 Kernel |
| Task | T7 of `docs/design/m2-kernel.md` |
| Date | 29 November 2026 |
| Verdict | **Verified**, with the limits listed under "Not covered" |

## What was built

- **The read `event.list`** (`crates/ledger-gate`): the events numbered after `after` (0 when not given), in order, at
  most `limit` (100 when not given, 1 to 1000); each with its number, command, key, actor, time recorded, reason,
  inputs (as kept: without personal values), result, hash and, for a reversal, the key it reverses. With `wait` (0 to
  30 seconds) and nothing after `after` yet, it waits for the next event or the end of the time, whichever comes first.
  It writes nothing. The wait looks again every quarter of a second.
- **Reads over HTTP take whole numbers.** The query of a URL is text; `ledgerd serve` now reads each input of a read as
  the kind the registry gives it (a whole number, true or false). What does not read as its kind stays text, and the
  gate refuses it, naming the input.

## What it must do

| Case | Test | Result |
|---|---|---|
| EVT-015 | `crates/ledger-gate/tests/feed.rs`, `evt_015_the_events_after_a_number_in_order` (3, 4, 5 after 2; from the start; the limit; nothing after the last; nothing written) | Passed |
| EVT-015 | `evt_015_the_wait_returns_with_the_new_event` (it waits for the event that comes 0.8 s later, and returns soon after it) | Passed |
| The wait's bounds | `a_wait_with_nothing_new_ends_at_its_time` (one second, then nothing; a wait of an hour refused at once; a page of 100,000 refused) | Passed |
| EVT-012 | `evt_012_a_hundred_commits_at_once_are_numbered_1_to_100` (no gap and no repeat; all hundred listed) | Passed |
| Over HTTP | `crates/ledgerd/tests/serve.rs`, `a_read_takes_whole_numbers_from_the_query` (`?after=1&limit=1` gives event 2; `?after=one` is a 400) | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo test -p ledger-gate --test feed -p ledgerd --test serve
timeout 1800 verification/M2/T7-feed-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T7-feed.red.log` (29 Nov, 12:15 UTC) | The four tests of the feed before the code: all fail, there is no such read |
| `evidence/T7-feed.green.log` (29 Nov, 12:49 UTC) | The feed's 4 and the service's 10 pass |
| `evidence/T7-check.green.log` | The whole check: 244 Rust tests, the crate graph (6 crates, 6 edges, all allowed), 43 guardrail tests, 33 tool tests, the secret scan, the evidence audit |

## The tests were tested

| Evidence | What it shows |
|---|---|
| `evidence/T7-feed-mutation.red.log` (29 Nov, 12:52 UTC) | Eight breaks, eight caught: the feed starting at the start whatever it is asked; ignoring its limit; newest first; never waiting; waiting to its end when an event came; any wait allowed; any page allowed; the query of a read left as text |

## What self-verification found

- **A fault beyond the gate's tests.** Through the gate a read's inputs are typed; over HTTP they arrive as text, so
  `after`, `limit` and `wait` would have been refused by the service. A test through the real service was added first
  (it failed with 400), then the service learned to read each input as its kind.
- **A test that could hang.** The first run of the breaks stopped at "any wait is allowed": the test asked for a wait of
  an hour to see it refused, and the break waited the hour. The run was stopped and the working tree checked clean; that
  call now has five seconds, and the break script runs under a time limit. Second run: 8 of 8.

## Not covered

- The wait looks again every quarter of a second; a notification from the database (`LISTEN`) would answer at once and
  cost nothing while idle. Enough for a shop; to be measured with the performance tests (M6).
- A feed across many businesses, and access to it: M3.

## Screenshots

| Image | What it shows |
|---|---|
| `evidence/T7-feed.red.png`, `evidence/T7-feed.green.png` | The tests failing, then passing |
| `evidence/T7-feed-mutation.red.png` | The eight breaks, each caught by name |
| `evidence/T7-check.green.png` | The whole check, all passed |
