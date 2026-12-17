# M2 Kernel: design and task plan

| | |
|---|---|
| Milestone | M2 Kernel (`DEV-PLAN.md`, section 4): the rest of P0-04 and P0-05 |
| Builds on | M1 (`m1-walking-skeleton.md`, `../../verification/M1/SUMMARY.md`) |
| Design it follows | `phase-0-foundation.md`, sections 4.1, 4.4, 7, 9.3, 10.2, 10.5, 12 |
| Cases | `test-cases/phase-0-foundation.md` (named per task below) |
| Estimate | 2 working days of the lead (`../../verification/M1/RE-ESTIMATE.md`) |

## 1. What M2 is for

Everything the kernel keeps, kept so that it cannot be lost, bent or quietly rewritten.

**Exit test.** The plan's proofs, as cases:

- Random command sequences, valid and invalid, cannot unbalance an entry, oversell through a hold, or change history
  (KER-017, a property test of thousands of commands against the answer key).
- A changed, deleted or moved event row breaks verification, and says where (EVT-010, EVT-017).
- A reversal restores the prior balances exactly, as a new event that points to the first (EVT-011).
- And, now that parties exist, all 28 days of `shop-tiny` through `tql` equal the answer key (W1-001 extended).

**Checkpoint for the founder:** none in the plan for M2. A short note when it closes.

## 2. In and out

| In M2 | Not in M2, and where it comes |
|---|---|
| Parties with versions and roles; roles are data (`party.add`, `party.update`, `party.redact`, `party.merge`) | Custom fields on records: M5 (dictionary) |
| Items with versions; variants with barcode, attributes and a closed status (`item.update`, `variant.add`, `variant.close`) | Trade packs that define attributes: M7 |
| Outside ids (`externalid.map`) | Connectors that use them: M10 |
| The party sub-ledger on entry lines; balances by party | Organisation units on lines and row-level security: M3 |
| Holds: pending entries, available = posted − pending out; `hold.post`, `hold.void`, expiry by a job | Rules about who may hold what: M5 |
| Documents: one built-in type, the journal; numbers without gaps; status moves from a built-in workflow table | Sales, invoices and their workflows: M8 domain modules |
| History cannot change: triggers refuse `UPDATE` and `DELETE`, for every role | The access log (`access_log`): M3 |
| `audit.verify`; `event.reverse`; `event.list` and its wait; records as of a time | The state token: M4. Approvals: M4 |
| No personal value in an event: personal inputs replaced by the record id | Actors other than the owner (`agent-b`, `on_behalf_of`, EVT-004 in full): M3 |

## 3. Changes to the record

New migrations; none of M1's is rewritten after the first release, and M1's tables gain columns by `alter`.

