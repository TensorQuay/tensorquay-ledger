# Verification report: M8, fix: a document out of the session's reach is not found

| | |
|---|---|
| Milestone | M8 |
| Task | A fix after task 8b-4: a command that names a document by its number or its command's key finds it only where its actor may see it (design `docs/design/m3-access-structure.md`, section 5.3) |
| Cases | The tests below |
| Date | 22 December 2026 |
| Base | `b4ffb20` (main, task 8b-4 merged) |
| Verdict | **Done** for the lookups listed below; three more, in the journal's commands, are open ("Not done"). Each promise was red first but the one that keeps what was there. The break series caught 11 of 11, and the 10 older breaks it touches are caught still. The whole check passes |

## What it is

**The worst case:** a role a business makes with its grants scoped `own` (its actors see only what they made) could
refund a sale another actor made. `own` limited what the role read, not what it acted on. Such a sale is now not found.

**The others:** the kernel's functions see every unit's documents, and where a command lands is checked only once it is
done. A command refused before it wrote was never checked, so its refusal could describe another shop's document: a
sale's status, and since task 8b-4 its day and its items. And a number that exists elsewhere was answered "not
permitted" where one that does not exist was "there is no ...", which told the two apart.

Now such a lookup finds a document only when the session may see it, by the document policy's own test: its unit is one
the session sees, or its actor made it and is scoped so. Otherwise the answer is the one for a number that does not
exist: the same code, exit code, rule, words and facts.

## What was changed

- **Core migration 0070** (`0070_reach.sql`): `kernel.in_reach(kernel.document)`, and four functions again, each with
  that one condition added and nothing else changed.
- **The stock module's migration 0003** (`0003_reach.sql`): `mod_stock.document_named` with the same condition, and one
  rule of its own: a transfer is also in reach at the unit it goes to, because its arrival is that shop's work. The
  rule is for transfers and that unit only, and is not in `kernel.in_reach`.
- **The design**, `m3-access-structure.md`, section 5.3: the rule, as built.
- **The counts of migrations** (70) in `schema.rs`, `migrate.rs` and `modules.rs`.

| Lookup | Commands | |
|---|---|---|
| `kernel.refund_of_named` | `refund.record`, `exchange.record` | fixed |
| `kernel.sale_document_named` | `payment.record`, `invoice.void`, `quote.accept` | fixed |
| in `kernel.reverse_refund` | `refund.reverse` | fixed |
| in `kernel.reverse_payment` | `payment.reverse` | fixed |
| `mod_stock.document_named` | `stock.move` (an arrival), `stock.adjust` (lost in transit), `stockcount.record`, `.post`, `.cancel` | fixed |
| `kernel.stock_document` | the stock module's calls | left: it is given only a number the stock module already found |
| the order lookup of `payout.record` | `payout.record` | left: it never refuses, it only lists the orders it did not match, and in the answer, which is given once the payout's landing is checked, at the root unit: only someone whose grant reaches there gets it |

**What a business may notice:** to refund, exchange, pay or void against a document, one must be able to read it. A role
with a write permission at a unit and no read permission there now finds nothing, in its own shop too. Every role the
packs and the core bring that sells or pays also reads its unit, so this is only a role of the business's own.

## What it must do

| Promise | Tests (`crates/ledgerd/tests/reach.rs`) |
|---|---|
| a role scoped `own` does not refund another actor's sale, and nothing is written; its own it refunds | `a_role_scoped_own_does_not_refund_another_actor_s_sale` |
| another shop's sale, to a refund: by number, by key, refunded or reversed | `another_shop_s_sale_is_not_found_by_a_refund` |
| to an exchange outside the window (no day), and of another item (no item codes) | `another_shop_s_sale_is_not_found_by_an_exchange` |
| another shop's refund, to `refund.reverse` | `another_shop_s_refund_is_not_found_by_its_reversal` |
| another shop's invoice, quote and payment; a sale named as an invoice says nothing of its type | `another_shop_s_invoice_quote_and_payment_are_not_found` |
| another shop's transfer and count | `another_shop_s_transfer_and_count_are_not_found` |
| a transfer is arrived by the shop it goes to; a third shop does not find it, by number or key | `a_transfer_is_arrived_where_it_goes_and_not_found_by_a_third_shop` |
| one's own shop's documents: refund, exchange and payment as before | `one_s_own_shop_s_documents_as_before` |

Each "not found" is compared whole with the answer to a made-up name in the same command.

**Two older tests changed**, because they asserted the old answer (`Forbidden`) for another shop's document:
`refunds.rs`, `a_refund_lands_in_the_sale_s_unit`, and `invoices.rs`, `staff_in_their_shop_only`. Each now asserts the
not-found words, and then that the same actor, given a second role that reads every shop, is still `Forbidden`: the
landing check keeps its test, for someone who may see a shop and not sell there.

## Run it again

