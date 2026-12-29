# A shop's first day, and every day after

For the owner of a small shop, or the agent that works for them. Every command on this page is run, in this order, by
`scripts/end-to-end`: what stands here works. The shop is a shoe shop in Bugis; put your own names in their place.

You have an installed Ledger ([Install on one machine](OPERATING.md#install-on-one-machine)) or the one of the
[README](../README.md#trying-it). `tql` talks to it. `ledgerd` is for the person who runs the machine: on an install,
write `scripts/ledgerd --name <your install>` for it.

- **Every answer says what was booked:** on your screen as a table, to a program as JSON (`--output json` for you too). `--dry-run` at the end of any
  command shows it and books nothing.
- **`--key`** is a name you choose for this one thing you do. Sent twice, by a shaky hand or a lost connection, it is done once.
- **Nothing is erased.** What was typed wrong is reversed by a second entry, and both stay to be seen.

## Before you open: once

**1. What a shop needs.** Packs bring the accounts, roles, rules and reports of a trade. A shop takes these, in this order:

```sh
ledgerd pack install packs/country/sg-1.2.toml
ledgerd pack install packs/domain/stock-1.6.toml
ledgerd pack install packs/domain/customers-1.2.toml
ledgerd pack install packs/domain/sales-1.5.toml
ledgerd pack install packs/trade/fashion-retail-1.1.toml
```

- **The first is Singapore's:** the accounts, such as `INVENTORY` and `CASH`, GST by date, and a registered shop's
  GST return. No accountant has reviewed it yet.
- **The next three are the shop:** stock, customers, sales.
- **The last one is for clothes, shoes and bags:** sizes, seasons, what sells through. Leave it out if you sell something else.

**2. Your shop.** Write `setup.toml`, or let `tql setup` ask you each question:

```toml
[setup]
format = 1
currency = "SGD"
first_day = "2026-12-14"
money = ["CASH", "BANK"]
roles = ["manager"]

[[locations]]
code = "BUGIS"
name = "Bugis shop"

[opening_cash]
CASH = "200.00"
BANK = "3000.00"
```

```sh
tql setup --answers setup.toml
```

Its answer ends with `next`: what only you can say. For this page, four of them: customers who pay later owe on
`RECEIVABLE`, they have 14 days, card payments wait on an account of their own until the bank has them, and the shop isn't registered for GST.
That last one begins on your `first_day`, the same day as in the answers above:

```sh
tql setting set --code sales.receivable_account --value RECEIVABLE --key set-1
tql setting set --code sales.invoice_terms_days --value 14 --key set-2
tql setting set --code sales.method.card --value CARD-CLEARING --key set-3
tql setting set --code tax.registered --value false --valid-from 2026-12-14 --key set-4
```

**You are registered for GST?** Give the number and the day instead, and `tax_code=SR` on each line you sell: [Singapore's pack](OPERATING.md#packs).
Install `packs/country/sg-papers-1.1.toml` as well, and give your address (`tax.business_address`): your receipts and invoices then show both, as the
tax authority asks.

**3. What you sell.** An item is a style; each size is a variant with a code (`sku`) of its own:

```sh
tql item add --code COURT --name "Court shoe" --kind good --variant sku=COURT-38,attributes=size:38 --variant sku=COURT-39,attributes=size:39 --key goods-1
tql item add --code TOTE --name "Tote bag" --kind good --variant sku=TOTE --key goods-2
```

**4. What stands on the shelf already,** counted, with what a pair cost you:

```sh
tql stock open --line location=LOC-BUGIS,sku=COURT-38,quantity=6,unit_cost=46.00 --line location=LOC-BUGIS,sku=COURT-39,quantity=4,unit_cost=46.00 --key shelf-1
```

**5. Who works with you.** A person gets a role at a place, and a key of their own. `staff` may sell; what is unusual waits for you:

```sh
tql actor add --code mei --kind person --display-name "Mei" --key people-1
tql role grant --actor mei --role staff --units BUGIS --key people-2
tql credential issue --actor mei --label "Mei's till" --key people-3
```

The key is shown once; you don't need it again. At this machine Mei puts it in a file only she can read, and names that file in `LEDGER_CREDENTIAL_FILE`. From
a machine of her own she reaches the ledger only [over https](OPERATING.md#over-https-for-the-shops-other-machines): set that up first.

## A delivery comes

```sh
tql party add --code ORCHARD --kind organisation --name "Orchard Supply" --roles supplier --key supplier-1
tql stock receive --location LOC-BUGIS --supplier ORCHARD --line sku=COURT-38,quantity=10,unit_cost=46.00 --line sku=TOTE,quantity=5,unit_cost=40.00 --key delivery-1
```

The goods are on the shelf, and `RECEIVED-NOT-BILLED` says what you owe for them until the supplier's bill is paid. They came yesterday and you type
it today? Add `--effective-at 2026-12-14T15:00:00+08:00`: they stand on their own day.

This shop isn't registered for GST, so the cost is what you pay, GST in it. Once you are registered, type the cost before GST and add `tax_code=TX` to
the line, and the tax invoice's number and day: you get the GST back ([more](OPERATING.md#gst-on-what-you-buy)).

## You sell

```sh
tql sale record --location LOC-BUGIS --line sku=COURT-38,quantity=1,unit_price=109.00 --payment method=cash,amount=109.00 --key sale-1
tql sale record --location LOC-BUGIS --line sku=COURT-39,quantity=1,unit_price=109.00,discount=10.00 --line sku=TOTE,quantity=1,unit_price=99.00 --payment method=card,amount=198.00 --key sale-2
```

The first paid in cash, the second by card. PayNow is `method=paynow`.

The answer's `document` is the receipt's number, here `S-000001` and `S-000002`. As a page to print or send:

```sh
tql document render --number S-000001 --format pdf --file receipt.pdf
```

The money and the goods must agree: a payment one dollar short, or a pair that isn't there, is refused, and the answer says why.

## Something comes back

Money back on the card for the bag of the second sale, and the bag on the shelf again:

```sh
tql refund record --of S-000002 --line sku=TOTE,quantity=1 --restock true --payment method=card,amount=99.00 --reason "Changed her mind" --key back-1
```

A size changed for another, at the same price:

```sh
tql exchange record --of S-000001 --return sku=COURT-38,quantity=1 --line sku=COURT-39,quantity=1,unit_price=109.00 --payment method=cash,amount=0.00 --key back-2
```

## A customer pays later

```sh
tql customer add --code OFFICE --kind organisation --name "Office Pte Ltd" --key customer-1
tql invoice issue --party OFFICE --location LOC-BUGIS --line sku=COURT-38,quantity=2,unit_price=109.00 --key invoice-1
tql payment record --invoice I-000001 --method bank --amount 218.00 --key paid-1
```

## The evening

```sh
tql balance list
tql report run --code stock-on-hand
tql approval list
```

`CASH` is what must lie in the drawer. The report is what must stand on the shelf. The last one is what waits for your yes:
[from your phone](OPERATING.md#approve-from-a-phone-or-a-computer), or

```
tql approval approve --request <its number>
```

If you are enrolled on the page, what your own agent asked is decided there only: the answer gives you the link, and so does
`tql approval list` for each that waits (`approval_url`).

## Money that isn't a sale

Three things the till doesn't see. Each is an entry of its own, in cents: what comes in, and the same with a minus where it goes out.

```sh
tql journal post --kind money --line account=BANK,amount_minor=10000,currency=SGD --line account=CASH,amount_minor=-10000,currency=SGD --key to-the-bank-1
tql journal post --kind money --line account=BANK,amount_minor=9702,currency=SGD --line account=FEES,amount_minor=198,currency=SGD --line account=CARD-CLEARING,amount_minor=-9900,currency=SGD --key cards-1
tql journal post --kind money --line account=RECEIVED-NOT-BILLED,amount_minor=66000,currency=SGD,party=ORCHARD --line account=BANK,amount_minor=-66000,currency=SGD --key supplier-paid-1
```

- **You take cash to the bank:** S$100.00 leave the drawer.
- **The card money arrives:** S$99.00 less the S$1.98 the card company keeps. `CARD-CLEARING` is what is still on its way; PayNow has `PAYNOW-CLEARING`.
- **You pay the supplier:** S$660.00, all of the delivery above. What you still owe each supplier stands in `tql balance list`.

## Once a month: count the shelf

```sh
tql stockcount open --location LOC-BUGIS --key count-1
tql stockcount record --count SC-000001 --line sku=COURT-38,counted=14 --line sku=COURT-39,counted=2 --line sku=TOTE,counted=5 --key count-2
tql stockcount post --count SC-000001 --key count-3
```

What is missing is booked as a loss, at its cost, with the count as its reason.

## It was typed wrong

The bag cost S$99.00 and the till has 9.90. Take the wrong sale back whole, then record the right one. A document is named
by its number, or by the key you gave it:

```sh
tql sale record --location LOC-BUGIS --line sku=TOTE,quantity=1,unit_price=9.90 --payment method=cash,amount=9.90 --key sale-3
tql refund record --of sale-3 --line sku=TOTE,quantity=1 --restock true --payment method=cash,amount=9.90 --reason "The price was 99.00" --key undo-1
tql sale record --location LOC-BUGIS --line sku=TOTE,quantity=1,unit_price=99.00 --payment method=cash,amount=99.00 --key sale-4
```

The drawer is right again, and all three stay to be seen. A refund, a payment and an invoice have their own way back:
`tql refund reverse`, `tql payment reverse`, `tql invoice void`.

## Where to look next

- **Any command:** `tql commands` lists them, `tql describe sale record` says what one takes, with an example.
- **An agent that does this for you,** and what it may do alone: [What your agent may do](OPERATING.md#what-your-agent-may-do).
- **Old lists from your last system:** [Imports](OPERATING.md#imports). **For the accountant:** [The accountant's file](OPERATING.md#the-accountants-file).
- **The nightly check, and a copy of everything somewhere else:** [Backup and restore](OPERATING.md#backup-and-restore). Do this in the first week.
