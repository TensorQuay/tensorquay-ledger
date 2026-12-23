# Known issues

What we know doesn't work yet, or not as you would expect, on `main`. Found by the first run over every milestone on one real
install, 22 December 2026. An issue leaves this list in the pull request that fixes it, with the test that shows it.

| What | Until it is fixed |
|---|---|
| **A backup is not encrypted.** It holds everything, customers' phone numbers too. | Keep it on an encrypted disk, or encrypt it yourself |
| **Only the owner can add customers,** consents, notes and planned contacts: the customers pack gives no other role the permission. | `tql permission set --role manager --resource group:customers --scope unit --key customers-1` |
| **The invoice's PDF** has no seller's name, no description of the goods and no due date, and a sale has no receipt for the customer. | |
| **A pack stays once you, or a profile, have set one of its settings:** a value can't be taken back yet. | A pack that stays does nothing by itself; leave it |
