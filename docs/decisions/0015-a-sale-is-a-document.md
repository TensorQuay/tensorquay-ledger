# 0015. A sale is a document, written by one kernel function in one event

| | |
|---|---|
| Date | 15 December 2026 |
| Status | Proposed with M8's design (`../design/m8-shop-track.md`, section 5.2); decided when that design merges |
| Concerns | Sales and invoices (P1-03); the kernel's documents (0008, 0011) and `write_entry` (0035); the orders import |

## Context

Phase 1 says a sale is one event: its document, its lines, a quantity entry and a money entry. Reading the kernel found
four gaps:

- **`write_entry` gives every entry a new `journal` document,** except a reversal or a hold's post. A sale's two entries
  would sit under two journals, not under the sale.
- **Nothing links documents.** A refund can't name its sale, nor a payment its invoice.
- **Nothing holds an outside reference.** Two overlapping exports from an online shop would make one order two sales.
  The import's row key can't see it, because each file is new.
- **The event row is written last** (0003). Writes of one business are not serialised before their counter and
  balance locks, so the order in which they are taken must be fixed.

## Decision

1. **`kernel.record_sale` and its siblings** (`record_invoice`, `record_payment`, `record_refund`, `record_exchange`,
   `record_receipt`, `record_count`, `record_payout`) each do the whole of their work in one function, one transaction and
   one event. A module checks its rules at the gate, then calls one function.
2. **`write_entry` takes a kernel-only `document_id`.** Callers can't set it. The document must have been made by the
   current event, so an entry is never put under an older document.
3. **`kernel.document` gains `source` and `outside_ref`,** unique per business and source where present. The database
   refuses a second sale for one order.
4. **`kernel.document_link`** (from, to, kind, event) is append-only. Its kinds are data from the modules' domain packs.
5. **Within an event, documents are created in document-type order.** With decision 0016, every lock in the system
   follows one order: valuations, counters, balances, the event's own lock.

## Consequences

- A half-done sale can't exist. A planted fault between the entries leaves nothing.
- A refund over what is left of its sale is refused by summing its links.
- The orders import keys an order by its outside reference; `on_duplicate: update` is refused for orders.
- Phase 2's e-invoices read the same documents and links; no data moves.

## What was considered and not chosen

- **Loose entries under a document the module makes first.** Two steps a caller could split; a crash between them leaves
  a document without its entries.
- **The outside reference in the import's batch only.** The import would stop a duplicate, but a sale recorded by another
  path (an agent, `tql`) with the same order would not be stopped.
