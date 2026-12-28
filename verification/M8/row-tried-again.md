# Verification report: M8, a refused row of a file is tried again

| | |
|---|---|
| Milestone | M8 |
| Task | What an import promises: fix what failed, and apply again |
| Cases | IMP-021 |
| Date | 28 December 2026 |
| Base | ``b695527`` (main) |
| Verdict | **Done.** Red first on main's sources, every break caught, the shop's whole life runs, the whole check passes |

## What was wrong

An order of a file was refused, as nothing of it lay on the shelf. The goods came, and the file was applied again, or brought in again: **the answer was the old refusal, word for word, and
would have been for ever.** The manual promises the contrary. The same for a limit that has gone since, or a rule that was changed.

A refusal is kept under its command's key since M6, so that the same command sent again gets the same answer (EVT-003). For a file of `tql` commands that is right, and it stays. A row of an
import has a key made of the file, its mapping and the row: whoever brings the file in again wants it tried again.

It showed when six weeks of a made-up online shop were brought in through its platform's files. The platform lists the newest orders first: who bought what somebody else had sent back stood
above the parcel that came back.

## What it does now

- **No refusal is kept under a row's key,** and one that an earlier version kept isn't asked.
- **What was booked stays booked once:** its event is under the key, as before.
- **A command sent by hand,** or from a file of commands, is answered as before.
- The manual says it, and the page for an online shop says what to do when an order's goods aren't there.

## Evidence

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/row-tried-again.red.log` | 1 fail on main's sources: the goods are there, and the old refusal is answered |
| Green | `evidence/row-tried-again.green.log` | 235 pass, none fails |
| Breaks | `evidence/row-tried-again-breaks-*.red.log` | 3 of 3 caught |
| A shop's whole life | `evidence/row-tried-again-walk.green.log` | every step holds |
| The whole check | `evidence/row-tried-again-workspace.green.log` | `check: all passed`: 2,286 tests pass, none fails, 5 are ignored; 3,445 break anchors, each on one line |

## What the second reading found

No must. The key of a row is recognised by its two digests now, not by its first word. The page for an online shop sends its reader to a new export rather than to an old file, which might hold an
order that was cancelled since, and names the platform's number where an order is recorded by hand. **The twin of this fault stays, for a change of its own:** a row that was held for approval
answers "held" for ever, also when its request has expired, or was refused when it was approved.

## Not done

- **The newest first:** such an order still fails the first time, and is booked when the file is applied again. Booking the oldest first would save that step.
- **What refused rows left behind in earlier versions** stays in the database, unread.

## Run it again

```
scripts/capped cargo test -p ledgerd --test orders an_order_refused
verification/M8/row-tried-again-mutations.sh     # exits 1 when every break is caught
```
