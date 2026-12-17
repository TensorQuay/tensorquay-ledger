# 0016. Stock is valued at average cost, in a table of its own, locked first

| | |
|---|---|
| Date | 15 December 2026 |
| Status | Proposed with M8's design (`../design/m8-shop-track.md`, sections 4.3 and 4.4); decided when that design merges |
| Concerns | Stock (P1-02); the kernel's lines and balances (0002), `write_entry` (0035), the nightly reconciliation (0032), the hash chain (0009) |

## Context

Phase 1's sketch says a sale posts cost of goods and Inventory "tagged with the variant", and that the average cost is
read from `balance`. The kernel can't do that today:

- **A line is a count of a variant or an amount of money, never both** (0002). About 60 places in 14 migrations read
  "`variant_id` is not null" as "this is a count".
- **`write_entry` checks that an entry balances before it reads or locks any balance** (0035), so a line's amount must be
  known before the posting starts.
- **Balances are locked in a fixed order within one entry,** but a sale is two entries. A sale and a receipt of the same
  variants could wait on each other.

## Decision

1. **`kernel.entry_line.values_variant_id`,** nullable, allowed only on a money line of an account flagged
   `valued_by_variant`. A quantity line with it is refused. `variant_id` keeps its one meaning.
2. **`kernel.valuation`** (account, variant, currency, amount, version) is kept by the posting function beside `balance`, and
   rebuilt and compared each night by `kernel.reconcile`.
3. **Average cost** = the valuation ÷ the variant's quantity on hand across every location. It is rounded to the cent,
   half away from zero, and the remainder stays, so value and quantity reach zero together. At zero on hand, the last
   receipt's cost.
   Below zero (back-orders), units beyond what is on hand are costed at the last cost; the next receipt covers them
   first, and its cost less theirs goes to cost of goods in its own event, so no guess stays in the valuation.
4. **`kernel.lock_valuations(variants)`** comes first in every valued event, in variant-id order. It returns the cost the
   event uses. A quantity line crossing between a location and a boundary account is refused unless the event holds that
   variant's lock. A move between locations needs none.
5. **The cost used goes into the event's result.** The hash chain covers the result, not the lines (0009), so history
   shows the cost and the chain proves it.

## Consequences

- Nothing old changes meaning: the 60 places, `balance`'s check, and reports over accounts are untouched.
- A refund with restock puts back its sale's cost, not today's average.
- A held sale is costed when it is posted.
- Every lock follows one order: valuations, counters (0015), balances, the event.

## What was considered and not chosen

- **Let a money line carry `variant_id`.** Each of the 60 places would silently become wrong for a valued line, and a
  missed one shows as a wrong figure, not an error.
- **A kernel-kept `variant` dimension on Inventory lines.** Two lists of the same thing, and every sale would sum the
  variant's past lines on the hot path.
