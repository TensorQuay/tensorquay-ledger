"""Who may do what: units, people, roles, reach and limits; who gets in without a key or a role; personal data."""
import json

# What stands in an input that is needed, for a command that is to be refused before anybody reads it.
EXAMPLES = {
    "code": "X", "text": "x", "date": "2026-12-22", "time": "2026-12-22T10:00:00+08:00", "integer": "1",
    "decimal": "1", "flag": "true", "codes": "X", "pairs": "a:b", "texts": "x",
}
SINGULAR = {
    "transactions": "transaction", "lines": "line", "variants": "variant", "groupings": "grouping", "returns": "return",
    "payments": "payment", "rows": "row", "differences": "difference",
}


def units_people_and_reach(shop, sums):
    shop.section("units, people, roles, reach, limits, personal data")
    for c, n, u in (
        ("RETAIL", "Retail", ""),
        ("SHOP-BUGIS", "Bugis", "RETAIL"),
        ("SHOP-TAMP", "Tampines", "RETAIL"),
        ("WHOLESALE", "Wholesale", ""),
        ("OLD", "Old kiosk", ""),
    ):
        shop.do(f"unit add --code {c} --name '{n}'" + (f" --under {u}" if u else ""), what=f"unit {c}")
    shop.do("unit update --unit SHOP-TAMP --name 'Tampines Mall'", what="a unit renamed")
    shop.do("unit move --unit RETAIL --under SHOP-BUGIS", code=2, what="a unit can't go under its own child")
    shop.do("unit close --unit OLD", what="a unit closed")
    shop.do("unit open --unit OLD", what="opened again", test=lambda x: x["closed_since"])
    shop.do("unit close --unit OLD", what="and closed for good")
    shop.read(
        "unit list",
        what="the tree lists them",
        test=lambda x: {"RETAIL", "SHOP-BUGIS", "SHOP-TAMP"} <= {u["code"] for u in x["units"]},
    )
    shop.do("dimension define --code campaign --name Campaign --applies-to entries", what="a dimension")
    shop.do("dimvalue add --dimension campaign --code XMAS --name Christmas", what="with a value")
    shop.do("dimvalue add --dimension campaign --code CNY --name 'New Year'", what="and another")
    shop.do("dimvalue update --dimension campaign --code CNY --name 'Lunar New Year'", what="renamed")
    shop.do("dimvalue close --dimension campaign --code CNY", what="and closed")
    shop.do(
        "journal post --kind money --line account=TILL,amount_minor=100,currency=SGD,dims=campaign:XMAS "
        "--line account=FLOAT,amount_minor=-100,currency=SGD",
        what="an entry marked with it",
    )
    sums.book(TILL=100, FLOAT=-100)
    shop.do("dimension define --code tmp --name Temporary", what="a second dimension")
    shop.do("dimension retire --dimension tmp", what="retired")
    shop.read("dimension list", what="the dimensions are listed", test=lambda x: "campaign" in json.dumps(x))
    shop.person("mgr", role="manager", units="RETAIL")
    shop.person("bugis", role="staff", units="SHOP-BUGIS")
    shop.person("tamp", role="staff", units="SHOP-TAMP")
    shop.person("acct", role="accountant")
    shop.person("mgr-agent", "agent", "mgr", "back-office-agent", "RETAIL")
    shop.person("bugis-agent", "agent", "bugis", "assistant-agent", "SHOP-BUGIS")
    shop.person("nobody")
    shop.read(
        "actor me",
        who="mgr-agent",
        what="the agent knows whose agent it is",
        test=lambda x: x["actor"] == "mgr-agent" and "mgr" in json.dumps(x),
    )
    ended, answer = shop.raw(["balance", "list"], who="nobody-at-all")
    shop.check("no key: refused", ended == 5, (ended, answer))
    ended, answer = shop.raw(["balance", "list"], cred="not-a-key")
    shop.check("a wrong key: refused", ended == 5, (ended, answer))
    shop.do(
        "journal post --kind money --line account=TILL,amount_minor=1,currency=SGD "
        "--line account=FLOAT,amount_minor=-1,currency=SGD",
        who="bugis",
        code=5,
        what="staff can't post a journal",
    )
    shop.do(
        "journal post --kind money --line account=TILL,amount_minor=1,currency=SGD "
        "--line account=FLOAT,amount_minor=-1,currency=SGD",
        who="bugis-agent",
        code=5,
        what="nor can their agent",
    )
    shop.do(
        "party add --code P-CARA --kind person --name 'Cara Ng' --phone '+65 8000 0003' --roles customer",
        who="bugis-agent",
        what="the agent may add a customer, as its person may",
    )
    shop.read(
        "record get --type party --code P-CARA",
        who="acct",
        what="the accountant sees no name or phone",
        test=lambda x: "Cara" not in json.dumps(x) and "8000 0003" not in json.dumps(x),
    )
    logged = int(shop.sql("select count(*) from control.access_log"))
    shop.read(
        "record get --type party --code P-CARA",
        who="mgr",
        what="the manager does",
        test=lambda x: "8000 0003" in json.dumps(x),
    )
    shop.check(
        "and that reading is on the log",
        int(shop.sql("select count(*) from control.access_log")) > logged,
        "no new line",
    )
    shop.do("role add --code auditor --name Auditor --for-kind person", what="a role of one's own")
    shop.do("permission set --role auditor --resource group:audit --scope all", what="with a permission")
    shop.do("permission set --role auditor --resource read:unit.list --scope all", what="and another")
    shop.do(
        "permission set --role auditor --resource read:unit.list --remove true",
        what="which is taken away",
    )
    shop.person("eve", role="auditor")
    shop.read("audit verify", who="eve", what="the auditor may verify", test=lambda x: x["ok"])
    shop.read("unit list", who="eve", code=5, what="and may not list units")
    g = shop.do("role grant --actor eve --role accountant", what="a second role")
    held = shop.read(
        "grant list --actor eve",
        what="the owner sees who holds what: both of eve's roles",
        test=lambda x: sorted(row["role"] for row in x["grants"]) == ["accountant", "auditor"],
    )
    shop.read("grant list", who="eve", code=5, what="and eve doesn't")
    ids = [row["grant"] for row in (held or {}).get("grants", []) if row["role"] == "accountant"]
    shop.do(f"role revoke --grant {ids[0] if ids else g.get('grant')}", what="the second is taken back, by the list's id")
    extra = shop.do("credential issue --actor eve --label spare", what="a spare key", dry=False)
    shop.credentials["eve2"] = extra["credential"]
    shop.do(
        "credential revoke --credential "
        f"{extra.get('id') or extra.get('credential_id') or extra.get('prefix')}",
        what="revoked",
    )
    shop.read("audit verify", who="eve2", code=5, what="and dead at once")
    shop.do("actor disable --actor eve", what="a person disabled")
    shop.read("audit verify", who="eve", code=5, what="is out at once")
    shop.do(
        "permission set --role manager --resource group:journal --scope unit "
        "--limits 'amount_minor:200000;currency:SGD;per_day:50'",
        what="a manager's limit of S$2,000.00",
    )
    shop.do(
        "account add --code TILL-B --name 'Till Bugis' --kind money --currency SGD --allow-negative true",
        what="a till at Bugis",
    )
    shop.do(
        "account add --code SALES-B --name 'Counter Bugis' --kind money --currency SGD "
        "--allow-negative true",
        what="its counter account",
    )
    shop.do(
        "journal post --kind money --unit SHOP-BUGIS "
        "--line account=TILL-B,amount_minor=200001,currency=SGD "
        "--line account=SALES-B,amount_minor=-200001,currency=SGD",
        who="mgr",
        code=5,
        rule="access.limit-amount",
        what="one cent over the limit: refused",
    )
    shop.do(
        "journal post --kind money --unit SHOP-BUGIS "
        "--line account=TILL-B,amount_minor=200000,currency=SGD "
        "--line account=SALES-B,amount_minor=-200000,currency=SGD",
        who="mgr",
        what="at the limit: done",
    )
    sums.book(TILL_B=200000, SALES_B=-200000)


