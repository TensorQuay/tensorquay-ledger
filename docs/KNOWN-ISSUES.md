# Known issues

What we know doesn't work yet, or not as you would expect, on `main`. Found by the first run over every milestone on one real
install, 22 December 2026. An issue leaves this list in the pull request that fixes it, with the test that shows it.

| What | Until it is fixed |
|---|---|
| **A backup is not encrypted.** It holds everything, customers' phone numbers too. | Keep it on an encrypted disk, or encrypt it yourself |
| **The invoice's PDF** has no seller's name, no description of the goods and no due date, and a sale has no receipt for the customer. | |
| **Nothing lists what waits for approval.** A person learns of a request only from who asked for it, and after seven days it expires. | Ask your agent for the number or the link (`tql approval get --request <number>`); the list is planned |
| **A change made directly in the database isn't always found.** Money or a day changed in the entries and the balances alike is noticed by neither the audit chain nor the nightly check, nor is a change to an event's reason, source or time. | Keep the database's password to yourself, and compare a backup when in doubt; the fix is planned |
