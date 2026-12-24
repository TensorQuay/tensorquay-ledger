# Verification report: M8: the audit chain covers the event and the books it wrote

| | |
|---|---|
| Milestone | M8 |
| Task | A change made directly in the database is found, first part: an event, and what it wrote |
| Cases | the tests below (`crates/ledgerd/tests/chain_whole.rs`, `crates/ledger-gate/tests/crypto_agility.rs`) |
| Date | 24 December 2026 |
| Base | `7d5a418` (main, the last 4 weeks of a month that is not over end today) |
| Verdict | **Done, for events from this version on.** Red first on main's sources, every break caught, the whole check passes. What is not covered yet is under "Not done" |

## What was wrong

Whoever changes the database directly was to be found out in the same night. Shown on main, each with `audit verify` saying ok:

1. S$500.00 turned into S$400.00 in an entry and in the balances. The nightly check is content too, as the sums agree.
2. A line gone, an entry put in, an entry under an event that doesn't exist.
3. An event's reason, source or time changed.
4. Part of an event moved into the next part: what an agent did for a person made to look like its own.
5. The whole chain shown as the chain of another business.

And after an erasure somebody with the database could still test whether a person had been a customer: three tables kept a plain digest of
the name and the phone that were sent.

## What was changed (core migration 0082)

- **An event's hash (form 3) covers every part of it, each with its name and its length,** the business included, and a digest of every row
  it wrote: `entry`, `entry_line`, `line_custom`, `document`, `document_line`, `document_link`, `document_status`. The verification works the
  digest out again from the rows. One function hashes for the writing and for the checking.
- **The columns are written out by name,** and a test changes every column of the seven tables and of the event, read from the catalogue: a
  column that comes later fails until somebody decides about it.
- **The books are also looked at from their own side:** every row has its event, and its entry or document. A document's status is the last
  it was given.
- **An erasure takes salts, not digests.** The reason and the digest of the inputs are covered through a salt each. The event of the erasure
  names what it emptied (`reasons_blanked`, `digests_emptied`); something gone that no erasure names is a fault.
- **Nothing is written after the event:** refused (`event.written-last`).
- **A form is never taken back,** and events from before keep the hash they have.
- **The answer says what is covered:** `covered_from`, and a `note` in words where earlier events are not.
- **A person's `audit verify` goes the way of the night:** in parts of 2,000 events, never ended by the statement limit, with `took_ms`; one at a
  time, the next waits without a connection. `tql` waits an hour for it.
- `kernel.erase_person` is the one door for an erasure; the service may not call its parts any more.
- The registry is m8.12: the job's `audit.checkpoint` keeps those answers.

## What it must do

| Promise | Tests |
|---|---|
| an amount changed in the books and the balances is found, at its event | `an_amount_changed_in_the_books_and_the_balances_is_found` |
| a row gone or put in | `a_row_gone_or_put_in_is_found_at_its_event` |
| every column | `every_column_an_event_wrote_is_covered`, `every_column_of_an_event_is_covered` |
| a row without an event, by hand and at night | `a_row_that_belongs_to_no_event_is_found`, `the_night_looks_for_rows_without_an_event_too` |
| nothing moves from part to part, or from business to business | `nothing_moves_from_one_part_of_an_event_into_the_next`, `a_part_says_where_it_ends`, `a_chain_belongs_to_its_business` |
| nothing after the event | `nothing_is_written_after_the_event` |
| no guess after an erasure | `an_erasure_leaves_no_digest_to_try_a_guess_against`, `every_salt_is_its_own` |
| nothing goes without one | `what_is_gone_needs_an_erasure_that_names_it`, `an_erasure_takes_only_reasons_and_salts` |
| whoever asks, from wherever | `the_chain_verifies_whatever_the_session_s_settings` |
| a big shop's verification | `a_verification_somebody_asks_for_outlasts_the_statement_limit`, `two_verifications_asked_for_at_once_go_one_after_the_other` |
| what a chain can't show, and what a noted hash does | `a_chain_worked_out_anew_passes_and_a_noted_hash_shows_it` |
| the forms of before | `a_chain_of_every_form_verifies_and_says_what_it_covers`, `a_form_is_never_taken_back`, `a_customer_of_an_earlier_release_can_be_erased`, `documents_from_the_first_release_that_had_them_verify` |

## Found by the review, before the long runs

A customer recorded by an earlier version, with a reason, could not be erased after the upgrade: the guard asked their event for a salt it
never had. Shown red with customers of both earlier forms, then mended (`evidence/chain-whole-1-review.red.log`).

## Found by the older breaks: one that had broken nothing, and one that this change hid

- **"The owner may change or remove events" was no test any more.** It broke a trigger of migration 0009. Since 0080 (an erasure takes
  the reason of an event) that trigger is made anew, so the break changed nothing that runs. The triggers of 0080 were in force all
  the time, and other tests ask for them. There are two breaks in its place, on 0080.
- **The test of that one was too easily content:** any error passed, also one because another row points to the event. It now asks for the refusal
  itself, and for one where no row is met.
- **`scripts/check-break-anchors` looked at functions and views only.** It now names a break on a trigger, an index or a constraint that
  a later migration drops (BLD-023). It found this one and no other among 2,478. What a later migration grants or revokes it doesn't
  look at.