def what_a_group_holds(shop, sums):
    shop.section("a command taken away from a role that has it by its group")
    adjust = "stock adjust --location LOC-BUGIS --reason damaged --line sku=SHOE-38-BLK,quantity=1"
    told = shop.do(
        "permission set --role staff --resource command:stock.adjust --remove true",
        code=2,
        rule="permission.by-group",
        what="the staff would still write off goods, by their group: refused, with the way",
        test=lambda x: x["facts"]["group"] == "group:stock-losses" and len(x["facts"]["instead"]) == 3,
    )
    way = (told.get("facts") or {}).get("instead") or []
    failed = []
    for number, line in enumerate(way):
        ended, answer = shop.raw([*shop.split(line.removeprefix("tql ")), "--key", f"by-group-{shop.tag}-{number}"])
        failed += [f"{line}: {answer.get('error')}"] if ended else []
    shop.check("the way it names, each command as it stands there", way and not failed, failed)
    shop.do(adjust, who="bugis", code=5, what="now they may not")
    ended, answer = shop.raw(shop.split("stockcount post --count SC-999999 --key by-group-count"), "bugis")
    shop.check("and what else the group held, posting a count, is theirs still", ended not in (0, 5), answer)


def a_limit_in_money(shop, sums):
    shop.section("a limit in money holds for every command that moves money")
    shop.do(
        "role add --code capped --name Capped --for-kind person",
        what="a role for one capped at S$100.00 a sale",
    )
    shop.do(
        "permission set --role capped --resource command:sale.record --scope unit "
        "--limits 'amount_minor:10000;currency:SGD;per_day:3'",
        what="and 3 sales a day",
    )
    shop.person("cat", role="capped", units="SHOP-BUGIS")
    before = shop.sql("select count(*) from kernel.entry")
    shop.do(
        "sale record --location LOC-BUGIS --line sku=SHOE-38-BLK,quantity=2,unit_price=59.00,tax_code=SR "
        "--payment method=cash,amount=118.00",
        who="cat",
        code=5,
        what="a sale of S$118.00 by them is refused",
    )
    if shop.sql("select count(*) from kernel.entry") != before:
        sums.move("LOC-BUGIS", "SHOE-38-BLK", -2)
        sums.move("BND-CUSTOMERS", "SHOE-38-BLK", 2)
        sums.book(COGS=5200, INVENTORY=-5200)
        sums.book(CASH=11800, SALES=-(11800 - 974), GST_OUTPUT=-974)


