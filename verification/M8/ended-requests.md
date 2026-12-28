# Verification report: M8: a row whose request has ended isn't said to wait

| | |
|---|---|
| Milestone | M8 |
| Task | A row of a file held for approval stayed held for ever, whatever became of its request; so did a command sent again |
| Cases | IMP-023, IMP-024 |
| Date | 28 December 2026 |
| Base | ``c96fbc1`` (main) |
| Verdict | PASS |

## What was wrong

A rule may hold a row of a file until somebody approves it. The request stood under the row's own key. When it ended without the row being booked, the key was taken for good: each time the file was applied, the
row was answered "held for approval already", with the number of a request nobody could decide any more. So it went when nobody looked in time, and when the yes came while the shelf was empty.

## What it does now

| The request | The row, when its file is applied again |
|---|---|
| waits | held, by the same request |
| approved and booked | done |
| expired, or approved and then refused by the books | asked again, as a new request, under the next key |
| rejected, or taken back by who asked | skipped, and says by whom |
| closed because the person it names was erased | skipped, and says so |

**A held command sent again under its old key hears what became of it.** Approved and booked, it is done (exit 0, a replay): who approved it, the event, and the documents it made, as far as who asks reaches them. No amount is in it;
`approval get` tells the rest to who may read it. An agent that heard "held" there waited for ever, or asked once more under a new key, and that is a second sale. Rejected, taken back or expired, it is refused and says so.

**A page applied again under its old key** books what it can now, but the file's own record stays as it was. The answer says so, and that another key puts it right.

## Evidence

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/ended-requests.red.log` | 6 fail on main's sources |
| Green | `evidence/ended-requests.green.log` | 662 pass, none fails |
| Breaks | `evidence/ended-requests-breaks-*.red.log` | 19 of 19 caught |
| Older breaks | `evidence/ended-requests-older-*.red.log` | narrowed, see below: 22 of 22 caught |
| A shop's whole life | `evidence/ended-requests-walk.green.log` | every step holds |
| The whole check | `evidence/ended-requests-workspace.green.log` | `check: all passed`: 2,299 tests pass, none fails, 5 are ignored; 3,481 break anchors, each on one line |

**Five lists of older breaks were narrowed.** The rule: a break is run again when the text it breaks stands on a line this change wrote, or at most four lines from one. `scripts/check-break-anchors` finds the text of all the others still on one line.

| List | Run again |
|---|---|
| `M7/T6c-import-preview` | 6 of 97 |
| `M7/T6d-import-apply` | 3 of 43 |
| `M8/T9a-orders` | none of 69: no text of theirs stands there |
| `M8/row-tried-again` | 1 of 3 |
| `M8/T9b-files` | 1 of 55 |

Beside these, of `M6/T5-restore` the one that sends a held command again, and `M8/H3-refused-press` whole: they break the same function, further off.

## An older drill

The older breaks of `T5-restore-mutations.sh` end with the restore drill (`verification/M6/T5-restore-drill.sh`), which looked for the development database under one fixed name. A folder with a database of its own (`LEDGER_DEV_DB_NAME`) couldn't run it, on `main`
either. It takes the name from there now, as `scripts/dev-db` does; what it checks is as before.

## Not done

- **The next export of the platform is another file.** An order somebody said no to is asked about again there.

## Run it again

```
scripts/capped cargo test -p ledgerd --test orders
scripts/capped cargo test -p ledger-gate --test approvals a_held_command_sent_again
scripts/capped cargo test -p ledgerd --test agents_sell --test reach
verification/M8/ended-requests-mutations.sh     # exits 1 when every break is caught
```
