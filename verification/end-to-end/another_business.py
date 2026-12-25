"""A second, fresh business from the first one's set-up; and the way a new shop goes, one step after another."""
import json
import os
import re
import stat
import subprocess

from harness import fresh

# As few answers to the guided set-up as make a plan.
SMALLEST_ANSWERS = """[setup]
format = 1
currency = "SGD"
first_day = "{first_day}"
money = ["CASH"]
roles = ["manager"]
[[locations]]
code = "ORCHARD"
name = "Orchard"
"""


def newest(shop, pack):
    """The file of a pack's newest version, such as domain/stock-1.1.toml."""
    folder, name = os.path.split(pack)
    versions = [file for file in os.listdir(f"{shop.packs}/{folder}") if file.startswith(f"{name}-1.")]
    return f"{shop.packs}/{folder}/{sorted(versions)[-1]}"


def a_second_business(shop, sums):
    shop.section("a second, fresh business: the guided set-up, and a profile taken over")
    second = shop.another("2")
    answers = f"{shop.repo}/verification/M7/hand-check/setup.toml"
    ended, answer = second.raw(["setup", "--answers", answers, "--dry-run"])
    before = second.seq()
    second.check("the set-up's plan, nothing made", ended == 0, answer)
    ended, answer = second.raw(["setup", "--answers", answers])
    second.check("the set-up makes the shop", ended == 0 and second.seq() > before, answer)
    second.read(
        "balance list --account CASH",
        what="S$200.00 opening cash",
        test=lambda x: "20000" in json.dumps(x),
    )
    before = second.seq()
    ended, answer = second.raw(["setup", "--answers", answers])
    second.check("run again: nothing twice", second.seq() == before, (ended, second.seq() - before))
    profile = f"{shop.work}/profile.toml"
    fresh(profile)
    ended, answer = shop.raw(["profile", "export", "--file", profile])
    second.check("the first shop's set-up saved to a file", ended == 0 and os.path.getsize(profile) > 500, answer)
    text = open(profile).read()
    second.check(
        "with no customer, no phone and no key in it", not re.search("Alice|8000 0|Benjamin|credential", text),
        re.findall("Alice|8000 0|Benjamin|credential", text),
    )
    for f in (
        "reference/ref-stock-country",
        "reference/ref-sales-country",
        "domain/stock",
        "domain/sales",
        "domain/customers",
        "reference/ref-sales-templates",
        "trade/fashion-retail",
        "trade/online-seller",
    ):
        second.ledgerd(
            "pack",
            "install",
            f"{shop.packs}/{f}-{('1.1' if f.startswith('domain/') else '1.0')}.toml",
            what=f"the same pack here: {f}",
        )
    ended, answer = second.raw(["profile", "apply", profile])
    second.check(
        "the first shop's set-up is taken over by the second business",
        ended == 0,
        (ended, json.dumps(answer)[:700]),
    )
    second.read(f"setup answer --question currency --line SGD", what="one answer of the set-up checked by itself")
    ended, answer = second.raw(
        [
            "setup",
            "plan",
            "--answers",
            SMALLEST_ANSWERS.format(first_day=shop.today),
        ],
    )
    second.check("and a plan by itself", ended == 0, answer)
    for f in ("online-seller", "fashion-retail"):
        second.ledgerd("pack", "remove", f, what=f"{f} removed first")
    second.ledgerd(
        "pack", "remove", "customers",
        code=4,
        what="customers stays: the profile set one of its settings, and the answer names it",
        test=lambda o: "customers.registry_valid_days" in o,
    )
    second.do(
        "setting unset --code customers.registry_valid_days",
        what="the shop takes that setting back",
        test=lambda x: x["default"] is True,
    )
    second.do(
        "setting unset --code customers.registry_valid_days",
        code=2,
        what="there is nothing to take back a second time",
        rule="setting.not-set",
    )
    second.ledgerd("pack", "remove", "customers", what="and customers goes, with its subject and measures")
    second.read("audit verify", what="its chain verifies too", test=lambda x: x["ok"])
    shop.joined_by(second)
    shop.also = set(second.sql("select distinct command from kernel.event").split())


