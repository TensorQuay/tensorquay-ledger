# An online shop's first day, and every morning after

For the owner of a small shop that sells on its own website, or the agent that works for them. You type nothing over: Ledger takes the files your shop's
platform exports. Every command on this page is run, in this order, by `scripts/end-to-end`, on the files in `examples/online-shop`. The shop in them sells
shirts and bags from one stockroom, **and has never given its goods a number.** You don't need to either.

You have an installed Ledger ([Install on one machine](OPERATING.md#install-on-one-machine)). `tql` talks to it; `ledgerd` is for the person who runs the machine: on an install,
write `scripts/ledgerd --name <your install>` for it.

- **Use each file as you downloaded it.** Opened and saved in a spreadsheet, order numbers of thirteen digits are rounded, and Ledger refuses the file.
- **Look before you apply.** `import preview` says row by row what would be booked, and books nothing.
- **The same file twice does no harm.** What is in the books is passed over.
- **`--key`** is a name you choose for this one thing you do. Sent twice, it is done once.

## Once

**1. What a shop needs,** in this order. ([What each one brings](SHOP-DAY.md#before-you-open-once))

```sh
ledgerd pack install packs/country/sg-1.2.toml
ledgerd pack install packs/domain/stock-1.6.toml
ledgerd pack install packs/domain/customers-1.2.toml
ledgerd pack install packs/domain/sales-1.5.toml
ledgerd pack install packs/trade/fashion-retail-1.1.toml
```

**2. Your shop.** One place, what your bank had on the first morning, and what your platform still owed you then:

```toml
[setup]
format = 1
currency = "SGD"
first_day = "2026-12-14"
money = ["BANK", "PLATFORM-CLEARING"]
roles = ["manager"]

[[locations]]
code = "HOME"
name = "Stockroom"

[opening_cash]
BANK = "1500.00"
PLATFORM-CLEARING = "52.10"
```

```sh
tql setup --answers setup.toml
```

- **What the platform owes you** is on its page for payouts, often in several figures. On the first morning, before the first order of that day, add up: the
  money that waits for a payout, each payout that is planned and not sent yet, and what the platform holds back as a reserve, if it does. The shop in
  these files has one figure, S$52.10. You begin with a new shop? Write `"0"`.
- **To check it:** export all transactions that morning. The `Net` of the rows whose payout is pending or scheduled, added up, is the same sum without the
  reserve. `Net`, not `Amount`: the fees are off already.
- **A payout that is sent and isn't in your bank yet:** add it to `BANK`, not to the platform's figure. That is common: a payout sent on Friday reaches
  the bank one to three working days later. So look at the payouts of the last three working days.

Then where the platform's money goes. What your customers pay waits at the platform until it pays you out; it keeps a fee. The last line says that you aren't registered for GST,
from your `first_day`, the same day as in the answers above:

```sh
tql setting set --code sales.method.card --value PLATFORM-CLEARING --key set-1
tql setting set --code sales.payout_clearing_account --value PLATFORM-CLEARING --key set-2
tql setting set --code sales.payout_account --value BANK --key set-3
tql setting set --code sales.fee_account --value FEES --key set-4
tql setting set --code sales.shipping_account --value SALES --key set-5
tql setting set --code tax.registered --value false --valid-from 2026-12-14 --key set-6
```

**3. What you sell.** On your platform: Products, Export, all products.

```sh
tql import upload products.csv --kind products --key goods-up
tql import map --batch IMP-000001 --proposed --fixed "source:myshop" --key goods-map
tql import preview --batch IMP-000001 --key goods-look
tql import apply --batch IMP-000001 --key goods
```

Each product is one item, each size a variant. As the file has no numbers for them, Ledger makes them from the names: `LINEN-SHIRT-S`, `TOTE-BAG`. `source` is a
word you choose for this platform. Type the same one every time.

**4. What stands on the shelf, and what it cost you.** With one stockroom, both stand in the same file:

```sh
tql import upload products.csv --kind stock_levels --key shelf-up
tql import map --batch IMP-000002 --proposed --fixed "source:myshop;location:LOC-HOME;effective_at:2026-12-14T00:00:00+08:00" --key shelf-map
tql import preview --batch IMP-000002 --key shelf-look
tql import apply --batch IMP-000002 --key shelf
```

- **`effective_at` is the start of your first day:** export the file before the first order of that day, so that the day's sales take their goods from it.
- **What was sold before that morning isn't on the shelf,** also if it still lies there to be sent. The platform's file leaves it out; if you count by hand, put it
  aside first.
- **More than one stockroom:** use the platform's inventory file for this step, and the products file as `--kind stock_costs` after it.
- **You don't know what something cost?** Leave the cell empty. It comes in, and `tql stock uncosted` reminds you.
- **Better than any file is a count.** Do one in the first weeks: [Once a month: count the shelf](SHOP-DAY.md#once-a-month-count-the-shelf).

## Every morning: the orders

Orders, Export, since the last time or a day too many:

```sh
tql import upload orders-monday.csv --kind orders --key monday-up
tql import map --batch IMP-000003 --proposed --fixed "source:myshop;location:LOC-HOME;method.shop-payments:card" --key monday-map
tql import preview --batch IMP-000003 --key monday-look
tql import apply --batch IMP-000003 --key monday
```

Three orders are booked, each with its goods, its shipping and its day. Order 1004 isn't paid yet, so it is left out, and the answer says so. Order 0998
was paid on Saturday, before your first day: it is left out too, as its goods weren't on the shelf you counted, and what the platform owed you has its money.
This shop isn't registered for GST, and said so above, so no line has any. A registered one (it installs `packs/country/sg-papers-1.1.toml` too: [why](OPERATING.md#packs)) adds `tax_code:SR;` to what stands behind
`--fixed`, and `export_tax_code:ZR;` if it sends goods abroad.

The next day you export again, from Monday on. Order 1004 is paid now. Order 1003 was cancelled in the night and the money given back:

```sh
tql import upload orders-tuesday.csv --kind orders --key tuesday-up
tql import map --batch IMP-000004 --proposed --fixed "source:myshop;location:LOC-HOME;method.shop-payments:card" --key tuesday-map
tql import preview --batch IMP-000004 --key tuesday-look
tql import apply --batch IMP-000004 --key tuesday
```

1001 and 1002 are passed over. 1004 is booked. For 1003 the money is given back and the bag stands on the shelf again, as it had not been sent.

**What the preview may ask you, once:**

| It says | You do |
|---|---|
| an article nobody knows, and how many orders wait for it | answer with the command it shows; then apply the file again |
| "30.00 of 109.00 was given back" | say which goods came back: `tql refund record` |
| "LOC-HOME has 0 of ... available" | what somebody sent back was sold again, or a delivery isn't in yet: enter it, then export the orders again and bring that file in |
| "the order doesn't add up" | look at it on the platform; leave it, or record it by hand with `--source myshop --outside-ref` and the platform's `Id`, so that no later file books it again |
| "sold for less than it cost" | was that meant? |
| "paid on ..., before your first day" | nothing: that is right |

## When the platform pays you

Payouts, Export, all transactions:

```sh
tql import upload payouts.csv --kind payout_transactions --key payout-up
tql import map --batch IMP-000005 --proposed --fixed "source:myshop" --key payout-map
tql import preview --batch IMP-000005 --key payout-look
tql import apply --batch IMP-000005 --key payout
```

Compare one figure with your bank: what the payout says it sent, here S$215.55. The fees, S$8.55, are booked beside it.

**An order from before your first day** comes out of what the platform owed you, and asks nothing. But S$10.00 of order 0998 was given back on Tuesday. The books never
had that sale, so no refund can be recorded of it, and a task asks you (`tql task list`). Post it, out of the platform's money and into your sales, on its day:

```sh
tql journal post --kind money --line account=SALES,amount_minor=1000,currency=SGD --line account=PLATFORM-CLEARING,amount_minor=-1000,currency=SGD --effective-at 2026-12-15T14:30:00+08:00 --key back-0998
```

`amount_minor` is in cents. Then close the task: `tql task close --task <its id> --note "posted"`. If the goods came back too, they go on the shelf with
`tql stock adjust --reason found`.

**Registered for GST, and your platform's bill for its fees shows Singapore GST?** Say so once, before the first payout, or you don't get that GST back:
`tql setting set --code sales.fee_tax_code --value TX --valid-from <your first day>`. A bill without it: leave this unset.

## What you have now

```sh
tql balance list
tql report run --code stock-on-hand
tql approval list
```

`BANK` is what your bank says. `PLATFORM-CLEARING` is what the platform still owes you: here S$64.00, order 1004, which comes with the next payout. The report is what must
stand on the shelf.

## Where to look next

- **Sales that aren't on the website** (a market, a friend): [You sell](SHOP-DAY.md#you-sell).
- **An agent that brings the files in for you:** it prepares and previews them, and you apply them. A refund of more than S$150.00 it asks you for: you run this shop
  alone, so you decide it. [What your agent may do](OPERATING.md#what-your-agent-may-do).
- **What a file with your buyers' names in it leaves behind:** nothing, once its orders are booked. [Imports](OPERATING.md#imports).
- **A copy of everything somewhere else:** [Backup and restore](OPERATING.md#backup-and-restore). Do this in the first week.
