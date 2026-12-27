"""Packs, imports, reports and files; the set-up as a profile; the agent's connection (MCP)."""
import csv
import json
import os
import urllib.request

from harness import fresh

# What went into TILL this month until the report is asked, by hand, in cents. What was undone went out again: it was
# in all the same.
INTO_THE_TILL = (
    5000  # S$50.00, the first journal
    + 1200  # S$12.00 by mistake, undone after it
    + 100  # S$1.00 with a field for the campaign
    + 600000  # S$6,000.00
)

# A pack with one of each thing a pack can bring.
ONE_OF_EACH = """[pack]
code = "e2e"
kind = "domain"
version = "1.0"
publisher = "TensorQuay"
[[numbering]]
doc_type = "e2e_note"
prefix = "EN-"
first = "posted"
[[numbering]]
doc_type = "e2e_reply"
prefix = "ER-"
first = "posted"
[[link_kinds]]
kind = "reply_to"
from = "e2e_reply"
to = "e2e_note"
[[tax_codes]]
code = "E2E"
name = "A code of its own"
applies_to = "sale"
[[templates]]
code = "e2e_note"
doc_types = ["e2e_note"]
condition = "true"
order = 1
title = "Note"
header = ["number", "date"]
columns = ["sku", "quantity"]
totals = ["total"]
text = ["-"]
[[settings]]
code = "e2e.word"
label = "A word"
shape = "text"
[[measures]]
code = "e2e_lines"
subject = "journal_line"
aggregate = "count"
value_kind = "number"
"""


def newest(shop, pack):
    """The file of a pack's newest version, such as domain/stock-1.1.toml."""
    folder, name = os.path.split(pack)
    versions = [file for file in os.listdir(f"{shop.packs}/{folder}") if file.startswith(f"{name}-1.")]
    return f"{shop.packs}/{folder}/{sorted(versions)[-1]}"


