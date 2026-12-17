# Verification report: M2, task 4: holds

| | |
|---|---|
| Milestone | M2 Kernel |
| Task | T4 of `docs/design/m2-kernel.md` |
| Date | 29 November 2026 |
| Verdict | **Verified**, with the limits listed under "Not covered" |

## What was built

Written to "Holds, exactly", section 6 of the M2 design, which was added before any code so that the simulator's
answer key and the kernel implement the same rules independently.

- **The answer key learns holds first** (`crates/ledger-sim/src/answer.rs`): `place_hold`, `post_hold` (all, or a part
  of each line), `void_hold`, the reservations by balance, the floor on what is available, and `pending_digest`. The
  shop's month gives the same answer key, byte for byte, as before.
- **`migrations/0007_holds.sql`:**
  - an entry may point to the hold it resolves, and a hold has a time limit; a unique index makes "resolved once" hold
    even for two callers at once;
  - balances keep what holds have reserved (`pending_out`);
  - the body of `post_entry` moves into `kernel.write_entry`, which only kernel functions may call, so the service role
    cannot write an entry that pretends to resolve a hold; `post_entry` stays its door;
  - a pending entry reserves what its lines take; the floor of an account that may not go below zero is on what is
    available, for a new hold and for every posted entry;
  - `kernel.resolve_hold` posts all or part of a hold (`hold.exceeded` beyond it; a part only when every line moves the
    same amount) or voids it, releasing the whole reservation first, and refuses a second resolution with how and by
    which key it was resolved;
  - the built-in actor `job`, for every business.
- **The gate:** `journal.post` with `pending` and `expires_at` (its reply names the hold: its own key); `hold.post`,
  `hold.void`; each balance row shows what is posted, reserved and available; `state.hash` covers reservations;
  `Gate::expire_due` voids every hold past its time as the actor `job`, with the reason "expired" and the key
  `expire:<hold>`. A preview needs no key at the gate itself now, as section 6 of M1's design says.
- **`ledgerd serve`** runs the job worker every 15 seconds.
- **The development database** starts with 1 GB of shared memory (see below).

## What it must do

| Case | Test | Result |
|---|---|---|
| KER-013 | `crates/ledger-gate/tests/holds.rs`, `ker_013_...`: posted 5, reserved 2, available 3; nothing comes in | Passed |
| KER-019 | `ker_019_...`: a hold beyond what is available, refused with available 2, asked 3 | Passed |
| KER-015 | `ker_015_a_posted_entry_may_not_take_what_a_hold_reserved`; `ker_015_two_callers_and_the_last_item` (at the same moment: one sells, one is refused by the rule) | Passed |
| KER-014 | `ker_014_a_part_post_releases_the_rest_and_a_void_releases_all` (each resolution an entry pointing to its hold); `ker_014_expiry_is_an_event_of_the_job_actor_and_the_hold_counts_until_then` | Passed |
| KER-020 | `ker_020_...`: `hold.exceeded` with what is held; the hold unchanged | Passed |
| KER-021 | `ker_021_...`: `hold.resolved-once`, resolved how and by which key | Passed |
| KER-026 | `ker_026_...`: ten rounds of two entries locking the same balances in opposite order; never a deadlock | Passed |
| Also | a whole post and money held alike; an unknown hold and a posted entry named; a part of uneven lines refused; a preview of `hold.post` writes nothing; the exact list of kernel functions the service role may run | Passed |
| The answer key | `crates/ledger-sim/tests/holds.rs`: the same cases, twelve tests | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo test -p ledger-gate --test holds -p ledger-sim --test holds
verification/M2/T4-holds-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T4-answer-holds.red.log` (29 Nov, 06:55 UTC) | The answer key's tests before its code: it has no holds |
| `evidence/T4-holds.red.log` (29 Nov, 07:16 UTC) | The kernel's tests before the code: `Gate::expire_due` does not exist |
| `evidence/T4-holds.green.log` (29 Nov, 08:15 UTC) | The kernel's 13 and the answer key's 12 pass |
| `evidence/T4-check.green.log` | The whole check: 224 Rust tests, the crate graph (6 crates, 6 edges, all allowed), 43 guardrail tests, 33 tool tests, the secret scan, the evidence audit |

## The tests were tested

| Evidence | What it shows |
|---|---|
| `evidence/T4-holds-mutation.red.log` (29 Nov, 08:21 UTC) | Eighteen breaks, eighteen caught, over the migration, the gate and the answer key: a hold beyond what is available; a posted entry taking a reservation; a hold reserving nothing; a hold posting at once; a resolution releasing nothing; more than the hold posted; a part of uneven lines; a posted entry taken for a hold; a hold resolved twice; a part post posting the whole; the service role able to write a resolving entry; the reply not naming the hold; the job worker expiring holds not due; an expiry without its reason; a preview needing a key; and in the answer key, a floor ignoring reservations, a hold taking what is reserved, a hold resolved twice |

## What self-verification found

- **Two red runs thrown away.** The first capture of the kernel's tests failed partly because my test did not compile
  (`tokio::join!` borrowing keys that did not live long enough), and the second because the fix had not applied. Both
  were deleted with their manifest lines; the third fails for the right reason only.
- **One gap.** The first run of the breaks caught 17 of 18: nothing would have noticed `write_entry` opened to the
  service role. A test was added first, which lists every kernel function the service role may run, so that any opened
  by mistake is seen.
- **A fault of the development database, not of the code.** The second run of the breaks stopped with tests failing on
  restored code: "could not resize shared memory segment: No space left on device". PostgreSQL keeps the statistics of
  every database in shared memory; today's runs had left 2,361 test databases, and one run of the breaks alone uses
  about 46 MB of the container's default 64 MB. A tool test was added first (it failed at 65,536 kB), then
  `scripts/dev-db` gave the container 1 GB; the database was restarted, which removed only test databases.
- **Seen once and not reproduced:** on a freshly started database server, one test could not sign in to the template
  database while another was still making it. The two runs after it passed. If it comes back, `TestDb` will wait for
  the template's mark instead of only taking the lock.
- **One run of the whole check failed in a tool test, once.** The `dev-db` tests' own container did not start, and its
  random port was then reported in use; eleven tool tests failed after it. The tool tests passed twice on their own and
  in the next run of the check; that failed capture was deleted (the evidence audit refuses a log named green that
  records a failure) and the check captured again. The cause was not found: a random port already in use is the likely
  one. If it comes back, the tool test will choose a port the system says is free.
- **Wording that moved:** the refusal of `account.no-negative` now says what is available ("has 3.0000 ... available")
  rather than what is held; the M1 checkpoint sheet quotes the new words. Its facts are unchanged.
- **The job actor moves two tests:** `ledgerd init` now leaves two actors (the owner and `job`), and one schema test
  that writes events by hand names the owner.

## Not covered

- What a hold would bring in counts for nothing until it is posted; a business that wants to count goods on their way
  in will need its own rule (M5).
- A hold cannot be extended or changed; it is voided and placed again.
- The job worker runs every 15 seconds, so an expiry can come up to 15 seconds late; until then the hold counts, as the
  design says.

## Screenshots

| Image | What it shows |
|---|---|
| `evidence/T4-answer-holds.red.png`, `evidence/T4-holds.red.png`, `evidence/T4-holds.green.png` | The tests failing, then passing |
| `evidence/T4-holds-mutation.red.png` | The eighteen breaks, each caught by name |
| `evidence/T4-check.green.png` | The whole check, all passed |
