"""The shop: stock, sales, GST, invoices, quotes, refunds, a payout, counts, customers."""
import json

from harness import fresh


def a_shops_work(shop, sums):
    shop.section("the shop: stock, sales, GST, invoices, refunds, payouts, customers")
    for a, b in (
        ("sales.sales_account", "SALES"),
        ("sales.customers_boundary", "BND-CUSTOMERS"),
        ("sales.receivable_account", "RECEIVABLE"),
        ("sales.invoice_terms_days", "14"),
        ("sales.method.cash", "CASH"),
        ("sales.method.card", "CARD-CLEARING"),
        ("sales.method.bank", "BANK"),
        ("sales.payout_clearing_account", "PLATFORM-CLEARING"),
        ("sales.payout_account", "BANK"),
        ("sales.fee_account", "FEES"),
        ("sales.fee_tax_code", "TX"),
        ("tax.input_account", "GST-INPUT"),
        ("tax.rounding", "line"),
        ("customers.registry_valid_days", "21"),
    ):
        shop.do(f"setting set --code {a} --value {b}", what=f"setting: {a} = {b}")
    shop.read("setting list", what="the settings are listed", test=lambda x: "RECEIVABLE" in json.dumps(x))
    shop.read("setting get --code tax.rounding", what="one is read", test=lambda x: x["value"] == "line")
    for c, n, t, u in (
        ("LOC-STORE", "Stockroom", "stockroom", "RETAIL"),
        ("LOC-BUGIS", "Bugis shop", "shop", "SHOP-BUGIS"),
        ("LOC-TAMP", "Tampines shop", "shop", "SHOP-TAMP"),
        ("LOC-TRANSIT", "On the way", "in-transit", "RETAIL"),
    ):
        shop.do(f"location add --code {c} --name '{n}' --kind {t} --unit {u}", what=f"location {c}")
    shop.do(
        "item add --code SHOE --name 'Court shoe' --kind good --variant sku=SHOE-38-BLK "
        "--variant sku=SHOE-39-BLK --category footwear --season core",
        what="the shoe, sizes 38 and 39",
    )
    shop.do(
        "item add --code BAG --name 'Tote bag' --kind good --variant sku=BAG-1 --category bag",
        what="the bag",
    )

    def recv(loc, lines, who="mgr"):
        shop.do(
            f"stock receive --location {loc} --supplier P-SUP "
            + " ".join((f"--line sku={s},quantity={q},unit_cost={c / 100:.2f}" for s, q, c in lines)),
            who=who,
            what="received at " + loc + ": " + ", ".join((f"{q} {s}" for s, q, _ in lines)),
        )
        for s, q, c in lines:
            sums.move(loc, s, q)
            sums.move("BND-SUPPLIERS", s, -q)
            sums.book(INVENTORY=q * c, RECEIVED_NOT_BILLED=-q * c)

    recv("LOC-STORE", [("SHOE-38-BLK", 20, 2600), ("SHOE-39-BLK", 10, 2600), ("BAG-1", 5, 4000)])
    shop.do(
        "stock move --from LOC-STORE --to LOC-BUGIS --line sku=SHOE-38-BLK,quantity=8 "
        "--line sku=SHOE-39-BLK,quantity=4 --line sku=BAG-1,quantity=2",
        who="mgr",
        what="moved to Bugis: 8, 4 and 2",
    )
    for s, q in (("SHOE-38-BLK", 8), ("SHOE-39-BLK", 4), ("BAG-1", 2)):
        sums.move("LOC-STORE", s, -q)
        sums.move("LOC-BUGIS", s, q)
    m = shop.do(
        "stock move --from LOC-STORE --to LOC-TAMP --by-transit true --line sku=SHOE-38-BLK,quantity=5",
        who="mgr",
        what="5 on their way to Tampines",
    )
    shop.do("unit close --unit SHOP-TAMP", code=2, what="a shop with goods on their way to it doesn't close")
    shop.do(f"stock move --of {m.get('document')}", who="mgr", what="and arrived")
    sums.move("LOC-STORE", "SHOE-38-BLK", -5)
    sums.move("LOC-TAMP", "SHOE-38-BLK", 5)
    shop.do("unit close --unit SHOP-TAMP", code=2, what="nor one with goods in it")
    shop.do(
        "stock move --from LOC-BUGIS --to LOC-TAMP --line sku=BAG-1,quantity=3",
        who="mgr",
        code=2,
        what="3 bags can't leave: there are 2",
    )
    COST = {"SHOE-38-BLK": 2600, "SHOE-39-BLK": 2600, "BAG-1": 4000}

    # q units out to a customer (below zero: back)
    def goods(loc, sku, q):
        sums.move(loc, sku, -q)
        sums.move("BND-CUSTOMERS", sku, q)
        sums.book(COGS=q * COST[sku], INVENTORY=-q * COST[sku])


    def takings(gross, tax, **pay):
        sums.book(SALES=-(gross - tax), GST_OUTPUT=-tax, **pay)

    def L(sku, units, price, tax="SR", discount=None):
        line = f"--line sku={sku},quantity={units},unit_price={price},tax_code={tax}"
        return line + (f",discount={discount}" if discount else "")

    s1 = shop.do(
        "sale record --location LOC-BUGIS "
        + L("SHOE-38-BLK", 1, "59.00")
        + " --payment method=cash,amount=59.00",
        who="bugis",
        what="sale: one pair, S$59.00 cash",
    )
    goods("LOC-BUGIS", "SHOE-38-BLK", 1)
    takings(5900, 487, CASH=5900)
    s2 = shop.do(
        "sale record --location LOC-BUGIS "
        + L("SHOE-39-BLK", 2, "59.00", discount="10.00")
        + " --payment method=card,amount=108.00",
        who="bugis",
        what="sale: two pairs, S$10.00 off, by card",
    )
    goods("LOC-BUGIS", "SHOE-39-BLK", 2)
    takings(10800, 892, CARD_CLEARING=10800)
    shop.do(
        "sale record --location LOC-BUGIS "
        + L("BAG-1", 1, "99.00", "ZR")
        + " --payment method=cash,amount=50.00 --payment method=card,amount=49.00",
        who="bugis",
        what="sale: a bag for export, two ways to pay, no GST",
    )
    goods("LOC-BUGIS", "BAG-1", 1)
    takings(9900, 0, CASH=5000, CARD_CLEARING=4900)
    shop.do(
        "sale record --location LOC-BUGIS "
        + L("SHOE-38-BLK", 1, "59.00")
        + " --payment method=cash,amount=58.00",
        who="bugis",
        code=2,
        what="a payment one dollar short is refused",
    )
    shop.do(
        "sale record --location LOC-BUGIS "
        + L("SHOE-38-BLK", 99, "59.00")
        + " --payment method=cash,amount=5841.00",
        who="bugis",
        code=2,
        what="99 pairs can't be sold",
    )
    shop.do(
        "sale record --location LOC-TAMP "
        + L("SHOE-38-BLK", 1, "59.00")
        + " --payment method=cash,amount=59.00",
        who="bugis",
        code=5,
        what="Bugis staff can't sell at Tampines",
    )
    held = shop.do(
        "sale record --location LOC-BUGIS "
        + L("SHOE-38-BLK", 1, "59.00", discount="20.00")
        + " --payment method=cash,amount=39.00",
        who="bugis",
        code=3,
        what="a third off by staff waits for approval",
    )
    shop.do(
        f"approval reject --request {held['facts']['request']} --reason 'Too much'",
        dry=False,
        what="and is refused",
    )
    shop.do(
        "sale record --location LOC-BUGIS "
        + L("SHOE-38-BLK", 1, "59.00")
        + f" --payment method=cash,amount=59.00 --effective-at {shop.day(-1)}T18:00:00+08:00",
        who="bugis",
        code=3,
        what="yesterday's sale by staff waits too",
    )
    shop.read(
        f"document get --number {s1.get('document')}",
        who="mgr",
        what="the sale is found by its number",
        test=lambda x: x["found"],
    )
    # invoices, payments, quotes
    shop.do(
        "customer add --code C-TRY --kind person --name Try",
        who="mgr",
        what="a manager may add a customer",
    )
    shop.do(
        "customer add --code C-SHOP --kind organisation --name 'Office Pte Ltd' "
        "--consent channel=email,status=given,source=form,evidence=signed",
        what="a business customer, with consent",
    )
    i1 = shop.do(
        "invoice issue --party C-SHOP --location LOC-BUGIS "
        + L("SHOE-39-BLK", 1, "59.00")
        + " --prices-include-tax true",
        who="mgr",
        what="an invoice of S$59.00",
    )
    goods("LOC-BUGIS", "SHOE-39-BLK", 1)
    takings(5900, 487, RECEIVABLE=5900)
    I = i1.get("document") or i1.get("invoice")
    p1 = shop.do(
        f"payment record --invoice {I} --method bank --amount 30.00",
        who="mgr",
        what="S$30.00 of it paid",
    )
    shop.do(
        f"payment reverse --payment {p1.get('document') or p1.get('payment')}",
        who="mgr",
        what="that payment undone",
    )
    shop.do(
        f"payment record --invoice {I} --method bank --amount 59.01",
        who="mgr",
        code=2,
        what="a cent more than is owed is refused",
    )
    shop.do(f"payment record --invoice {I} --method bank --amount 59.00", who="mgr", what="paid in full")
    sums.book(BANK=5900, RECEIVABLE=-5900)
    i2 = shop.do(
        "invoice issue --party C-SHOP --location LOC-BUGIS "
        + L("BAG-1", 1, "99.00")
        + " --prices-include-tax true",
        who="mgr",
        what="another invoice",
    )
    shop.do(
        f"invoice void --invoice {i2.get('document') or i2.get('invoice')}",
        who="mgr",
        what="voided: the bag is back, nothing is owed",
    )
    q1 = shop.do(
        "quote create "
        + L("SHOE-38-BLK", 1, "55.00")
        + f" --valid-until {shop.day(7)} --prices-include-tax true --location LOC-BUGIS",
        who="mgr",
        what="a quote",
    )
    shop.do(
        f"quote accept --quote {q1.get('document') or q1.get('quote')} --as sale --location LOC-BUGIS "
        "--payment method=cash,amount=55.00",
        who="mgr",
        what="accepted as a sale",
    )
    goods("LOC-BUGIS", "SHOE-38-BLK", 1)
    takings(5500, 454, CASH=5500)
    q2 = shop.do(
        "quote create "
        + L("BAG-1", 1, "99.00")
        + f" --valid-until {shop.day(7)} --prices-include-tax true --location LOC-BUGIS --party C-SHOP",
        who="mgr",
        what="a second quote",
    )
    i3 = shop.do(
        f"quote accept --quote {q2.get('document') or q2.get('quote')} --as invoice --location LOC-BUGIS",
        who="mgr",
        what="accepted as an invoice, due in 14 days",
    )
    goods("LOC-BUGIS", "BAG-1", 1)
    takings(9900, 817, RECEIVABLE=9900)
    shop.read(
        f"document render --number {I} --format text",
        who="mgr",
        what="the tax invoice's page",
        test=lambda x: "Tax invoice" in json.dumps(x) and "4.87" in json.dumps(x),
    )
    # refunds and exchanges
    f1 = shop.do(
        f"refund record --of {s2.get('document')} --line sku=SHOE-39-BLK,quantity=1 --restock true "
        "--payment method=card,amount=54.00",
        who="bugis",
        what="one of the two pairs refunded: S$54.00",
    )
    shop.do(
        f"refund reverse --refund {f1.get('document') or f1.get('refund')}",
        who="mgr",
        what="the refund undone",
    )
    shop.do(
        f"refund record --of {s2.get('document')} --line sku=SHOE-39-BLK,quantity=1 --restock true "
        "--payment method=card,amount=54.00",
        who="bugis",
        what="and made again",
    )
    goods("LOC-BUGIS", "SHOE-39-BLK", -1)
    sums.book(SALES=5400 - 446, GST_OUTPUT=446, CARD_CLEARING=-5400)
    shop.do(
        f"refund record --of {s2.get('document')} --line sku=SHOE-39-BLK,quantity=2 --restock true "
        "--payment method=card,amount=108.00",
        who="bugis",
        code=2,
        what="two more can't be refunded: one is left",
    )
    shop.do(
        f"exchange record --of {s1.get('document')} --return sku=SHOE-38-BLK,quantity=1 "
        + L("SHOE-39-BLK", 1, "65.00")
        + " --payment method=cash,amount=6.00",
        who="bugis",
        what="size 38 changed for a 39 at S$65.00: S$6.00 more",
    )
    goods("LOC-BUGIS", "SHOE-38-BLK", -1)
    goods("LOC-BUGIS", "SHOE-39-BLK", 1)
    sums.book(CASH=600, SALES=5413 - 5963, GST_OUTPUT=487 - 537)
    # a platform's payout: S$118.00 in, S$4.00 fee with its GST of S$0.33
    shop.do(
        f"payout record --reference PO-DEC-22 --paid-on {shop.day(0)} "
        "--transaction kind=charge,order=1001,amount=118.00,fee=4.00 --net 114.00 --source webshop",
        what="a platform's payout: S$118.00 less its fee",
    )
    sums.book(BANK=11400, FEES=367, GST_INPUT=33, PLATFORM_CLEARING=-11800)
    shop.do(
        f"payout record --reference PO-DEC-22 --paid-on {shop.day(0)} "
        "--transaction kind=charge,order=1001,amount=118.00,fee=4.00 --net 114.00 --source webshop",
        code=2,
        rule="payout.duplicate",
        what="the same payout again, under a new key: refused",
    )
    # losses, counts, reorder
    held = shop.do(
        "stock adjust --location LOC-BUGIS --reason damaged --line sku=SHOE-38-BLK,quantity=1",
        who="bugis",
        code=3,
        what="a damaged pair written off by staff waits",
    )
    shop.do(f"approval approve --request {held['facts']['request']}", dry=False, what="the owner approves")
    sums.move("LOC-BUGIS", "SHOE-38-BLK", -1)
    sums.move("BND-ADJUST", "SHOE-38-BLK", 1)
    sums.book(STOCK_LOSSES=2600, INVENTORY=-2600)
    c = shop.do("stockcount open --location LOC-TAMP", who="mgr", what="a count at Tampines")
    C = c.get("document") or c.get("count")
    shop.do(
        f"stockcount record --count {C} --line sku=SHOE-38-BLK,counted=4",
        who="mgr",
        what="4 counted, where the book says 5",
    )
    shop.do(f"stockcount post --count {C}", who="mgr", what="posted: one is lost", events=None)
    sums.move("LOC-TAMP", "SHOE-38-BLK", -1)
    sums.move("BND-ADJUST", "SHOE-38-BLK", 1)
    sums.book(STOCK_LOSSES=2600, INVENTORY=-2600)
    c = shop.do("stockcount open --location LOC-STORE", who="mgr", what="another count")
    shop.do(f"stockcount cancel --count {c.get('document') or c.get('count')}", who="mgr", what="cancelled")
    shop.do(
        "reorder set --sku BAG-1 --location LOC-BUGIS --min-qty 1 --target-qty 4",
        who="mgr",
        what="bags at Bugis: reorder below 1, up to 4",
    )
    shop.read(
        "stock low --location LOC-BUGIS --all true",
        who="mgr",
        what="the bag shows as low",
        test=lambda x: "BAG-1" in json.dumps(x),
    )
    # what lies on the shelf: every size of what is asked for, as the balances have it; and no cost, for nobody
    def on_the_shelf(answer):
        there = {(row["location"], row["sku"]): float(row["on_hand"]) for row in answer["rows"]}
        return there and all(sums.stock.get((place, sku), 0) == n for (place, sku), n in there.items())

    shop.read("stock list --item SHOE", what="what lies on the shelves, size by size", test=on_the_shelf)
    shop.read("stock late", what="and nothing sent that never came", test=lambda x: x["rows"] == [] and x["days"] == 7)
    shop.read(
        "stock list",
        who="bugis",
        what="a clerk reads their own shop's, without a cost",
        test=lambda x: {row["location"] for row in x["rows"]} == {"LOC-BUGIS"} and "cost" not in json.dumps(x),
    )
    # goods that came yesterday stand on yesterday
    late = f"stock receive --location LOC-STORE --supplier P-SUP --line sku=BAG-1,quantity=1,unit_cost=40.00 --effective-at {shop.day(-1)}T15:00:00+08:00"
    shop.do(late.replace(shop.day(-1), shop.day(1)), who="mgr", code=4, what="goods of tomorrow aren't received")
    shop.do(late, who="mgr", what="a bag that came yesterday")
    sums.move("LOC-STORE", "BAG-1", 1)
    sums.move("BND-SUPPLIERS", "BAG-1", -1)
    sums.book(INVENTORY=4000, RECEIVED_NOT_BILLED=-4000)
    shop.read(
        f"report query --measures quantity_in --group-by account,item --period {shop.day(-1)}",
        what="yesterday has it",
        test=lambda x: any(row["account"] == "LOC-STORE" and row["item"] == "BAG-1" for row in x["rows"]),
    )
    shop.do(
        "location set --location LOC-BUGIS --back-orders true",
        who="owner",
        what="Bugis takes back-orders",
    )
    shop.do("location set --location LOC-BUGIS --back-orders false", what="and no more")
    # it reads a hundred events a round: as many rounds as there are, one check for all of them
    rounds = [shop.ledgerd("job", "run", "stock.low", checked=False) for _ in range(2 + shop.events() // 100)]
    # and the night's look at every point: the service may have read the bag's last move before the point was set
    rounds.append(shop.ledgerd("job", "run", "stock.reorder-night", checked=False))
    shop.check("the job looks for low stock, round after round", all(rounds) and rounds, rounds)
    t = shop.read("task list", what="and leaves a task", test=lambda x: "BAG-1" in json.dumps(x))
    ids = [task.get("id", task.get("task")) for task in (t or {}).get("tasks", []) if "BAG-1" in json.dumps(task)]
    shop.do(f"task close --task {ids[0] if ids else 'none'} --note 'Ordered'", what="which is closed")
    # customers
    shop.do(
        "customer add --code C-DAN --kind person --name 'Dan Lee' --phone '+65 8000 0201'",
        what="a customer",
    )
    shop.do(
        "consent record --party C-DAN --channel sms --status given --source shop --evidence 'paper slip'",
        what="consent to SMS",
    )
    shop.do("note add --party C-DAN --body 'Likes wide fits'", what="a note")
    c1 = shop.do(
        f"contact plan --party C-DAN --due-on {shop.day(0)} --channel sms --reason marketing "
        f"--registry-checked-on {shop.day(-3)}",
        what="an SMS planned",
    )
    shop.do(
        f"contact done --contact {c1.get('contact')} --note sent",
        what="done",
        test=lambda x: x["status"] == "done",
    )
    c2 = shop.do(
        f"contact plan --party C-DAN --due-on {shop.day(1)} --channel sms --reason marketing "
        f"--registry-checked-on {shop.day(-3)}",
        what="another",
    )
    shop.do(f"contact cancel --contact {c2.get('contact')} --why 'Shop closed'", what="cancelled")
    c3 = shop.do(
        f"contact plan --party C-DAN --due-on {shop.day(1)} --channel sms --reason marketing "
        f"--registry-checked-on {shop.day(-3)}",
        what="a third",
    )
    shop.do(
        "consent record --party C-DAN --channel sms --status withdrawn --source phone",
        what="consent withdrawn",
    )
    shop.do(
        f"contact done --contact {c3.get('contact')}",
        what="so the third is stopped, not sent",
        test=lambda x: x["status"] == "stopped",
    )
    shop.read(
        "customer get --party C-SHOP",
        what="the business customer's page shows what it bought",
        # two invoices stand, S$59.00 and S$99.00 with their tax in them: 5900 - 487 and 9900 - 817;
        # the third was voided
        test=lambda x: (float(x["totals"]["bought_qty"]), x["totals"]["bought_net"]) == (2, 5413 + 9083),
    )
    shop.read("report run --code units-sold-by-size", what="the fashion pack's report runs")
    # a size sold out on purpose: one came, one went
    shop.do("variant add --item SHOE --sku SHOE-40-BLK", what="size 40, for one pair")
    recv("LOC-BUGIS", [("SHOE-40-BLK", 1, 2600)])
    shop.do(
        "sale record --location LOC-BUGIS --line sku=SHOE-40-BLK,quantity=1,unit_price=59.00,tax_code=SR "
        "--payment method=cash,amount=59.00",
        who="mgr",
        what="and it is sold: size 40 is sold out",
    )
    sums.sold("LOC-BUGIS", "SHOE-40-BLK", price=5900, cost=2600)
    shop.read(
        "report run --code stock-on-hand",
        what="the stock pack's report has the size that sold out, with 0, and no line for a place that is none",
        test=lambda x: [float(row["on_hand_end"]) for row in x["rows"] if row["item"] == "SHOE-40-BLK"] == [0.0]
        and all(row["account"].startswith("LOC-") for row in x["rows"]),
    )
    out = fresh(f"{shop.work}/stock.csv")
    ended, answer = shop.raw(["report", "render", "stock-on-hand", "--format", "csv", "--file", out])
    head = open(out, encoding="utf-8").readline().strip() if ended == 0 else ""
    shop.check(
        "its file has heads a person reads", head == "Place (code),Place,Item (code),Item,In stock",
        (ended, answer, head),
    )

    # a manager of one shop: their goods came from the stockroom, by an entry of the unit above both
    shop.person("bugis-lead", role="manager", units="SHOP-BUGIS")
    shelf = {f"LOC-BUGIS {sku}": units for (place, sku), units in sums.stock.items() if place == "LOC-BUGIS" and units}
    shop.read(
        "report run --code stock-on-hand",
        who="bugis-lead",
        what="the manager of one shop reads what stands on its shelf, and no other shop's",
        test=lambda x: {
            f"{row['account']} {row['item']}": float(row["on_hand_end"])
            for row in x["rows"]
            if float(row["on_hand_end"] or 0) != 0
        }
        == shelf,
    )
