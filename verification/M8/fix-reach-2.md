# Verification report: M8, fix: the journal's commands find nothing out of reach

| | |
|---|---|
| Milestone | M8 |
| Task | The three lookups `fix-reach.md` left open: `document.move`, `hold.post` and `hold.void`, `event.reverse`; and a sweep of every `security definer` function for the same fault (design `docs/design/m3-access-structure.md`, section 5.3) |
| Cases | The tests below |
| Date | 22 December 2026 |
| Base | `600a127` (main, fix-reach merged) |
| Verdict | **Done** for the three lookups. The sweep found more of the kind, of other shapes: they are **open**, listed under "Not done", and the next fix. Every break was caught: 13 new, 35 older. The whole check passes |

## What it is

**The worst case, again:** a role a business makes with its grants scoped `own` could void or post another actor's hold,
and reverse another actor's event. Neither is found now.

**The others:** a document named to `document.move`, a hold or an event of another shop was described by the refusal (a
status, a linked document's number, who voided it), or told apart from one that does not exist. Now each is answered as
one that does not exist: the same code, exit code, rule, words and facts.

**An event is in reach when every unit it touched is.** A move of stock from one shop to another is one document, the
sending shop's; undoing it takes the stock out of the other. A manager of the sending shop alone could do that, and now
does not find the event. The units counted are those of its entries (held ones too), of the documents it made or moved
(making one writes its first status, under the same event),
and of the locations its lines move, except the transit location's: goods on their way belong to the shop that sent them.

## What was changed

- **Core migration 0071** (`0071_reach_journal.sql`):
  - `kernel.in_reach` answers `coalesce(..., false)`: its callers read "if not in reach", which an unknown would pass.
    No stored document can make it unknown today;
  - `kernel.event_in_reach` and `kernel.hold_in_reach`, the two rules;
  - `kernel.set_document_status`, `kernel.resolve_hold` and `kernel.reverse_event` again, each with that condition added.
- **The built-in job** finds every hold, to void it and not to post it: it voids those past their time, and the core
  gives it no read permission, so without this no hold would expire where the stock module is not installed.
- **The design**, `m3-access-structure.md`, section 5.3; the counts of migrations (71) in three tests.

**What a business may notice:**

- a manager of one shop does not find a direct move between two shops, their own included. Someone who sees both undoes
  it, or the goods are moved back by a new move from the other shop;
- as in `fix-reach.md`, a role with a write permission and no read permission at a unit finds nothing there.

**A dispatch that has not arrived** can't be undone with `event.reverse` by anyone, before this fix or after: the stock
pack lists no move from `in_transit` to `reversed`. Its sending shop's manager is told so, as the owner is.

## What it must do

| Promise | Tests (`crates/ledgerd/tests/reach.rs`) |
|---|---|
| another shop's document, to `document.move`; one's own answered as before; a role scoped `own`, its own only | `another_shop_s_document_is_not_found_by_document_move` |
| another shop's hold: waiting, voided, or a posted entry; asked to void, or to post too much; one's own as before | `another_shop_s_hold_is_not_found_by_its_post_or_void` |
| a role scoped `own` resolves its own holds only | `a_role_scoped_own_does_not_resolve_another_actor_s_hold` |
| the job voids a hold past its time, reading nothing; and does not find one to post it | `the_job_still_finds_every_hold_past_its_time`, `the_job_does_not_find_a_hold_to_post_it` |
| another shop's event: a sale, one reversed, a reversal, a refund, a hold, a count and its cancelling | `another_shop_s_event_is_not_found_by_its_reversal` |
| an event over two shops: neither manager alone, one of both | `an_event_over_two_shops_is_reversed_by_who_sees_both` |
| a dispatch is in reach of the shop that sent it, not of the one it goes to | `a_dispatch_is_in_reach_of_the_shop_that_sent_it` |
| a role scoped `own` reverses its own events only | `a_role_scoped_own_does_not_reverse_another_actor_s_event` |
| an event that touched no unit answers as before | `an_event_with_no_unit_answers_as_before` |
| in reach is yes or no: a document without a unit is not | `in_reach_says_no_of_a_document_without_a_unit` |

**Events that touch no unit:** those of every command that posts nothing and makes or moves no document: parties, items,
units, dimensions, fields, settings, rules, roles, credentials, packs, imports, reports, customers' notes, consents and
contacts, reorder points, locations, approval requests. They keep one answer: the event "posted no entry". It tells that
the key was used by such a command, and nothing else.

## The sweep

Every function that runs as the tables' owner (`security definer`) was listed from the migrations, the core's and the
modules', each in its latest text: 262 before this fix. Those that look a record up by a number, a key or an id a command can give:

| Function | Named by | Commands | |
|---|---|---|---|
| `kernel.refund_of_named`, `kernel.sale_document_named`, `kernel.reverse_refund`, `kernel.reverse_payment` | number, key | refunds, exchanges, payments, invoices, quotes | in reach (0070) |
| `mod_stock.document_named` | number, key | arrivals, losses in transit, counts | in reach (0003 of the module) |
| `kernel.set_document_status` | number | `document.move` | in reach (0071) |
| `kernel.resolve_hold` | key | `hold.post`, `hold.void` | in reach (0071) |
| `kernel.reverse_event` | key | `event.reverse` | in reach (0071) |
| `control.open_request`, `control.close_request` | number | `approval.approve`, `approval.reject` | **open**: who may decide is checked in the gate, after the request's state is told |
| `control.expire_request` | number | `approval.expire` | not needed: the job's alone |
| `kernel.stock_document` | number | the stock module's | not needed: given only a number `document_named` found |
| `mod_sales.lands`, `mod_stock.landing` | number, key | the modules' landings | not needed: they say where a command landed, after it ran, and never refuse |
| `mod_sales.payout` | number, reference | `payout.record` | not needed: it never refuses for an order; what it matched is in the answer, given once the landing, the root unit, is checked |
| `kernel.set_line_custom` | number | `journal.post` | not needed: only a document the same command wrote |
| `kernel.lock_versions` | number, codes | those with a state token | not needed: it answers the gate, which tells only that a token no longer holds; a preview of a document out of reach gives no token |
| `kernel.append_event`, `control.refusal_of` | key | every command | not needed: the sender's own key; another actor's gives a conflict, which tells that it was used, as any key must |
| `control.close_task`, `control.close_follow_up` | id | `task.close`, `followup.close` | not needed for the reach of a unit: neither a task nor a follow-up has one. What `task.list` shows is under "Not done" |
| `control.explain`, `control.lock_value`, `control.flag_value` | id | `calculation.*` | not needed: a calculation is of a party, and parties belong to the whole business |
| `mod_customers.finish_contact` (`done_contact`, `cancel_contact`) | id | `contact.done`, `contact.cancel` | not needed: the same; its row policy is the business's |
| `control.revoke_grant`, `kernel.revoke_credential`, `kernel.confirm_sign_in`, `foundation.verify_credential`, the page sessions | id, token | access and sign-in | not needed: the business's access, not a unit's record; a sign-in is confirmed by its own actor only |
| `control.*_import`, `control.import_page` | batch code | `import.*` | not needed: a batch belongs to the business; each of its rows runs as a command of its own |
| `kernel.move_document`, `link_documents`, `write_document_lines`, `write_entry`, `reverse_entries`, `invoice_*`, `refund_left`, `refund_posted`, `refund_location`, `mod_stock.transfer_*`, `on_hand_at`, `in_transit_to`, `sees_location` | id | none directly | not needed: called with what a function above found; the ids are not inputs of any command |
| `kernel.record_sale`, `record_invoice`, `record_stock`, `write_entry`, and the stock module's by location | a location's **code** | sales, invoices, moves, receipts, adjustments, `stockcount.open`, `journal.post`, `calculation.post` | **open**: see "Not done" |
| `kernel.close_variant` | a variant's code | `variant.close` | **open**: see "Not done" |

The rest take no name of a unit's record: definitions, settings, rules, packs, parties, items, units and roles, which
belong to the whole business, the triggers, and the jobs' own.

## Run it again

```
scripts/capped cargo test -p ledgerd --test reach
verification/M8/fix-reach-2-mutations.sh     # exits 1 when every break is caught
scripts/check
```

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/fix-reach-2.red.log` | without migration 0071: 9 of the 11 new tests fail; the other two, and fix-reach's 8, keep what was there |
| Green | `evidence/fix-reach-2.green.log` | the 19 pass |
| Green, the gate's | `evidence/fix-reach-2-gate.green.log` | the gate's holds, documents, history, dated postings, jobs, expiry, limits, nightly, redaction and merging, structure, dimensions and reports: 102 tests |
| Green, neighbours | `evidence/fix-reach-2-neighbours.green.log` | `ledgerd`'s refunds, invoices, payouts, purchases, stock, sales service, serve, jobs, reports, M6 exit, modules and migrate: 206 tests |
| Green, schema | `evidence/fix-reach-2-schema.green.log` | the core's schema (71 migrations, applied once) and valuation: 28 tests |
| The whole check | `evidence/fix-reach-2-workspace.green.log` | `check: all passed`, from an empty `target/`: 1,578 tests pass, none fails, 1 is ignored; 2,130 break anchors, each on one line |

## Breaks

`fix-reach-2-mutations.sh` (`evidence/fix-reach-2-mutations.red.log`), 13 of 13 caught:

| Break | Tests that fail |
|---|---|
| document.move: the reach check removed | 1 (`another_shop_s_document_is_not_found_by_document_move`) |
| hold.post and hold.void: the reach check removed | 3 (`another_shop_s_hold_is_not_found_by_its_post_or_void`, `a_role_scoped_own_does_not_resolve_another_actor_s_hold`, `the_job_does_not_find_a_hold_to_post_it`) |
| event.reverse: the reach check removed | 4 (`a_dispatch_is_in_reach_of_the_shop_that_sent_it`, `an_event_over_two_shops_is_reversed_by_who_sees_both`, `another_shop_s_event_is_not_found_by_its_reversal`, `a_role_scoped_own_does_not_reverse_another_actor_s_event`) |
| one unit seen is enough for event.reverse | 1 (`an_event_over_two_shops_is_reversed_by_who_sees_both`) |
| an event with no unit not in reach | 1 (`an_event_with_no_unit_answers_as_before`) |
| the locations an event's lines move not counted | 1 (`an_event_over_two_shops_is_reversed_by_who_sees_both`) |
| the transit location counted | 1 (`a_dispatch_is_in_reach_of_the_shop_that_sent_it`) |
| the documents an event made or moved not counted | 1 (`another_shop_s_event_is_not_found_by_its_reversal`) |
| the actor's own event not in reach | 1 (`a_role_scoped_own_does_not_reverse_another_actor_s_event`) |
| the actor's own hold not in reach | 1 (`a_role_scoped_own_does_not_resolve_another_actor_s_hold`) |
| the job does not find a hold to void it | 1 (`the_job_still_finds_every_hold_past_its_time`) |
| the job finds a hold to post it | 1 (`the_job_does_not_find_a_hold_to_post_it`) |
| the coalesce taken out of in_reach | 1 (`in_reach_says_no_of_a_document_without_a_unit`) |

A fourteenth, "the documents an event made not counted", went unnoticed on the first run: making a document writes its first
status under the same event, so the documents an event moved already hold those it made. The line it broke was not needed
and is gone; this series and the 19 tests were run again after.

**Older breaks** whose text is now in 0071, re-pointed there and run again:

| Script | Breaks run | Evidence |
|---|---|---|
| `M8/fix-reach-mutations.sh` | 2: the actor's own documents, and the unit's, not in reach | `evidence/fix-reach-2-first.red.log` |
| `M8/T5b-invoices-mutations.sh` | 2: `event.reverse`'s checks of a link and of a type with no move to reversed | `evidence/fix-reach-2-T5b.red.log` |
| `M2/T4-holds-mutations.sh` | all 18 | `evidence/fix-reach-2-M2-T4-holds.red.log` |
| `M2/T5-documents-mutations.sh` | 3 of 9: the document of a hold, posted or voided, and the one its post opens | `evidence/fix-reach-2-M2-T5-documents.red.log` |
| `M2/T6-history-mutations.sh` | 4 of 11: the reversed document's status, a second reversal, the link to the first event, a hold reversed | `evidence/fix-reach-2-M2-T6-history.red.log` |
| `M2/T9-property-mutations.sh` | 4 of 8: the three on resolving a hold, a journal reversed twice | `evidence/fix-reach-2-M2-T9-property.red.log` |
| `M7/T5d-dated-postings-mutations.sh` | 2 of 7: the day given to a posted hold and to a reversal | `evidence/fix-reach-2-M7-T5d-dated-postings.red.log` |

All 35 were caught. The others of the last four scripts were not run again: the text they break did not change. `scripts/check-break-anchors`
finds every break's text on exactly one line. Those four scripts now take `ONLY`, a pattern of the breaks to run, and say how
many they ran of how many.

## Not done

Found by the sweep, each of another shape than a lookup by number, and the next fix:

- **A location named by its code.** `sale.record`, `stock.move`, `stock.adjust` and `stockcount.open`, refused for what a
  location holds or that it is being counted, tell it of another shop's location too: where the command lands is checked
  only after. `invoice.issue`, `journal.post` and `calculation.post` are checked in the same order.
- **Approval requests.** `approval.approve` and `approval.reject` tell a request's state before asking whether its units
  are the actor's, and `approval.get` gives a request to anyone who may approve at some unit.
- **`variant.close`** names a location that still holds the variant, whichever shop's.
- **Reads that do not use the actor's session**, in the gate and not in the database's functions: `task.list` gives every
  shop's open tasks, and `event.list` every event at whatever unit it is granted. As shipped, `event.list` is for the whole
  business only (the accountant's role); a business that grants it at one unit gives it for all.

Kept from `fix-reach.md`: the command's own reach in the session (`ledger.write_units`), not needed by any role shipped.