def packs_files_and_reports(shop, sums):
    shop.section("packs, imports, reports, files, the profile, the agent's connection")
    P = shop.packs
    nothing = lambda o: "nothing to do" in o
    s = shop.seq()
    shop.ledgerd(
        "pack", "install", f"{P}/reference/ref-stock-country-1.0.toml", "--dry-run",
        what="a pack's plan first",
    )
    shop.check("which writes nothing", shop.seq() == s, shop.seq() - s)
    for f, n in (
        ("reference/ref-stock-country-1.0", "accounts for stock"),
        ("reference/ref-sales-country-1.0", "accounts, GST and ways to pay"),
        ("domain/stock-1.0", "stock"),
        ("domain/sales-1.0", "sales"),
        ("domain/customers-1.0", "customers"),
        ("reference/ref-sales-templates-1.0", "the invoice's form"),
        ("trade/fashion-retail-1.0", "fashion retail"),
        ("trade/online-seller-1.0", "online seller"),
    ):
        shop.ledgerd("pack", "install", f"{P}/{f}.toml", what=f"pack installed: {n}")
    shop.ledgerd(
        "pack", "install", f"{P}/domain/sales-1.0.toml",
        what="installed again: nothing to do",
        test=nothing,
    )
    shop.do(
        "permission set --role manager --resource group:customers --scope unit",
        what="a manager is given the customers by hand, as our notes said while the pack was 1.0",
    )
    for f in ("stock", "sales", "customers"):
        shop.ledgerd(
            "pack", "upgrade", f"{P}/domain/{f}-1.1.toml",
            what=f"{f} upgraded to 1.1",
            test=lambda o: '"version":"1.1"' in o,
        )
    shop.ledgerd(
        "pack", "upgrade", f"{P}/domain/sales-1.1.toml",
        what="upgraded again: nothing to do",
        test=nothing,
    )
    packs = ("domain/stock", "domain/sales", "domain/customers", "trade/fashion-retail", "trade/online-seller")
    todays = [newest(shop, f) for f in packs]
    # the business has a stock report of its own by then
    shop.do(
        "report save --code stock-on-hand --name 'My shelf' --measures on_hand_end --group-by item --period 2000-01-01..",
        what="a report of one's own, under the code of the pack's",
    )
    # and its owner took the sales away from the staff, as a whole: today's pack gives them in single commands
    shop.do(
        "permission set --role staff --resource group:sales --remove true",
        what="the staff don't sell for a while: the owner takes it away",
    )
    kept = []
    for file in todays:
        said = shop.ledgerd("pack", "upgrade", file, what=f"brought up to today's: {os.path.basename(file)[:-9]}")
        kept += [line for one in said.splitlines() if one.startswith("{") for line in json.loads(one).get("kept", [])]
    told = next((line for line in kept if "stock-on-hand" in line), "")
    shop.read(
        "report run --code stock-on-hand",
        what="the upgrade keeps it, and says so by its name",
        test=lambda x: x["report"]["name"] == "My shelf" and 'your own "My shelf" is kept' in told,
    )
    away = [line for line in kept if line.startswith("staff may not use the group sales, as owner decided on")]
    may = shop.sql("select count(*) from control.permission where role_code = 'staff' and resource in ('group:sales', 'command:sale.record')")
    shop.check(
        "what the owner took away as a whole doesn't come back in parts, and each part is told",
        may.strip() == "0" and len(away) == 10,
        f"{may.strip()} there, told: {away}",
    )
    # the staff sell again: the commands the upgrade gave
    for line in away:
        shop.do(line.split(": tql ")[1], what="as the pack has it: " + line.split("--resource ")[1].split()[0])
    shop.do(told.split("the pack's: tql ")[-1], what="and the command it gives takes the pack's")
    shop.read(
        "pack list",
        what="and each is the newest there is: the rest of the run is on these",
        test=lambda x: {os.path.basename(file)[:-5] for file in todays}
        <= {f"{pack['code']}-{pack['version']}" for pack in x["packs"]},
    )
    shop.ledgerd("pack", "install", f"{P}/reference/ref-domain-1.0.toml", what="a reference pack")
    shop.ledgerd(
        "pack", "upgrade", f"{P}/reference/ref-domain-1.1.toml",
        what="upgraded: only the difference",
    )
    shop.ledgerd("pack", "remove", "ref-domain", what="and removed")
    shop.read(
        "pack list",
        what="the packs are listed",
        test=lambda x: (
            {"stock", "sales", "customers", "fashion-retail", "online-seller"} <= installed(x)
            and "ref-domain" not in installed(x)
        ),
    )
    # imports
    with open(f"{shop.work}/items.csv", "w") as f:
        f.write(
            'Code;Name;SKU;Category\n' + '\n'.join((f"TEE{i}; Tee {i} ;TEE-{i};apparel" for i in range(1, 6))) + '\n',
        )
    b = upload(shop, f"{shop.work}/items.csv", "items", "a file of 5 items, with semicolons and stray spaces")
    shop.do(
        f"import map --batch {b} --proposed true",
        what="its columns are matched by their names",
        events=None,
    )
    shop.do(
        f"import preview --batch {b}",
        what="previewed",
        events=None,
        dry=False,
        test=lambda x: x["counts"].get("would_be_done") == 5,
    )
    shop.do(
        f"import apply --batch {b}",
        what="5 items applied",
        events=None,
        dry=False,
        test=lambda x: x["counts"].get("applied") == 5,
    )
    with open(f"{shop.work}/parties.csv", "w") as f:
        f.write(
            "code,kind,name,phone\nC-1,person,Dan Ho,+65 8000 0101\nC-2,person,Eve Koh,+65 8000 "
            "0102\nC-1,person,Dan Ho,+65 8000 0101\nP-ALICE,person,Alice Tan,+65 8000 0001\n",
        )
    b = upload(
        shop,
        f"{shop.work}/parties.csv",
        "parties",
        "a file of customers with one line twice and one known already",
    )
    shop.do(
        f"import map --batch {b} --proposed true --fixed roles:customer",
        what="mapped, all as customers",
        events=None,
    )
    shop.do(
        f"import preview --batch {b}",
        what="2 would be done, 2 are duplicates",
        events=None,
        dry=False,
        test=lambda x: (
            x["counts"].get("would_be_done") == 2
            and sum((v for a, v in x["counts"].items() if a != "would_be_done")) == 2
        ),
    )
    shop.do(
        f"import apply --batch {b}",
        what="2 applied",
        events=None,
        dry=False,
        test=lambda x: x["counts"].get("applied") == 2,
    )
    s = shop.seq()
    ended, answer = shop.raw(["import", "apply", "--batch", b, "--key", "again-" + shop.tag])
    shop.check(
        "applied again: no customer twice",
        (answer.get("result") or {}).get("counts", {}).get("applied", 0) == 0,
        answer,
    )
    b = upload(shop, f"{shop.work}/items.csv", "items", "the same file again", same=True) or b
    with open(f"{shop.work}/items2.csv", "w") as f:
        f.write('Code,Name,SKU\nCAP,Cap,CAP-1\n')
    b = upload(shop, f"{shop.work}/items2.csv", "items", "another file")
    shop.do(f"import cancel --batch {b}", what="cancelled")
    shop.read(
        "import list",
        what="the imports are listed",
        test=lambda x: len(x.get("batches") or x.get("imports")) >= 3,
    )
    shop.read(f"import describe --batch {b}", what="and described", test=lambda x: "cancel" in json.dumps(x))
    # reports
    shop.do(
        "measure define --code avg_line --expression 'amount_total / line_count' --places 2",
        what="a measure of one's own",
    )
    shop.read("measure list", what="the measures are listed", test=lambda x: "avg_line" in json.dumps(x))
    shop.read(
        f"report query --measures amount_in --group-by account --period {shop.today:%Y-%m} --where 'account = TILL'",
        what="money into the till this month equals the key",
        test=lambda x: amounts(x) == [INTO_THE_TILL],
    )
    shop.do(
        "report save --code till-by-month --measures amount_in --group-by month --where 'account = TILL'",
        what="a report saved",
    )
    shop.read("report run --code till-by-month", what="run")
    shop.read("report list", what="listed", test=lambda x: "till-by-month" in json.dumps(x))
    for f, magic in (("pdf", b'%PDF'), ("csv", b'')):
        out = f"{shop.work}/till.{f}"
        fresh(out)
        ended, answer = shop.raw(["report", "render", "till-by-month", "--format", f, "--file", out])
        shop.check(
            f"as a {f.upper()} file",
            ended == 0 and os.path.getsize(out) > 30 and open(out, "rb").read(4).startswith(magic),
            (ended, answer),
        )
    shop.do("report retire --code till-by-month", what="retired")
    shop.do("measure retire --code avg_line", what="the measure too")
    # files out
    d = str(shop.today)
    for w, n in (
        (f"export entries --from {d} --to {d}", "entries"),
        ("export records party", "party"),
        ("export records item", "item"),
        ("export records accounts", "accounts"),
    ):
        out = f"{shop.work}/{n}.csv"
        fresh(out)
        ended, answer = shop.raw([*w.split(), "--file", out])
        rows = list(csv.reader(open(out))) if ended == 0 else []
        shop.check(f"exported: {n}", ended == 0 and len(rows) > 3, (ended, answer, len(rows)))
    shop.read(
        f"entry list --from {d} --to {d}",
        what="the day's entries",
        test=lambda x: len(json.dumps(x)) > 500,
    )
    shop.read("account list", what="the accounts", test=lambda x: "TILL" in json.dumps(x))
    shop.read("record list --type item", what="the items", test=lambda x: "LACE" in json.dumps(x))
    ended, answer = shop.raw(["profile", "export"])
    shop.check("the business's set-up as a profile", ended == 0, answer)
    open(f"{shop.work}/profile.json", "w").write(json.dumps(answer.get("result")))
    q = shop.read(
        "setup questions",
        what="the guided set-up's questions",
        test=lambda x: len(json.dumps(x)) > 300,
    )
    shop.read(
        "business describe",
        who="mgr-agent",
        what="the agent is told what there is and what it may do",
        test=lambda x: x["business"]["name"] == "Bugis Shoes" and "journal.post" in json.dumps(x["may"]),
    )
    over_mcp(shop)


