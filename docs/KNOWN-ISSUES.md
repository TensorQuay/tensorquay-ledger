# Known issues

What we know doesn't work yet, or not as you would expect, on `main`. Found by the first run over every milestone on one real
install, 22 December 2026. An issue leaves this list in the pull request that fixes it, with the test that shows it.

| What | Until it is fixed |
|---|---|
| **Goods counted before the stock pack is installed have no cost.** A sale of them fails ("the record could not be read or written"), and a receipt on top makes their average cost too low, for good. Stock that a shop already owns can't be entered with its cost. | Install the stock pack first, and bring in everything by `tql stock receive` |
| **The approval page shows amounts in cents:** `amount_minor 123400` is S$1,234.00. Times are in UTC. | Read amounts with care before you approve |
| **No single command brings an install back from its backup.** `scripts/restore` restores the record into a new database server, not into an install. | Try a restore before you need one |
| **An amount limit on a role holds for journals only,** and there only in its own currency. On sales, invoices, refunds and payouts it is accepted and does nothing. | For sales, a rule in its place: `tql rule set --code cap --applies-to command:sale.record --effect refuse --condition 'payments.sum(p, p.amount) > 100.00' --roles till --key cap-1`, with your own role and amount. An invoice has no payments, so this rule doesn't hold one |
| **A backup is not encrypted.** It holds everything, customers' phone numbers too. | Keep it on an encrypted disk, or encrypt it yourself |
| **Only the owner can add customers,** consents, notes and planned contacts: the customers pack gives no other role the permission. | `tql permission set --role manager --resource group:customers --scope unit --key customers-1` |
| **The invoice's PDF** has no seller's name, no description of the goods and no due date, and a sale has no receipt for the customer. | |
