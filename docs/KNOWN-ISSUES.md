# Known issues

What we know doesn't work yet, or not as you would expect, on `main`. Found by the first run over every milestone on one real
install, 22 December 2026. An issue leaves this list in the pull request that fixes it, with the test that shows it.

| What | Until it is fixed |
|---|---|
| **The guided set-up and the shop's packs don't go together.** After `tql setup`, the packs that bring a shop's accounts are refused, because both make CASH, SALES and others. With the packs first, the set-up stops part-way. | For a shop, install the packs and leave the guided set-up out. The commands are below: [a shop without the guided set-up](#a-shop-without-the-guided-set-up) |
| **Goods counted before the stock pack is installed have no cost.** A sale of them fails ("the record could not be read or written"), and a receipt on top makes their average cost too low, for good. Stock that a shop already owns can't be entered with its cost. | Install the stock pack first, and bring in everything by `tql stock receive` |
| **The approval page shows amounts in cents:** `amount_minor 123400` is S$1,234.00. Times are in UTC. | Read amounts with care before you approve |
| **No single command brings an install back from its backup.** `scripts/restore` restores the record into a new database server, not into an install. | Try a restore before you need one |
| **An amount limit on a role holds for journals only,** and there only in its own currency. On sales, invoices, refunds and payouts it is accepted and does nothing. | For sales, a rule in its place: `tql rule set --code cap --applies-to command:sale.record --effect refuse --condition 'payments.sum(p, p.amount) > 100.00' --roles till --key cap-1`, with your own role and amount. An invoice has no payments, so this rule doesn't hold one |
| **A backup is not encrypted.** It holds everything, customers' phone numbers too. | Keep it on an encrypted disk, or encrypt it yourself |
| **A profile of a shop with locations can't be applied** to another business. | Set the second one up by itself |
| **Only the owner can add customers,** consents, notes and planned contacts: the customers pack gives no other role the permission. | `tql permission set --role manager --resource group:customers --scope unit --key customers-1` |
| **The invoice's PDF** has no seller's name, no description of the goods and no due date, and a sale has no receipt for the customer. | |

## A shop without the guided set-up

First the packs, in this order. They are in `packs/`; on an install, `scripts/ledgerd --name <install> pack install <file>`:
`reference/ref-stock-country-1.0.toml`, `reference/ref-sales-country-1.0.toml`, `domain/stock-1.0.toml`,
`domain/sales-1.0.toml`, `domain/customers-1.0.toml`. The two reference packs bring the accounts and 9% GST; they are made for
trying Ledger, not for filing a return.

Then the shop, its settings, and the cash it begins with, here 200.00:

```
tql unit add --code SHOP-BUGIS --name Bugis --under ROOT --key shop-1
tql location add --code LOC-BUGIS --name Bugis --kind shop --unit SHOP-BUGIS --key shop-2
tql setting set --code sales.sales_account --value SALES --key shop-3
tql setting set --code sales.customers_boundary --value BND-CUSTOMERS --key shop-4
tql setting set --code sales.receivable_account --value RECEIVABLE --key shop-5
tql setting set --code sales.method.cash --value CASH --key shop-6
tql setting set --code sales.method.card --value CARD-CLEARING --key shop-7
tql setting set --code sales.method.bank --value BANK --key shop-8
tql setting set --code tax.rounding --value line --key shop-9            # or document, as your accountant says
tql account add --code OPENING --name Opening --kind money --currency SGD --allow-negative true --key shop-10
tql journal post --kind money --line account=CASH,amount_minor=20000,currency=SGD --line account=OPENING,amount_minor=-20000,currency=SGD --key shop-11
```

After that: `tql item add`, `tql party add` for a supplier, `tql stock receive`, and `tql sale record`.
