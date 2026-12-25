"""Accounts, items and journals; people, holds and documents; what is undone and who is erased."""
import json


def the_first_journals(shop, sums):
    shop.section("accounts, items, the first journals")
    shop.read(
        "status get",
        what="the service answers and knows its business",
        test=lambda x: x["business"]["name"] == "Bugis Shoes" and x["business"]["today"] == str(shop.today),
    )
    shop.do("account add --code TILL --name Till --kind money --currency SGD", what="a money account")
    shop.do(
        "account add --code FLOAT --name Float --kind money --currency SGD --allow-negative true",
        what="an account that may go below zero",
    )
    shop.do("account add --code LOC-TEST --name 'Test shelf' --kind quantity", what="a shelf")
    shop.do("account add --code BND-TEST --name 'Test outside' --kind boundary", what="a boundary")
    shop.do(
        "item add --code LACE --name Laces --variant sku=LACE-1 --variant sku=LACE-2",
        what="an item with two variants",
    )
    shop.do(
        "account add --code till --name Again --kind money --currency SGD",
        code=2,
        what="the same code again, in small letters, is refused",
    )
    a = shop.do(
        "journal post --kind money --line account=TILL,amount_minor=5000,currency=SGD "
        "--line account=FLOAT,amount_minor=-5000,currency=SGD",
        what="S$50.00 into the till",
    )
    sums.book(TILL=5000, FLOAT=-5000)
    shop.do(
        "journal post --kind money --line account=TILL,amount_minor=5000,currency=SGD "
        "--line account=FLOAT,amount_minor=-4999,currency=SGD",
        code=2,
        what="an entry that is one cent out is refused",
    )
    shop.do(
        "journal post --kind money --line account=TILL,amount_minor=-5001,currency=SGD "
        "--line account=FLOAT,amount_minor=5001,currency=SGD",
        code=2,
        rule="account.no-negative",
        what="the till can't pay out more than it holds",
    )
    shop.do(
        "journal post --kind quantity --line account=LOC-TEST,sku=LACE-1,quantity=10 "
        "--line account=BND-TEST,sku=LACE-1,quantity=-10",
        what="10 laces in",
    )
    sums.move("LOC-TEST", "LACE-1", 10)
    sums.move("BND-TEST", "LACE-1", -10)
    shop.do(
        "journal post --kind quantity --line account=LOC-TEST,sku=LACE-1,quantity=-11 "
        "--line account=BND-TEST,sku=LACE-1,quantity=11",
        code=2,
        rule="account.no-negative",
        what="11 of 10 can't be sold",
    )
    ended, answer = shop.raw(
        [
            "journal", "post", "--kind", "money", "--key", a["_key"], "--line",
            "account=TILL,amount_minor=1,currency=SGD", "--line",
            "account=FLOAT,amount_minor=-1,currency=SGD",
        ],
    )
    shop.check("another command under a used key is a conflict", ended == 6, (ended, answer.get("error")))
    shop.read(
        "balance list --account TILL",
        what="the till holds S$50.00",
        test=lambda x: x["balances"][0]["amount_minor"] == 5000 or str(x["balances"][0]).find("5000") > 0,
    )
    return a