| Table | Change |
|---|---|
| `kernel.party`, `kernel.party_version`, `kernel.party_role`, `kernel.party_role_kind` | New. The roles a party may have are rows of `party_role_kind` (customer, supplier, employee, own business ship with the core; KER-031 adds `patient` as a row). The foundation design says roles are data but names no table for the list; this one is added, and not called `role`, which is the access role of section 4.2 |
| `kernel.item_version` | New. `item` keeps identity and status; name and unit move to versions |
| `kernel.item_variant` | `barcode` (unique per business), `attributes` (JSON), `status` (open, closed) |
| `kernel.external_id` | New. Unique on (`business_id`, `source`, `external_id`) |
| `kernel.entry` | `phase` (posted, pending, void), `resolves_entry_id`, `expires_at`, `reverses_entry_id`, `document_id` |
| `kernel.entry_line` | `party_id` |
| `kernel.balance` | `party_id` joins the key; `quantity_pending_out`, `amount_pending_out_minor`, `version` |
| `kernel.document`, `kernel.document_line`, `kernel.document_status`, `kernel.workflow_move`, `kernel.numbering` | New, as sections 4.1 and 4.2 name them (both `workflow_move` and `numbering` are in the `kernel` schema, section 4). Numbers come from `numbering` under a row lock, inside the transaction, so a rolled-back command leaves no gap |
| `kernel.event` | `reverses_event_id`, `on_behalf_of` (null until M3) |
| Triggers | Refuse `UPDATE` and `DELETE` on `event`, `entry`, `entry_line`, `document_line`, `party_version` (except `redact_party`'s blanking, which the trigger allows only for the personal columns and only inside that function) |

Kernel functions added: `kernel.add_version`, `kernel.resolve_hold`, `kernel.create_document`,
`kernel.set_document_status`, `kernel.redact_party`, `kernel.reverse_event`, `kernel.map_external_id`,
`kernel.merge_party`. `add_record` learns parties; `post_entry` learns holds, parties and documents.

**A choice made here.** `journal.post` now also creates a numbered journal document (`J-000001`), so documents, numbers
and status moves are proven on the one command that already exists, before M8 brings sales and invoices.

**Personal values.** A party's name (for a person), phone and email live only in `party_version`. The event of
`party.add` or `party.update` stores the party's id and which fields were given, never their values (EVT-005). The
hash chain therefore never holds personal data, and `redact_party` can blank it without breaking the chain (KER-018).

## 4. Commands and reads

| Command or read | Kernel | Cases |
|---|---|---|
| `party.add`, `party.update` | `add_record`, `add_version` | KER-010, KER-031, EVT-005, EVT-016 |
| `party.redact` | `redact_party` | KER-018 |
| `party.merge` | `merge_party`: what the duplicate holds moves to the survivor by entries; the duplicate's code leads to the survivor from then on; nothing written before changes (decided in task 8: moving balances keeps every floor simple, party by party) | KER-027 |
| `item.update`, `variant.add`, `variant.close` | `add_version`, `add_record` | KER-032 |
| `externalid.map` | `map_external_id` | KER-028 |
| `journal.post` with `--pending`, `--expires-at`, lines with `party` | `post_entry`, `create_document` | KER-013, KER-019, KER-022, KER-030 |
| `hold.post`, `hold.void`; the expiry job | `resolve_hold` | KER-014, KER-020, KER-021 |
| `document.move` | `set_document_status` | KER-012 |
| `event.reverse` | `reverse_event` | EVT-011, EVT-013, EVT-014 |
| `record.get --as-of`, `balance.list` (with party, posted, pending, available) | reads | KER-010, EVT-016, KER-022 |
| `event.list --after`, `--wait` | read | EVT-015 |
| `audit.verify` | read, as the owner role | EVT-010, EVT-017, EVT-018 |

## 5. The tasks, in order

Each task is built test first and closes with its verification report, its deliberate breaks and its evidence, as in
M1.

| Task | Builds | Cases | Proof |
|---|---|---|---|
| T1 Parties | Tables, roles as data, `party.add`, `party.update`, `record.get --as-of` | KER-010, KER-031, EVT-005, EVT-016 | Two versions, one current; as of yesterday, not found; the event holds the id, not the phone |
| T2 Items and variants | Item versions; barcode, attributes, closed; `externalid.map` | KER-032, KER-028 | A closed variant is refused (4); an outside id maps once (6) |
| T3 Who owes | `party_id` on lines and balances; replay past day 2 | KER-022, KER-030 | `RECEIVABLE` for `P-ALICE` is 120.00 and for anyone else 0; days of leave are items too |
| T4 Holds | Pending entries; available; `hold.post`, `hold.void`; expiry by a job | KER-013, 014, 015, 019, 020, 021, 026 | Available falls, posted does not; a hold resolves once; two callers on the last item, one wins; no deadlock |
| T5 Documents | Journal documents, numbers, status moves | KER-011 (numbers), KER-012, KER-025 | Numbers without gaps under concurrency and rollback; a move not listed is refused |
| T6 History cannot change | Triggers; `audit.verify`; `event.reverse` | KER-016, EVT-010, 011, 013, 014, 017, 018 | Every role is refused; a changed, deleted or swapped event is found and named; a reversal restores the balances |
| T7 The feed | `event.list --after`, `--wait` | EVT-012, EVT-015 | 100 commits at once: 1 to 100, no gap; the wait returns with the new event |
| T8 Erasing a person; merging | `party.redact`, `party.merge` | KER-018, KER-027 | Blank in every version, the chain still verifies; both ids lead to the survivor |
| T9 Random sequences and the whole month | The property test; the replay of 28 days; the reconciliation after each | KER-017, KER-029, KER-023, KER-024 | Thousands of commands, every invariant after each; 28 days equal the answer key |
| T10 Exit | Summary, re-estimate, note to the founder | | |

## 6. Holds, exactly (task 4)

Written before the code of task 4, so that the simulator's answer key and the kernel can implement the same thing
independently and be compared.

1. **A hold is a pending entry.** `journal.post` with `pending: true` (and `expires_at` if it has a time limit) is
   checked exactly as a posted entry: it balances for each item and in each currency. Its lines are written with the
   phase `pending`. Posted balances do not move.
2. **What a hold takes, it reserves.** For each balance a pending line takes from (a negative line), `pending_out`
   rises by that amount. What a hold would bring in (a positive line) counts for nothing until it is posted.
3. **Available is posted minus pending out.** An account that may not go below zero may not go below zero in what is
   available, party by party. That is checked for a new hold (KER-019) and for every posted entry (KER-015): a posted
   entry may not take what a hold has reserved. `balance.list` shows posted, pending out and available.
4. **A hold is named by the key of the command that placed it.** `hold.post` and `hold.void` take `hold`, that key. An
   agent knows it already, since it chose it.
5. **`hold.post`, all or part.** Without a quantity it posts every line as held. With `quantity` (a quantity hold) or
   `amount_minor` (a money hold), it posts that much of each line, the lines scaled alike; this is allowed only when
   every line of the hold moves the same amount, otherwise only the whole hold can be posted. More than held is refused,
   `hold.exceeded`, and the hold is unchanged (KER-020). The post is a new posted entry that points to the hold
   (`resolves_entry_id`); the hold's whole reservation is released at the same time, so a part post releases the rest
   (KER-014).
6. **`hold.void`.** A new void entry, with no lines, that points to the hold; the whole reservation is released.
7. **A hold is resolved once.** A second post or void is refused, `hold.resolved-once`, with how and by which key it
   was resolved (KER-021).
8. **Expiry is an event.** A hold whose `expires_at` has passed still counts until the job worker of `ledgerd` voids
   it, as the built-in actor `job`, with the reason "expired" and the key `expire:<hold>`. The same run gives the same
   result every time, because nothing changes without an event (KER-014, its third part).

## 7. Open points

- **The answer key and parties.** The simulator's answer key already keeps balances by party; holds and reversals it
  does not yet model. T4 and T6 extend it first, test first, so the property test has something independent to compare
  with.
- **The expiry job.** Section 4.1 names a `job` table, in the `control` schema (section 4), worked by `ledgerd`'s job
  worker (section 3). M2 creates the `control` schema with that table only, and a built-in actor `job`, so an expiry is
  an event of that actor (KER-014). **As built (task 4):** the actor `job` exists, but no `control` schema and no `job`
  table: with one kind of job, the worker asks the kernel every 15 seconds for the holds past their time and voids each
  as `job`. The table comes with the second kind of job (M7). Recorded at M2's exit, where the summary found the
  difference.
- **Merging** (KER-027) was planned as reads following a pointer; task 8 moves the duplicate's balances to the
  survivor by entries instead, so balances, floors and holds need no special reading. Settled.