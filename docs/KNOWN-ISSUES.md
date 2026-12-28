# Known issues

What we know doesn't work yet, or not as you would expect, on `main`. Found by the first run over every milestone on one real
install, 22 December 2026. An issue leaves this list in the pull request that fixes it, with the test that shows it.

| What | Until it is fixed |
|---|---|
| **A backup is not encrypted.** It holds everything, customers' phone numbers too. | Keep it on an encrypted disk, or encrypt it yourself |
| **A change made directly in the database isn't always found.** The audit chain covers every event and what it wrote in the books from core migration 0082 on. A change to the books of earlier events, something added to them, or a change to their reason, source or time isn't found; nor is one to a customer, an item, a setting, a rule, a permission or a key. And somebody with the administrator's password can work out the whole chain anew | `tql audit verify` says from which event on the books are covered (`covered_from`). Note a `latest_hash` outside the machine now and then (OPERATING.md, "The nightly checks"). Keep the database's password to yourself, and compare a backup when in doubt; the fix is planned |


## Being fixed now

Found in the last days of December 2026, by working shops' weeks through by hand, through their platform's files, and for two years with 500
sales a day. Each fix is written, with a test that fails without it. A line goes when its fix is on `main`.

| What | Until it is fixed |
|---|---|
| **A shop registered for GST prints papers without its registration number,** so none of them is a tax invoice | Issue tax invoices where you do now |
| **A field of the class `internal`** is shown where it shouldn't be: that of a size or colour in the lists of goods, any of them in the events, also to agents | Don't rely on that class yet for what nobody else may read |
| **An order that was cancelled before its file came** leaves a question in the platform's next payout that nobody can answer | Close the task: its two rows come to nothing |
| **A shop that had sold before its first day here:** its first files and payouts bring in orders whose goods were never on the shelf that was counted | Export orders from the first day on, and leave a payout's question about older ones open |
| **A shop with many articles, about 8,000 or more in one place:** the nightly comparison of the books runs into the time limit, and a delivery of many new articles may too | The status says that the comparison failed. Smaller deliveries, up to twenty new articles each |
| **The report "Stock on hand" adds up every movement since the first day:** after some 180,000 sales it runs into the time limit and gives nothing | `tql stock list` and `tql balance list` answer at once |