- **"Verification does not check what an event points to" was missed with this change, and only the test was at fault.** The check is there and
  works. But an event's new hash covers what the event points to, so the old test, which changed only that, was now content with the hash
  alone. What only this check finds is one event changed with its own hash worked out anew: the event after it still points to the old
  hash. The test (EVT-010) now does that, and the same with a changed pointer, and asks for the words of this refusal.

## How long it takes

`sale.record` through the gate, main's program and this one in turns, each with a shop of its own; five turns of 200 sales each at both
sizes, averages of the turns' medians. Development database without fsync, both programs on the same two CPUs. The order the two shops
were filled in made more difference than the hash, so the whole was run in both orders:

| | main | this | |
|---|---|---|---|
| A sale at 1,000 events, main's shop filled first / this one's first | 8.80 / 8.59 ms | 9.19 / 8.82 ms | +4.4 % / +2.6 %; both orders: **+3.5 %** |
| A sale at 100,000 events | 8.20 / 9.12 ms | 9.22 / 8.55 ms | +12.5 % / -6.2 %; both orders: **+2.6 %** |
| The verification at 100,000 events, at night | 0.5 s | 15 s | |
| `audit verify` at 100,000 events, asked for by a person | 0.5 s | 15 s | |

In one and the same shop of 100,000 events, inside the database, writing an event takes 0.24 ms longer (0.50 to 0.55 ms, against 0.26 to
0.27), about 3 % of a sale. An earlier run, right after the filling, had shown +16.7 %: a sale makes temporary tables, before this too,
and the traces of 100,000 at once had not been cleaned out of one of the two databases. Each shop is cleaned after its filling now.

Two of the small functions got their fixed search path after these runs, as every function of ours has: 0.13 millionths of a second each
time, 4 in a sale.

`how_long_a_sale_and_a_verification_take` measures it (`cargo test --release -p ledgerd --test chain_whole -- --ignored --nocapture`).

## Good to know

- **Documents without a status.** The look from the books' side would call one a fault. There are none: each of the five places that make a
  document writes its first status in the same breath, from migration 0008 on, the first that has documents. The upgrade from there is tested.
- **Refusals after an erasure.** A digest can't tell whose it was, so an erasure empties those of every refusal kept. A refused request sent
  again under its key gets the same refusal, by the key, the command and who sent it; so does another request under that same key.
- **The salt of the inputs is not covered itself:** the plain digest it belongs to is kept nowhere. A changed one alters nothing in the books;
  the same request sent again is then a conflict.

## Not done

- **Events of earlier versions:** a change to their books, something added to them, or a change to their reason, source or time is not found.
  The second part puts a seal over them.
- **Settings, rules, permissions, keys:** the second part. Customers and items: after it.
- **Who can write to the database can also work out a whole new chain, or cut off its end.** The verification is
  content then. A `latest_hash` noted outside the machine shows it; OPERATING.md says how, and a test does it.

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/chain-whole-1.red.log` | on main's sources and migrations: 16 tests of `chain_whole` fail |
| Red, the review's | `evidence/chain-whole-1-review.red.log` | on 0082 as it was reviewed: `a_customer_of_an_earlier_release_can_be_erased` fails |
| Red, one at a time | `evidence/chain-whole-1-one-at-a-time.red.log` | before the lock: three verifications asked for at once were at work together |
| Green | `evidence/chain-whole-1.green.log` | 1,452 tests: every test of the service, the gate, the kernel and the simulator |
| Breaks | `evidence/chain-whole-1-breaks.red.log`, `-again-1.red.log` to `-again-5.red.log` | 44 of 49 caught in the first series. Of the five others the change was found each time, by a second guard, so the tests couldn't tell. They were sharpened: a status changed together with the document's own; the whole books moved to the other business, not only the events; the words for a document without an event; a line's own fields on a line that is there; a salt exchanged, not taken. All five caught then |
| Older breaks | `evidence/chain-whole-1-older-1.red.log` to `-12.red.log` | the breaks this change pointed anew, and those of what 0082 makes anew: 30 with the two of the next row, all caught, one of them only after its test was sharpened (above). Of `M5/T1b-crypto` the whole script; of the others only these, as nothing else in them aims at what is changed here. Their whole scripts were not run for this report |
| A break that broke nothing | `evidence/chain-whole-1-older-2-first.red.log` | `M2/T6-history` before it was mended: "the owner may change or remove events" MISSED; the two breaks after it caught. Stopped there |
| The four breaks of `M2/T6-history` | `evidence/chain-whole-1-older-2.red.log` | three caught, "verification does not check what an event points to" MISSED |
| That one again | `evidence/chain-whole-1-older-2-again.red.log` | with the test sharpened: caught |
| Red, the break anchors | `evidence/chain-whole-1-anchors.red.log` | on main's `check-break-anchors`: 4 tests of BLD-023 fail |
| The whole check | `evidence/chain-whole-1-workspace.green.log` | `check: all passed`, on main: 1,749 tests pass, none fails, 3 is ignored; 2,478 break anchors, each on one line |

## Run it again

```
scripts/capped cargo build -p tql -p ledgerd     # the tests run the programs that are built
scripts/capped cargo test -p ledgerd --test chain_whole
scripts/capped cargo test -p ledger-gate --test crypto_agility
verification/M8/chain-whole-mutations.sh         # exits 1 when every break is caught
scripts/check
```