def a_new_shop(shop, sums):
    """What failed for a new shop on 22 December, one step after another, as the notes tell it to go."""
    first = shop.another("3")
    first.section("a new shop: guided set-up first, packs after")
    answers = f"{shop.repo}/verification/M7/hand-check/setup.toml"
    packs = (
        "reference/ref-stock-country",
        "reference/ref-sales-country",
        "domain/stock",
        "domain/sales",
        "domain/customers",
        "reference/ref-sales-templates",
    )
    ended, answer = first.raw(["setup", "--answers", answers])
    first.check("the guided set-up", ended == 0, answer)
    first.do("item add --code SHOE --name 'Court shoe' --kind good --variant sku=SHOE-38", what="the shoe")
    first.do(
        "journal post --kind quantity --line account=LOC-BUGIS,sku=SHOE-38,quantity=10 "
        "--line account=BND-OPENING,sku=SHOE-38,quantity=-10",
        what="10 pairs counted onto the shelf before anything else",
    )
    for pack in packs:
        first.ledgerd(
            "pack", "install", newest(shop, pack),
            what=f"pack after the set-up: {pack}",
        )
    ended, answer = first.raw(["setup", "--answers", answers])
    first.check("the same answers once more, for what the packs add", ended == 0, answer)
    still_open = json.dumps((answer.get("result") or {}).get("next", "")) if ended == 0 else ""
    first.check("it names the settings still open", "tax.rounding" in still_open, still_open[:400])
    first.do("setting set --code tax.rounding --value line", what="how tax is rounded")
    first.do("party add --code P-SUP --kind organisation --name Supply --roles supplier", what="a supplier")
    first.do(
        "stock receive --location LOC-BUGIS --supplier P-SUP --line sku=SHOE-38,quantity=10,unit_cost=26.00",
        code=2,
        what="a delivery on top of goods without a cost is refused, in words",
        test=lambda x: "cost" in x["message"],
    )
    first.do(
        "sale record --location LOC-BUGIS --line sku=SHOE-38,quantity=1,unit_price=109.00,tax_code=SR "
        "--payment method=cash,amount=109.00",
        what="a sale before the cost is given goes through at the counter",
    )
    first.read(
        "stock uncosted",
        what="the goods without a cost are listed: 9 there, 1 sold",
        test=lambda x: (
            [(w["sku"], float(w["on_hand"]), float(w["sold_at_no_cost"])) for w in x["rows"]] == [("SHOE-38", 9.0, 1.0)]
        ),
    )
    # as the job of low stock: a hundred events a round
    rounds = [first.ledgerd("job", "run", "stock.no-cost", checked=False) for _ in range(2 + first.events() // 100)]
    rounds.append(first.ledgerd("job", "run", "stock.reorder-night", checked=False))
    first.check("the jobs look for goods without a cost", all(rounds), rounds)
    first.read(
        "task list",
        what="a task says that a pair was sold at no cost, and one what still lies there without",
        test=lambda x: sorted(task["sentence"][:31] for task in x["tasks"]) == [
            "On hand without a cost: SHOE-38", "SHOE-38 was sold at no cost, 1 ",
        ],
    )
    first.do(
        "stock open --line location=LOC-BUGIS,sku=SHOE-38,quantity=9,unit_cost=26.00",
        what="the stock on the shelf gets its cost: 9 pairs at S$26.00",
    )
    first.do(
        "sale record --location LOC-BUGIS --line sku=SHOE-38,quantity=1,unit_price=109.00,tax_code=SR "
        "--payment method=cash,amount=109.00",
        what="the next sale, at its cost",
    )
    # by hand: 200.00 opened, two sales of 109.00 with 9.00 GST, 234.00 of stock opened, one pair out at 26.00
    want = {
        "CASH": 20000 + 21800,
        "SALES": -20000,
        "GST-OUTPUT": -1800,
        "INVENTORY": 23400 - 2600,
        "COGS": 2600,
        "OPENING": -20000 - 23400,
    }
    got = {
        b["account"]: b["amount_minor"]
        for b in (first.read("balance list") or {"balances": []})["balances"]
        if b.get("currency") and b.get("amount_minor")
    }
    first.check("the books are the hand-made ones", got == want, (got, want))
    first.ledgerd(
        "job", "run", "reconcile",
        what="the night's check is clean",
        test=lambda done: '"count":0' in done.replace(" ", ""),
    )
    shop.also |= set(first.sql("select distinct command from kernel.event").split())
    pack = f"{shop.work}/shop3.toml"
    fresh(pack)
    ended, answer = first.raw(["profile", "export", "--file", pack])
    first.check("its set-up as a file", ended == 0, answer)
    branch = shop.another("4")
    branch.section("its second shop: packs first")
    for x in packs:
        branch.ledgerd(
            "pack", "install", newest(shop, x),
            what=f"pack first: {x}",
        )
    ended, answer = branch.raw(["profile", "apply", pack])
    branch.check("the first shop's set-up makes the second", ended == 0, answer)
    ended, answer = branch.raw(["setup", "--answers", answers])
    branch.check("and the guided set-up, after the packs, too", ended == 0, answer)
    if shop.install:
        dump = f"{shop.work}/shop3.dump"
        done = subprocess.run(
            ["bash", "-c", f"umask 022; scripts/backup --name {first.install.name} {dump}"],
            cwd=shop.repo,
            capture_output=True,
            text=True,
        )
        first.check(
            "a backup that only its owner can read",
            done.returncode == 0 and stat.S_IMODE(os.stat(dump).st_mode) == 384,
            oct(os.stat(dump).st_mode) if os.path.exists(dump) else done.stderr,
        )
        back, said = shop.from_backup(dump, f"{first.install.folder}/secrets/page")
        first.check("the shop comes back from it in one command, elsewhere", back, said)
        if back:
            b = back
            same = {
                x["account"]: x["amount_minor"]
                for x in b.read("balance list")["balances"]
                if x.get("currency") and x.get("amount_minor")
            }
            first.check("with the same books", same == want, same)
            b.do(
                "journal post --kind money --line account=CASH,amount_minor=100,currency=SGD "
                "--line account=SALES,amount_minor=-100,currency=SGD",
                what="and work goes on",
            )
            first.joined_by(b)
    first.ledgerd(
        "pack", "remove", "customers",
        what="customers goes, with its subject and measures: nothing of it was set",
    )
    shop.joined_by(first)
    shop.joined_by(branch)