def whose_events(shop, sums):
    shop.section("the feed of events, for one who works at one shop")
    shop.do(
        "permission set --role capped --resource read:event.list --scope unit",
        what="who is capped may read the events of their unit",
    )
    shop.read(
        "event list --limit 1000",
        who="cat",
        what="they get those of Bugis, and not one that touches Tampines or the stockroom",
        test=lambda x: (
            x["more"] is False
            and any("LOC-BUGIS" in json.dumps(event) for event in x["events"])
            and not any(place in json.dumps(x["events"]) for place in ("LOC-TAMP", "LOC-STORE", "SHOP-TAMP"))
        ),
    )
    shop.do(
        "permission set --role capped --resource read:event.list --remove true",
        what="and may not any more",
    )


def each_shop_its_own_limit(shop, sums):
    shop.section("somebody capped in one shop who manages the other")
    shop.do("role grant --actor cat --role manager --units SHOP-TAMP", what="they manage the other shop as well, without a limit there")
    before = shop.sql("select count(*) from kernel.entry")
    shop.do(
        "sale record --location LOC-BUGIS --line sku=SHOE-38-BLK,quantity=2,unit_price=59.00,tax_code=SR "
        "--payment method=cash,amount=118.00",
        who="cat",
        code=5,
        what="in this shop they keep to its limit all the same",
    )
    if shop.sql("select count(*) from kernel.entry") != before:
        sums.move("LOC-BUGIS", "SHOE-38-BLK", -2)
        sums.move("BND-CUSTOMERS", "SHOE-38-BLK", 2)
        sums.book(COGS=5200, INVENTORY=-5200)
        sums.book(CASH=11800, SALES=-(11800 - 974), GST_OUTPUT=-974)