def installed(listed):
    """The codes of the packs that are installed, from what `pack list` answers."""
    return {pack["code"] for pack in listed["packs"] if pack["state"] == "installed"}


def upload(shop, path, kind, what, same=False):
    ended, answer = shop.raw(["import", "upload", path, "--kind", kind])
    b = (answer.get("result") or {}).get("batch") or (answer.get("error") or {}).get("facts", {}).get("batch")
    shop.check(what, (ended == 0 or same) and b, (ended, answer))
    return b


def amounts(x):
    return [v for row in x["rows"] for a, v in row.items() if a.startswith("amount")]


def over_mcp(shop):
    def call(method, params, who="mgr-agent", door="/mcp"):
        q = urllib.request.Request(
            shop.url + door,
            json.dumps({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}).encode(),
            {
                "Authorization": "Bearer " + shop.credentials[who],
                "content-type": "application/json",
                "accept": "application/json, text/event-stream",
            },
        )
        with urllib.request.urlopen(q, timeout=30) as a:
            t = a.read().decode()
        return json.loads(t[t.index("{"):])

    n = call("tools/list", {})["result"]["tools"]
    shop.check(
        f"MCP lists the agent's tools ({len(n)})", len(n) > 20 and "journal_post" in {t["name"] for t in n},
        len(n),
    )
    a = call("tools/call", {"name": "balance_list", "arguments": {"account": "TILL"}})
    shop.check("a read through MCP", not a["result"].get("isError"), a)
    s = shop.seq()
    a = call("tools/call", {"name": "actor_add", "arguments": {"code": "x", "kind": "person", "key": "m1"}})
    shop.check(
        "a forbidden command through MCP: refused, nothing written",
        (a.get("error") or a["result"].get("isError")) and shop.seq() == s,
        a,
    )

    # the small door: three tools, and by them the same commands
    def small(tool, **arguments):
        a = call("tools/call", {"name": tool, "arguments": arguments}, door="/mcp/compact")
        return a.get("result", {}).get("structuredContent") or a

    few = [t["name"] for t in call("tools/list", {}, door="/mcp/compact")["result"]["tools"]]
    areas = small("ledger_commands")["result"]["areas"]
    told = {c["name"] for area in areas for c in small("ledger_commands", area=area["area"])["result"]["commands"]}
    shop.check(
        f"the small door: three tools, and the {len(told)} commands the other door lists",
        len(few) == 3 and {name.replace(".", "_") for name in told} == {t["name"] for t in n},
        (few, areas),
    )
    s = shop.seq()
    money = [("TILL-B", 100), ("SALES-B", -100)]
    lines = [{"account": account, "amount_minor": amount, "currency": "SGD"} for account, amount in money]
    money = {"kind": "money", "unit": "SHOP-BUGIS", "lines": lines}
    tried = small("ledger_run", name="journal.post", inputs=money, dry_run=True)
    shop.check("a dry run by the small door: an answer, and nothing written", tried.get("ok") and shop.seq() == s, tried)


