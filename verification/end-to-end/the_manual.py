"""The pages for a shop's first days (docs/SHOP-DAY.md, docs/SHOP-ONLINE.md), run as they stand there: a command that is only
written down is a guess."""
import json
import os
import re
import shlex


def commands_of(page):
    """The commands in the page's `sh` blocks, one a line, and the set-up's answers in its `toml` block."""
    answers = re.findall(r"^```toml\n(.*?)^```$", page, re.M | re.S)
    lines = [line for block in re.findall(r"^```sh\n(.*?)^```$", page, re.M | re.S) for line in block.splitlines() if line]
    return answers, lines


def as_the_page_has_it(shop, tag, page, count, files, want, then=None):
    """Every command of a page, in its order, in a shop that has nothing yet; then its money against sums made by hand."""
    first = shop.another(tag)
    first.section(f"a shop's first days, as {page} has it")
    with open(os.path.join(shop.repo, page), encoding="utf-8") as file:
        answers, lines = commands_of(file.read())
    first.check(f"{page} has its set-up and its {count} commands", len(answers) == 1 and len(lines) == count, len(lines))
    setup = f"{shop.work}/first-days-{tag}.toml"
    with open(setup, "w", encoding="utf-8") as file:
        file.write(answers[0])

    def where(word):
        """The page names its files as they lie before its reader; here each has a place."""
        if word == "setup.toml":
            return setup
        if word.endswith(".pdf"):
            return f"{shop.work}/first-days-{tag}.pdf"
        if word.endswith(".toml"):
            return os.path.join(shop.repo, word)
        return os.path.join(shop.repo, files, word) if word.endswith(".csv") else word

    for line in lines:
        program, *words = shlex.split(line)
        words = [where(word) for word in words]
        if program == "ledgerd":
            first.ledgerd(*words, what=line)
        else:
            ended, answer = first.raw(words)
            first.check(line, program == "tql" and ended == 0, answer)
    got = {
        b["account"]: b["amount_minor"]
        for b in (first.read("balance list") or {"balances": []})["balances"]
        if b.get("currency") and b.get("amount_minor")
    }
    seen = {account: got.get(account, 0) for account in want}
    first.check("its money is the hand-made sums", seen == want, json.dumps(got))
    if then:
        then(first)
    first.ledgerd("job", "run", "reconcile", what="the night's check is clean", test=lambda done: '"count":0' in done.replace(" ", ""))
    shop.also |= set(first.sql("select distinct command from kernel.event").split())
    shop.joined_by(first)


def a_shops_first_day(shop, sums):
    """The counter. By hand, in cents: 200.00 in the drawer, sold 109.00 in cash and 198.00 by card, the bag back on the card, 9.90 typed
    for 99.00 and taken back; the invoice of two pairs to the bank, 100.00 of the drawer too, the card money less 1.98, the supplier paid. Nobody is registered for GST, so all of it is sales."""
    as_the_page_has_it(shop, "5", "docs/SHOP-DAY.md", 38, "", {
        "CASH": 20000 + 10900 + 990 - 990 + 9900 - 10000,
        "BANK": 300000 + 21800 + 10000 + 9702 - 66000,
        "CARD-CLEARING": 0,
        "FEES": 198,
        "RECEIVED-NOT-BILLED": 0,
        "SALES": -(10900 + 19800 - 9900 + 21800 + 9900),
        "GST-OUTPUT": 0,
    })


def an_online_shops_first_days(shop, sums):
    """The website, from the platform's own files (examples/online-shop). By hand: the payout is 182.00 less 8.55 of fees, and
    52.10 that the platform owed on the first morning, less 10.00 given back of that order since, posted by hand; order 1004 of 64.00 is
    still to come; what is left on the shelf cost 342.00."""
    as_the_page_has_it(shop, "6", "docs/SHOP-ONLINE.md", 36, "examples/online-shop", {
        "BANK": 150000 + 17345 + 5210 - 1000,
        "PLATFORM-CLEARING": 6400,
        "FEES": 855,
        "SALES": -24600 + 1000,
        "OPENING": -(150000 + 5210 + 41400),
        "INVENTORY": 34200,
        "GST-OUTPUT": 0,
    }, then=alone_with_an_agent)


def alone_with_an_agent(first):
    """Who runs a shop alone: a rule asks for another person, and there is none, so the owner decides what their agent asks."""
    first.person("helper", "agent", "owner", "back-office-agent", "ROOT")
    paid = "--payment method=card,amount=177.00"
    sold = first.do(
        f"sale record --location LOC-HOME --line sku=LINEN-SHIRT-M,quantity=3,unit_price=59.00 {paid}",
        what="three shirts, S$177.00",
    )
    asked = first.do(
        f"refund record --of {sold.get('document')} --line sku=LINEN-SHIRT-M,quantity=3 --restock true {paid}",
        who="helper",
        code=3,
        what="their agent's refund of it waits, for the owner",
        test=lambda x: x["facts"]["approvers"] == ["owner"],
    )
    first.do(
        f"approval approve --request {(asked.get('facts') or {}).get('request')}",
        dry=False,
        what="who is alone here, so they decide it",
    )