def who_gets_in(shop, sums):
    shop.section("who gets in: every command and read, tried by those who may not")
    registry = shop.registry()
    # one key that tried them all would be made to rest, so it is twenty a key
    keys = [shop.credentials["nobody"]]
    for number in range((len(registry["commands"]) + len(registry["reads"])) // 20):
        ended, answer = shop.raw(["credential", "issue", "--actor", "nobody", "--key", f"sweep-key-{shop.tag}-{number}"])
        if ended:
            raise RuntimeError(f"no key for the sweep: {answer.get('error')}")
        keys.append(answer["result"]["credential"])
    s = shop.seq()

    def example(field):
        return EXAMPLES.get(field["kind"], (field.get("choices") or ["x"])[0])

    def words(info):
        """The words of a command with something in each input it can't do without."""
        words = info["name"].split(".")
        for given in info["inputs"]:
            if not given.get("required"):
                continue
            if given["kind"] == "records":
                # a line may be named by one of two fields, and then neither is required by itself
                fields = [f for f in given["fields"] if f.get("required")] or given["fields"][:1]
                record = ",".join(f"{field['name']}={example(field)}" for field in fields)
                words += ["--" + SINGULAR.get(given["name"], given["name"]), record]
            else:
                words += ["--" + given["name"].replace("_", "-"), (given.get("choices") or [example(given)])[0]]
        return words

    wrong, open_reads = [], []

    def refused(info, how, code, answer):
        if code != 5:
            wrong.append((info["name"], how, code, (answer.get("error") or {}).get("message", "")[:90]))

    tried = 0
    for kind in ("commands", "reads"):
        for info in registry[kind]:
            shop.credentials["nobody"] = keys[tried // 20]
            tried += 1
            line = words(info)
            if kind == "commands":
                line += ["--key", f"sweep-{shop.tag}-{info['name']}"]
                refused(info, "no role, dry run", *shop.raw([*line, "--dry-run"], "nobody"))
            refused(info, "no key", *shop.raw(line, "nobody-at-all"))
            code, answer = shop.raw(line, "nobody")
            if code == 0:
                open_reads.append(info["name"])
            else:
                refused(info, "no role", code, answer)
    shop.credentials["nobody"] = keys[0]
    shop.check(
        f"{len(registry['commands']) + len(registry['reads'])} commands and reads without a key: every one refused; "
        "with a key and no role: refused",
        not wrong and len(registry["commands"]) > 100 and len(registry["reads"]) > 40,
        wrong,
    )
    shop.check("and nothing was written", shop.seq() == s, shop.seq() - s)
    shop.check(
        f"open to a key without a role: {', '.join(open_reads) or 'nothing'}",
        # what waits for approval, one's own requests and nobody else's: `what_waits` sees that it is empty for them
        open_reads == ["approval.list"],
        open_reads,
    )


def nothing_personal_is_shown(shop, sums):
    """Somebody who may read everything but what is personal asks every question the owner asked: no answer
    may hold a customer's name, phone or e-mail."""
    shop.section("personal data, asked for by somebody who may read all the rest")
    registry = shop.registry()
    shop.do(
        "role add --code eyes --name Eyes --for-kind person",
        what="a role that may read, and see nothing personal",
    )
    bad = []
    for x in registry["reads"]:
        ended, answer = shop.raw(
            [
                "permission", "set", "--role", "eyes", "--resource", "read:" + x["name"], "--scope", "all",
                "--key", "eyes-" + x["name"],
            ],
        )
        if ended:
            bad.append((x["name"], answer.get("error", {}).get("message", "")[:80]))
    shop.check("it may use every read", not bad and len(registry["reads"]) > 40, bad[:6] or len(registry["reads"]))
    shop.person("ida", role="eyes")
    people = shop.rows(
        "select distinct name || chr(9) || coalesce(phone, '') || chr(9) || coalesce(email, '') "
        "from kernel.party_version v join kernel.party p on p.id = v.party_id "
        "where v.name <> '[redacted]' and p.kind = 'person'"
    )
    known = [word for row in people for word in row.split("\t") if len(word) > 5]
    persons = shop.rows("select code from kernel.party p where kind = 'person' limit 12")
    parties = shop.rows("select code from kernel.party limit 12")
    documents = shop.rows("select number from kernel.document where party_id is not null limit 25")
    batches = shop.rows("select code from control.import_batch")
    requests = shop.rows("select number from control.pending_command")
    more = (
        [f"customer get --party {code}" for code in persons]
        + [f"record get --type party --code {code}" for code in parties]
        + [f"document render --number {number}" for number in documents]
        + [f"document get --number {number}" for number in documents]
        + [f"import describe --batch {batch}" for batch in batches]
        + [f"approval get --request {number}" for number in requests]
    )
    more += [
        "record list --type party", "export records --type party", "import list", "task list",
        "event list --limit 1000", "balance list", f"entry list --from {shop.today} --to {shop.today}",
        f"export entries --from {shop.today} --to {shop.today}", "business describe", "signin list", "rule list",
        "profile export", "stock uncosted",
    ]
    ask = list(dict.fromkeys(shop.asked + more))
    seen, answered = ({}, 0)
    for line in ask:
        ended, answer = shop.raw(shop.split(line), "ida")
        answered += ended == 0
        text = json.dumps(answer, ensure_ascii=False)
        hit = [w for w in known if w in text]
        if hit:
            seen[line[:110]] = hit[:3]
    shop.check(
        f"{answered} answers to {len(ask)} questions, and none of {len(known)} names, phones and e-mails in "
        "them",
        not seen and answered > 60 and (len(known) > 3),
        seen or (answered, len(known)),
    )
    mine = [
        line
        for line in ask
        if any((w in json.dumps(shop.raw(shop.split(line))[1], ensure_ascii=False) for w in known))
    ]
    shop.check(f"the owner, who may, finds them in {len(mine)} of the same answers", len(mine) >= 8, mine)