def sign_in_links_and_packs_that_go(shop, sums):
    shop.section("sign-in links, connecting one's own agent, packs that go")
    shop.do(
        "signin enrol --actor mgr",
        what="a link for the manager to enrol for the approval page",
        dry=False,
        test=lambda x: "https://" in json.dumps(x),
    )
    shop.read(
        "signin list",
        what="nobody is enrolled by a link alone",
        test=lambda x: x["rows"] == [],
    )
    shop.do("signin revoke --actor mgr", what="and ended", events=None)
    connected = shop.do(
        "credential connect --agent mgr-agent",
        who="mgr",
        what="the manager connects their own agent",
        dry=False,
        events=None,
        test=lambda x: "credential" in json.dumps(x),
    )
    shop.do("credential connect --agent bugis-agent", who="mgr", code=5, what="and nobody else's")
    shop.read(
        "credential list --actor mgr",
        what="the owner sees the keys of the manager and of the manager's agents, nobody else's, and never a key",
        test=lambda x: {"mgr", "mgr-agent"} <= {key["actor"] for key in x["credentials"]}
        and all("mgr" in (key["actor"], key["for"]) for key in x["credentials"])
        and "tqk1_" not in json.dumps(x),
    )
    told = shop.guesses(connected["credential"])
    ended, answer = shop.raw(["actor", "me"], cred=connected["credential"])
    shop.check(
        "a key that tries thirty addresses that aren't there rests, and the owner is told",
        told and ended != 0 and "it is answered again in" in answer["error"]["message"],
        (told, ended, answer),
    )
    shop.do(
        f"credential takeback --credential {connected['credential_id']}",
        who="mgr",
        what="the manager takes that key back",
    )
    ended, answer = shop.raw(["actor", "me"], cred=connected["credential"])
    shop.check("and it works no more, resting or not", ended == 5, (ended, answer))
    with open(f"{shop.work}/e2e-pack.toml", "w") as pack:
        pack.write(ONE_OF_EACH)
    shop.ledgerd(
        "pack", "install", f"{shop.work}/e2e-pack.toml",
        what="a pack with one of each: numbering, links, tax, form, setting, measure",
    )
    shop.ledgerd("pack", "remove", "customers", code=4, what="a pack that others need can't be removed")
    shop.ledgerd("pack", "remove", "e2e", what="the small pack goes, and all it brought")
    shop.read("setting list", what="its setting is gone", test=lambda x: "e2e.word" not in json.dumps(x))
