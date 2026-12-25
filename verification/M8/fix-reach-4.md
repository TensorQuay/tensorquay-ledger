# Verification report: M8: the feed of events shows what is in reach

| | |
|---|---|
| Milestone | M8 |
| Task | who may read the events of which shop |
| Cases | the tests below (`crates/ledgerd/tests/reach.rs`) |
| Date | 25 December 2026 |
| Base | `e729a6e` (main, a held request is recorded on the day it was asked) |
| Verdict | **Done.** Red first on main's sources, every break caught, the whole check passes |

## What was wrong

1. **`event.list` gave every event of the business,** with what was sent and answered, to whoever held it, at whatever unit it was granted. In the
   roles Ledger comes with, only those who see the whole business hold it. A business that gave it at one shop gave all of them.
2. **An order's reference recorded twice** named the first document also where that was another shop's.
3. **Undoing the sending of goods** is refused once they have arrived, and the refusal named the arrival at the other shop.

## What was changed (core migration 0083, registry m8.15)

- **The feed holds the events whose every unit the reader sees,** or that they made, where their role is scoped so. One that touched no unit (a
  customer, a setting, a request with what it asks) goes only to who sees everything. Finding an event (`event.reverse`) and listing it use one list
  of its units, so the two can't disagree.
- **A page looks at 5,000 event numbers at most** and says how far it looked (`through`) and whether there is anything newer (`more`). It may be empty
  and have more behind it. Without that, a reader at a small shop of a large business would run into the time limit at the same place for ever.
- **With `wait`** it goes on by itself until something of theirs comes or the time is up.
- **Whoever sees everything reads the feed as it was:** the same rows, moments and hashes, by the query of before, word for word.
- **A document out of reach isn't named:** neither by a reference that is taken nor as the one a document is linked with. That there is one is still said.

## What it must do

| Promise | Tests |
|---|---|
| one shop's feed holds its events only, page by page | `the_feed_of_one_shop_holds_its_events_only` |
| a page with nothing of theirs goes on: 12,000 events of others between two of hers | `a_page_with_nothing_of_theirs_goes_on` |
| a wait ends at the reader's own next event | `a_wait_ends_at_an_event_in_reach` |
| an entry's own unit counts, also where nothing else says it | `an_entry_counts_by_its_own_unit`: written straight to the tables, as no command makes such an event today |
| a reference taken elsewhere names no document | `a_reference_taken_out_of_reach_names_no_document` |
| a linked document elsewhere isn't named | `a_linked_document_out_of_reach_is_not_named` |
| who sees everything reads what they read before | `who_sees_everything_reads_the_feed_as_it_was` (green on main too: it guards, and shows no fault) |

## How long a page takes

100,000 events written straight to the tables, one in a thousand at the reader's shop, the others at another; the middle one of five calls through
`tql`, a page of 100.

| Who, from where | On main | Now |
|---|---|---|
| The owner, from the start | 20 ms, 100 events | 21 ms, 100 events |
| The owner, from the middle | 20 ms, 100 events | 20 ms, 100 events |
| A manager of one shop, from the start | 20 ms, 100 events | 267 ms, 6 events |
| A manager of one shop, from the middle | 20 ms, 100 events | 263 ms, 5 events |
| The manager, all of it in pages of 1,000 | 101 pages, 100,011 events, 10.3 s: everybody's | 21 pages, 101 events, 5.3 s: hers |

## Not done

- **The numbers have no gaps,** so a reader at one shop can tell from them how much happens at the others, not what. OPERATING.md says so.
- **`status.get`** still says the number of the business's newest event.
- **No install was made with this build.** The end-to-end run has three checks more, for one who works at one shop: 529 in a practice shop, where they ran;
  563 on an install, which is counted and not yet seen.

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/fix-reach-4.red.log` | the reach tests on main's sources: 5 fail, the guard passes |
| Green | `evidence/fix-reach-4.green.log` | 1,426 tests: the kernel, the gate, the services, `tql` and the service |
| A shop's whole life | `evidence/fix-reach-4-shop.green.log` | the end-to-end run in a practice shop on this build: 529 of 529 |
| Breaks | `evidence/fix-reach-4-breaks.red.log` | 12 of 12 caught |
| Older breaks | `evidence/fix-reach-4-older-1.red.log` to `-9.red.log` | 27 of 27 caught: the reach of an event, references, reversals, the feed and its cursor |
| The whole check | `evidence/fix-reach-4-workspace.green.log` | `check: all passed`, on main: 1,821 tests pass, none fails, 5 are ignored; 2,611 break anchors, each on one line |

**Two breaks were missed at first.** A wait that never looks again gave the right event, but only when its time was up: the test asks now how long it took.
And an entry's own unit left out was seen by nothing, as every command gives an entry its document's unit: the line guards what may come, and has a test of
its own now. Both came after red and green had run; all breaks ran again with them, and the whole check has them.

## Run it again

```
scripts/capped cargo build -p tql -p ledgerd     # the tests run the programs that are built
scripts/capped cargo test -p ledgerd --test reach
verification/M8/fix-reach-4-mutations.sh         # exits 1 when every break is caught
scripts/check
```
