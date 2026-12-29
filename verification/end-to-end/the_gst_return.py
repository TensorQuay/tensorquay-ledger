"""A quarter of a shop registered for GST, November 2023 to January 2024: its return against the boxes worked out by hand. The rate goes
from 8 to 9 per cent in the middle of it."""
import json
import subprocess

from packs_and_files import newest

# By hand, in cents: what a box holds, and what is typed into the form. GST = price x rate / (100 + rate), to the cent, for each paper:
#   31 Dec  108.00 SR            100.00 and 8.00, given back on 5 January: both away again
#   1 Jan   109.00 SR online     100.00 and 9.00; its payout of 20 January has a fee of 10.90: 10.00 and 0.90
#   2 Jan   54.50 SR             50.00 and 4.50; with it 30.55 ZR, 20.45 ES, and 10.00 OS, which stands in no box
#   8 Jan   10.01 SR, three      9.18 and 0.83 each
#   12 Jan  five bags at 20.00 from the supplier, TX: 100.00 and 9.00, in boxes 5 and 7
# Box 4 adds what is typed: 177 + 30 + 20. Worked out from box 1, box 6 would be 15.98, a cent short.
BY_HAND = {
    "1": (17754, "177"),
    "2": (3055, "30"),
    "3": (2045, "20"),
    "4": (22854, "227"),
    "5": (11000, "110"),
    "6": (1599, "15.99"),
    "7": (990, "9.90"),
    "8": (609, "6.09"),
    "13": (23854, "238"),
}
QUARTER = "2023-11..2024-01"


def a_quarters_return(shop, sums):
    """Singapore's own packs, the newest of each, as a registered shop installs them."""
    first = shop.another("7")
    first.section("a registered shop's quarter: its GST return against the boxes made by hand")
    for pack in ("country/sg", "domain/stock", "domain/sales"):
        first.ledgerd("pack", "install", newest(shop, pack), what=f"for the return: {pack}")
    since = "--valid-from 2022-01-01"
    problems = []
    for line in (
        f"setting set --code tax.registration_no --value M21234567K {since}",
        f"setting set --code tax.registered --value true {since}",
        f"setting set --code sales.sales_account --value SALES {since}",
        f"setting set --code sales.shipping_account --value SALES {since}",
        f"setting set --code sales.customers_boundary --value BND-CUSTOMERS {since}",
        f"setting set --code sales.method.card --value PLATFORM-CLEARING {since}",
        f"setting set --code sales.payout_clearing_account --value PLATFORM-CLEARING {since}",
        f"setting set --code sales.payout_account --value BANK {since}",
        f"setting set --code sales.fee_account --value FEES {since}",
        f"setting set --code sales.fee_tax_code --value TX {since}",
        "location add --code LOC-ONLINE --name Online --kind shop",
        "item add --code BAG --name Bag --kind good --variant sku=BAG-1",
        "party add --code P-SUPPLY --kind organisation --name Supply --roles supplier",
    ):
        ended, answer = first.raw(first.split(line))
        if ended != 0:
            problems.append((line, answer))
    first.check("a shop registered for GST since 2022, with a bag to sell", not problems, problems)

    def on(day):
        return f"--effective-at {day}T12:00:00+08:00"

    def sells(day, lines, paid, what, more=""):
        """One bag for each price, its GST in it, paid by card."""
        said = " ".join(f"--line sku=BAG-1,quantity=1,unit_price={price},tax_code={code}" for price, code in lines)
        done = first.do(f"sale record --location LOC-ONLINE {more} {said} --payment method=card,amount={paid} {on(day)}", what=what)
        return done.get("document")

    first.do(
        f"stock receive --location LOC-ONLINE --supplier P-SUPPLY --line sku=BAG-1,quantity=100,unit_cost=20.00 {on('2023-12-01')}",
        what="a hundred bags come in on 1 December, with no GST said of them",
    )
    old = sells("2023-12-31", [("108.00", "SR")], "108.00", "a sale on New Year's Eve, at 8 %")
    sells("2024-01-01", [("109.00", "SR")], "109.00", "an online order on New Year's Day, at 9 %", "--source shopee --outside-ref 1001")
    sells(
        "2024-01-02", [("54.50", "SR"), ("30.55", "ZR"), ("20.45", "ES"), ("10.00", "OS")], "115.50",
        "one sale with every kind of supply",
    )
    first.do(
        f"refund record --of {old} --restock true --line sku=BAG-1,quantity=1 --payment method=card,amount=108.00 {on('2024-01-05')}",
        what="the bag of New Year's Eve comes back, at its own 8 %",
    )
    for time in ("first", "second", "third"):
        sells("2024-01-08", [("10.01", "SR")], "10.01", f"a sale of 10.01, the {time} of three")
    came = first.do(
        f"stock receive --location LOC-ONLINE --supplier P-SUPPLY --line sku=BAG-1,quantity=5,unit_cost=20.00,tax_code=TX {on('2024-01-12')}",
        what="five bags more, with the supplier's GST: 109.00 is owed for them",
        test=lambda x: (x["owed_minor"], x["lines"][0]["tax_claimed"]) == (10900, True),
    )
    first.do(
        f"stock invoice --receipt {came.get('document')} --invoice INV-412 --invoiced-on 2024-01-11",
        what="their tax invoice, of the day before: its day is the one the GST is claimed by",
        test=lambda x: (x["invoice"], x["invoiced_on"]) == ("INV-412", "2024-01-11"),
    )
    first.do(
        "payout record --reference PO-1 --paid-on 2024-01-20 --net 98.10 --source shopee "
        "--transaction kind=charge,order=1001,amount=109.00,fee=10.90",
        what="the platform pays, less a fee with GST in it",
    )

    def as_by_hand(answer):
        lines = {line["box"]: line for line in answer["lines"]}
        return {box: (lines[box]["exact_minor"], lines[box].get("enter")) for box in BY_HAND} == BY_HAND

    answer = first.read(
        f"taxreturn get --period {QUARTER}", what="the return: every box is the hand-made one, exact and as it is typed", test=as_by_hand
    )
    text = (answer or {}).get("text", "")
    first.check(
        "it says that it files nothing, that nobody reviewed it, and by when it is due",
        all(said in text for said in ("This files nothing", "Not reviewed by a qualified accountant", "29 February 2024")),
        text,
    )
    apart = {one["what"]: one for one in (answer or {}).get("apart", [])}
    first.check(
        "it names what stands in no box: 10.00 out of scope, and the goods without a tax code, worth 2,000.00",
        (apart.get("left-out", {}).get("value_minor"), apart.get("without-code", {}).get("value_minor")) == (1000, 200000),
        json.dumps(apart),
    )
    first.read(
        f"taxreturn get --period {QUARTER} --box 1",
        what="the seven papers behind box 1 add up to it",
        test=lambda x: len(x["papers"]) == 7 and sum(paper["value_minor"] for paper in x["papers"]) == 17754,
    )
    shown = subprocess.run(
        [first.tql, "--output", "table", "taxreturn", "get", "--period", QUARTER],
        env=first.environment("owner"), capture_output=True, text=True, timeout=60,
    )
    first.check("at a terminal it is the page its owner reads", bool(text) and text.strip() in shown.stdout, shown.stdout + shown.stderr)
    first.read(
        "taxreturn get --period 2021-10..2021-12", code=2,
        what="before the registration there is no return, and the answer names the day it began",
        test=lambda x: "2022-01-01" in x["message"],
    )
    shop.also |= set(first.sql("select distinct command from kernel.event").split())
    shop.joined_by(first)