def people_holds_and_history(shop, sums):
    shop.section("people, holds, documents, history, erasing")
    shop.do(
        "party add --code P-ALICE --kind person --name 'Alice Tan' --phone '+65 8000 0001' "
        "--email alice@example.com --roles customer",
        what="a customer",
    )
    shop.do(
        "party add --code P-ALICE2 --kind person --name 'Alice Tan' --phone '+65 8000 0001' "
        "--roles customer",
        what="the same customer twice",
    )
    shop.do(
        "party add --code P-BEN --kind person --name 'Ben Lim' --phone '+65 8000 0002' --roles customer",
        what="another customer",
    )
    shop.do(
        "party add --code P-SUP --kind organisation --name 'Shoe Supply' --roles supplier",
        what="a supplier",
    )
    shop.do("party update --code P-BEN --name 'Benjamin Lim'", what="a name corrected")
    shop.read(
        "record get --type party --code P-BEN",
        what="the new name, as version 2",
        test=lambda x: x["record"]["name"] == "Benjamin Lim" and x["record"]["version"] == 2,
    )
    shop.do("item update --code LACE --name 'Shoe laces'", what="an item renamed")
    shop.do("variant add --item LACE --sku LACE-3 --barcode 955500000003", what="a variant added")
    shop.do("variant close --sku LACE-2", what="a variant closed")
    shop.do(
        "journal post --kind quantity --line account=LOC-TEST,sku=LACE-2,quantity=1 "
        "--line account=BND-TEST,sku=LACE-2,quantity=-1",
        code=4,
        what="a closed variant takes no stock",
    )
    shop.do(
        "externalid map --source webshop --external-id V-77 --type variant --code LACE-1",
        what="another system's id for a variant",
    )
    shop.do(
        "account add --code OWED --name 'Customers owe' --kind money --currency SGD --allow-negative true",
        what="an account of what is owed",
    )
    shop.do(
        "journal post --kind money --line account=OWED,amount_minor=3000,currency=SGD,party=P-ALICE2 "
        "--line account=FLOAT,amount_minor=-3000,currency=SGD",
        what="Alice (twice) owes S$30.00",
    )
    sums.book(OWED=3000, FLOAT=-3000)
    shop.read(
        "balance list --account OWED --party P-ALICE2",
        what="who owes it is known",
        test=lambda x: "3000" in json.dumps(x),
    )
    shop.do("party merge --survivor P-ALICE --duplicate P-ALICE2", what="the two Alices are made one")
    shop.read(
        "balance list --account OWED --party P-ALICE",
        what="the debt went with her",
        test=lambda x: "3000" in json.dumps(x),
    )
    held = shop.do(
        "journal post --kind quantity --pending true --line account=LOC-TEST,sku=LACE-1,quantity=-4 "
        "--line account=BND-TEST,sku=LACE-1,quantity=4",
        what="4 laces reserved",
    )
    shop.do(
        "journal post --kind quantity --line account=LOC-TEST,sku=LACE-1,quantity=-7 "
        "--line account=BND-TEST,sku=LACE-1,quantity=7",
        code=2,
        what="7 more can't go: only 6 are free",
    )
    shop.do(f"hold post --hold {held['_key']} --quantity 3", what="3 of the 4 taken")
    sums.move("LOC-TEST", "LACE-1", -3)
    sums.move("BND-TEST", "LACE-1", 3)
    h2 = shop.do(
        "journal post --kind quantity --pending true --line account=LOC-TEST,sku=LACE-1,quantity=-2 "
        "--line account=BND-TEST,sku=LACE-1,quantity=2",
        what="2 reserved",
    )
    shop.do(f"hold void --hold {h2['_key']}", what="and given back")
    w = shop.do(
        "journal post --kind money --line account=TILL,amount_minor=1200,currency=SGD "
        "--line account=FLOAT,amount_minor=-1200,currency=SGD",
        what="S$12.00 by mistake",
    )
    shop.read(
        f"document get --number {w['document']}",
        what="its document is found by number",
        test=lambda x: x["found"],
    )
    shop.do(
        f"document move --number {w['document']} --to reversed",
        code=2,
        what="nobody calls it undone by hand: a document's status moves by the document's own commands",
        rule="document.move-listed",
    )
    shop.do(
        f"event reverse --event {w['document']}",
        what="undone by the number of its paper, not erased",
        test=lambda x: x["reversed"] == w["_key"] and x["first_effective_at"] and x["effective_at"],
    )
    shop.do(f"event reverse --event {w['_key']}", code=2, what="and only once")
    shop.do("party redact --code P-BEN", code=4, what="erasing a person without a reason is not taken")
    shop.do(
        "party redact --code P-BEN --reason 'Asked by letter, 22 December'",
        what="a person erased on request",
    )
    shop.read(
        "record get --type party --code P-BEN",
        what="no name and no phone are left",
        test=lambda x: "Lim" not in json.dumps(x) and "8000 0002" not in json.dumps(x),
    )
    shop.check(
        "nor anywhere in the database's events",
        "Benjamin" not in shop.sql("select string_agg(inputs::text, ' ') from kernel.event"),
        "Benjamin found",
    )
    shop.read("audit verify", what="the chain of all events verifies", test=lambda x: x["ok"])
    shop.read(
        "event list --after 0 --limit 5",
        what="the feed gives the events in order",
        test=lambda x: [e["seq"] for e in x["events"]] == [1, 2, 3, 4, 5],
    )
    shop.do(
        "externalid map --source webshop --external-id V-77 --type variant --code LACE-3",
        code=6,
        what="one outside id names one thing only",
    )