```
scripts/capped cargo test -p ledgerd --test reach
verification/M8/fix-reach-mutations.sh     # exits 1 when every break is caught
scripts/check
```

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/fix-reach.red.log` | before any code: 7 of the 8 tests fail; the eighth keeps what was there |
| Green | `evidence/fix-reach.green.log` | the 8 pass |
| Green, neighbours | `evidence/fix-reach-neighbours.green.log` | `ledgerd`'s customers, fashion, invoices, migrate, modules, payouts, purchases, refunds, sales, sales service, stock and stock service: 287 tests |
| Green, schema | `evidence/fix-reach-schema.green.log` | 70 migrations, applied once (9 tests) |
| The whole check | `evidence/fix-reach-workspace.green.log` | `scripts/check`, run with `CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0` on a clean build: all passed; the tests (1567), the guard tests (74), the tool tests (71), break anchors (2117), secrets, the evidence audit |

## Breaks

`verification/M8/fix-reach-mutations.sh`, run by `scripts/verify` (`evidence/fix-reach-mutations.red.log`): 11 of 11.

| Break | Tests that fail |
|---|---|
| refund_of_named: the reach check removed | 3 (`another_shop_s_sale_is_not_found_by_an_exchange`, `another_shop_s_sale_is_not_found_by_a_refund`, `a_role_scoped_own_does_not_refund_another_actor_s_sale`) |
| sale_document_named: the reach check removed | 1 (`another_shop_s_invoice_quote_and_payment_are_not_found`) |
| reverse_refund: the reach check removed | 1 (`another_shop_s_refund_is_not_found_by_its_reversal`) |
| reverse_payment: the reach check removed | 1 (`another_shop_s_invoice_quote_and_payment_are_not_found`) |
| the stock lookup: the reach check removed | 2 (`another_shop_s_transfer_and_count_are_not_found`, `a_transfer_is_arrived_where_it_goes_and_not_found_by_a_third_shop`) |
| out of reach worded differently from not found | 3 (`another_shop_s_sale_is_not_found_by_an_exchange`, `another_shop_s_sale_is_not_found_by_a_refund`, `a_role_scoped_own_does_not_refund_another_actor_s_sale`) |
| the reach checked after the exchange's window and items | 1 (`another_shop_s_sale_is_not_found_by_an_exchange`) |
| the actor's own documents not in reach | 1 (`a_role_scoped_own_does_not_refund_another_actor_s_sale`) |
| the unit's documents not in reach, only the actor's own | 4 (`another_shop_s_invoice_quote_and_payment_are_not_found`, `another_shop_s_refund_is_not_found_by_its_reversal`, `another_shop_s_sale_is_not_found_by_a_refund`, `one_s_own_shop_s_documents_as_before`) |
| a transfer not in reach where it goes | 1 (`a_transfer_is_arrived_where_it_goes_and_not_found_by_a_third_shop`) |
| a transfer in reach at every unit | 2 (`another_shop_s_transfer_and_count_are_not_found`, `a_transfer_is_arrived_where_it_goes_and_not_found_by_a_third_shop`) |

**Older breaks**, run again, each caught (10 of 10). Eight changed text that the two migrations replace, and are
re-pointed to them; the two "lands nowhere" stand on the two older tests that changed:

| Script | Breaks | Evidence |
|---|---|---|
| `T4-stock-mutations.sh` | a count or a transfer named by its number only | `evidence/fix-reach-T4-key.red.log` |
| `T5b-invoices-mutations.sh` | the invoice not moved back when a payment is reversed; a payment lands nowhere | `evidence/fix-reach-T5b-reversed.red.log`, `evidence/fix-reach-T5b-landing.red.log` |
| `T5c-refunds-mutations.sh` | a refund of a reversed sale; a refund of a refund; a payment of a refunded invoice reversed; a credited invoice not moved back; `refund.reverse`'s two; a refund lands nowhere | `evidence/fix-reach-T5c-of.red.log`, `-T5c-paid`, `-T5c-credited`, `-T5c-undone`, `-T5c-landing` |

## Found on the way

- **A race between tests, fixed here** (`sales_service.rs`, `apply_world`): three tests replay the world at once and
  wrote its parts to one folder, so one could read a part another was writing, empty. It failed once here
  (`cus_009_purchase_history`: "the unit SHOP-BUGIS does not exist") while the machine was busy. Each call now has a
  folder of its own. The cause was read from the code; the failure was not reproduced on purpose.

## Not done

- **Three lookups of the journal's commands** have the same gap, since M2: `document.move`
  (`kernel.set_document_status`), `hold.post` and `hold.void` (`kernel.resolve_hold`), and `event.reverse`
  (`kernel.reverse_event`). Of the core's roles limited to a unit, the manager and the back-office agent hold them.
  Found when every migration was searched again for lookups by number or key; `event.reverse` needs a rule of its own,
  as an event may write in several units. Proposed as the next fix.
- **The command's own reach in the session** (a second setting, `ledger.write_units`, beside what the session reads), so
  a lookup could test where a command may write rather than what its actor reads. Not needed for any role the core or
  the packs bring.
