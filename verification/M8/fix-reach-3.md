# Verification report: M8, fix: where a command lands is asked before it runs

| | |
|---|---|
| Milestone | M8 |
| Task | What `fix-reach-2.md` left open: a command that names another shop's location by its code, a request for approval, a task, and `variant.close` (design `docs/design/m3-access-structure.md`, section 5.3) |
| Cases | The tests below |
| Date | 22 December 2026 |
| Base | `5c5e851` (main, the cashier's sight merged) |
| Verdict | **Done.** Each fault was shown first on the sources before the change. Every break was caught: 23 new, 8 older. The whole check passes. What is still open is under "Not done" |

## What it is

A command may land only where the actor's permission reaches. That was asked once the command had run, so a command
refused earlier, for what it found at the location, was refused in words that told of it.

| Who, as shipped | Could learn of another shop |
|---|---|
| `staff` and `manager` of one shop, and their agents | how many of an item a location holds, and whether it is being counted, from a refused sale, move or adjustment |
| `manager` of one shop, and a back-office agent | the balance of another shop's account, from a refused entry or calculation |
| any role that reads items at one shop | open tasks of every shop: a reorder task says what a location holds |
| who may read or decide requests at one shop | that a request of another shop exists, what it asks and its state |

Nothing could be changed this way: where a command lands was still asked before anything was kept.

## What was changed

- **The gate asks first** where the inputs alone say that a command lands, before anything there is locked, read or
  judged, and answers as it does after the command. Every path goes through that one place: a preview, a file of
  commands, an import's rows, a follow-up, and a held command when it is approved. It asks again of what was written.
- **Only a location is asked of early, never a document.** A document out of reach is answered as one that does not
  exist; an early answer about it would tell the two apart again.
- **An entry's unit has one rule** (`kernel.entry_lands`, migration 0072), used before the entry and by the entry itself.
- **A request is found** by who proposed it, by the person it was proposed for, and by whoever's permission for the
  command they use reaches every unit it lands in. To anyone else it does not exist, on the approval page too.
- **A task is found** by who sees the location or the document it names and reaches the event that caused it.
- **`variant.close`** names a location that still holds the variant only when the session sees it.

## What a business may notice

- A wrong quantity, or an item that is not there, at another shop's location is answered "not permitted", where it was
  answered as invalid or refused for its quantity.
- A calculation posted to accounts of no unit stands at the root: the task that flags it is listed to who sees the
  root, no longer to the manager of one shop.
- On the approval page, someone who would not find the request reads that there is no such request, where they read that
  they are not among those who decide it.

## What it must do

| Promise | Tests (`crates/ledgerd/tests/reach.rs`, where no other file is named) |
|---|---|
| what a location out of reach holds is told by no refusal, whatever is asked for, sent or previewed | `another_shop_s_quantity_is_not_told_by_a_refusal` |
| nor whether it is being counted | `another_shop_s_open_count_is_not_told` |
| the same for an account of a calculation | `a_posting_from_another_unit_s_account_does_not_tell_what_it_holds` (`ledger-gate`, `calculations`) |
| a held command, approved when its proposer may no longer go there | `a_held_command_is_checked_where_it_lands_when_it_is_approved` |
| an import's rows | `an_import_s_rows_answer_for_where_they_land` |
| the unit asked before is the unit written, for every shape of entry | `an_entry_lands_where_it_was_said_to` |
| another shop's sale is still answered as one that does not exist | `a_sale_out_of_reach_is_still_not_found_with_one_s_own_location` |
| at one's own shop a refusal tells what it told | `at_one_s_own_shop_a_refusal_tells_as_before` |
| another shop's request is answered as a made-up number | `another_shop_s_request_is_not_found` |
| its people find it | `a_request_is_found_by_its_people`; `an_approver_must_reach_where_the_command_lands` (`ledger-gate`, `approvals`) |
| the page says no more | `the_proposer_and_the_agents_person_are_refused_and_others_see_nothing`, `one_who_finds_the_request_and_is_not_named_is_told_so` (`approval_page`) |
| another shop's task is neither listed nor closed | `a_task_of_another_shop_is_not_listed`, `a_task_of_another_shop_is_not_found_by_its_closing` |
| a variant's closing names no location out of sight | `variant_close_names_only_a_location_in_sight` |

## Run it again

```
scripts/capped cargo test -p ledgerd --test reach --test approval_page
verification/M8/fix-reach-3-mutations.sh     # exits 1 when every break is caught
scripts/check
```

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/fix-reach-3.red.log` | on main's sources, without migration 0072: 13 tests fail, each for its own reason; `a_sale_out_of_reach_...`, `at_one_s_own_shop_...` and `one_who_finds_the_request_...` pass, as they keep what was there |
| Green | `evidence/fix-reach-3.green.log` | 348 tests: the reach, the approval page, calculations, approvals, holds, items, structure, set-up, imports, follow-ups, rechecks, customers, stock, sales, MCP, serve, the schema, migrate and modules |
| Breaks | `evidence/fix-reach-3-mutations.red.log` | 23 of 23 caught; the tests pass again after them |
| Older breaks whose text moved | `evidence/fix-reach-3-M4-T1-handlers.red.log`, `fix-reach-3-M2-T2-items.red.log`, `fix-reach-3-M3-T1-tree.red.log` | the 8 on what migration 0072 replaces, run alone by the scripts' new `ONLY`: 1, 2 and 5, all caught |
| The whole check | `evidence/fix-reach-3-workspace.green.log` | `check: all passed`, on main: 1,598 tests pass, none fails, 1 is ignored; 2,169 break anchors, each on one line |

## What it costs

The gate asks the database one question more, of a permission that does not reach everywhere: a manager's of one shop, never
the owner's. `sale.record`, 1,000 sales by each in turns, three runs with the fix and three without, a debug build on one
machine that others were using:

| Median, ms | Run 1 | Run 2 | Run 3 |
|---|---|---|---|
| With the fix: owner | 11.90 | 9.96 | 9.84 |
| With the fix: manager of one shop | 11.93 | 10.00 | 10.00 |
| Without it: owner | 11.92 | 9.72 | 12.10 |
| Without it: manager of one shop | 11.85 | 9.74 | 11.93 |

The runs differ from each other by about 2 ms, more than anything the fix adds. Within one run the manager, who pays for
the question, is at most 0.2 ms slower than the owner, who does not. The budgets of M6 were not measured again.

## Not done

- **`event.list`** gives a business that grants it at one unit every shop's events. As shipped, only the accountant holds
  it, who sees everything. It is the next fix of this kind.
- **A reference already used:** `document.outside-ref-taken` names the document that has it, whichever shop's. The same
  fix.
- **A permission to approve scoped `own`** reaches every unit today. Whether it should is a question about approving, not
  about what is found.
