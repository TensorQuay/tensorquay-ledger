"""A person erased for good, from every table; and at the very end every shelf and account against the sums by hand."""
import json
import re

from packs_and_files import upload


def erased_means_erased(shop, sums):
    shop.section("erased means erased: a customer who came in by a file")
    shop.check(
        "the search finds her while she is there", "kernel.party_version" in left_of(shop, "Eve Koh"),
        left_of(shop, "Eve Koh"),
    )
    # what two customers have in common must not name either of them
    shop.do(
        "field add --record-type party --name city --data-type text --field-class personal",
        what="a personal field: the city",
    )
    shop.do(
        "customer add --code C-SUE --kind person --name 'Sue Tay' --phone '+65 8000 0301' --city Singapore",
        what="Sue lives in Singapore",
    )
    shop.do("party update --code C-2 --name 'Eve Koh' --city Singapore", what="so does Eve")
    own = f"kept-{shop.tag}"
    shop.do(
        "journal post --kind money --unit SHOP-BUGIS --line account=TILL-B,amount_minor=300,currency=SGD "
        "--line account=SALES-B,amount_minor=-300,currency=SGD --reason 'courier to Singapore office'",
        key=own,
        what="a reason that has the city in it, and nothing to do with her",
    )
    sums.book(TILL_B=300, SALES_B=-300)
    shop.do(
        "party redact --code C-2 --reason 'Eve Koh asked'",
        code=2,
        rule="party.erasure-names-them",
        what="a reason that names her is refused: it would stay for ever",
    )
    dry = (
        shop.raw(
            shop.split(f"party redact --code C-2 --reason 'Asked by e-mail' --key look-{shop.tag} --dry-run")
        )[1]["result"]
    )
    done = shop.do("party redact --code C-2 --reason 'Asked by e-mail'", what="she asks to be forgotten")
    shop.check(
        "the dry run had said the same, count for count",
        dry["blanked"] == done.get("blanked") and dry["reasons_blanked"] == done.get("reasons_blanked"),
        (dry.get("blanked"), done.get("blanked")),
    )
    reason = shop.sql(f"select reason from kernel.event where idempotency_key = '{own}'").strip()
    shop.check(
        "the other reason stays, though it names her city",
        reason == "courier to Singapore office",
        reason,
    )
    shop.check(
        "Sue's city and phone stay",
        (
            "8000 0301" in json.dumps(shop.raw(["record", "get", "--type", "party", "--code", "C-SUE"])[1])
            and "Singapore" in json.dumps(shop.raw(["record", "get", "--type", "party", "--code", "C-SUE"])[1])
        ),
        "gone",
    )
    shop.do(
        "party update --code C-2 --name 'Eve Koh'",
        code=2,
        rule="party.redacted",
        what="an erased customer takes no name again",
    )
    x = left_of(shop, "Eve Koh", "8000 0102")
    shop.check("nothing of her is left in any table", not x, x)
    # a month that is not over: the last four weeks end today, and the answer says so
    month = shop.today.strftime("%Y-%m")
    asked = f"report query --measures units_sold,weeks_of_cover --group-by item.season --period {month}"
    m = shop.raw(shop.split(asked))[1].get("result", {})
    shop.check(
        "sales of today are in the last four weeks, in a month that is not over",
        any((x.get("weeks_of_cover") for x in m.get("rows", []))) and m.get("window_to") == str(shop.today),
        (m.get("rows"), m.get("notes"), m.get("window_to")),
    )
    # the same person recorded twice
    shop.do(
        "customer add --code C-TW1 --kind person --name 'Tom Wee' --phone '+65 8000 0401'",
        what="Tom, from the counter",
    )
    shop.do(
        "customer add --code C-TW2 --kind person --name 'Tom Wee' --phone '80000401'",
        what="Tom again, his number written another way",
    )
    answer = (
        shop.raw(
            shop.split(f"party redact --code C-TW1 --reason 'Asked by e-mail' --key twice-{shop.tag} --dry-run")
        )[1]
    )
    w = json.dumps(answer.get("warnings"))
    shop.check("the dry run names the other record of his", "C-TW2" in w, w[:300])
    twice = shop.do(
        "party redact --code C-TW1 --reason 'Asked by e-mail'",
        what="erased: the answer says it too",
    )
    said = json.dumps(twice["_warnings"])
    shop.check("and its warning names the other record too", "C-TW2" in said, said[:300])
    kept = shop.sql(
        "select result::text || inputs::text from kernel.event where command = 'party.redact' "
        "order by seq desc limit 1"
    )
    shop.check(
        "and the history keeps no code of the other one", "C-TW1" in kept and "C-TW2" not in kept, kept[:300],
    )
    shop.check(
        "his other record is as it was",
        "8000" in json.dumps(shop.raw(["record", "get", "--type", "party", "--code", "C-TW2"])[1]),
        "gone",
    )
    with open(f"{shop.work}/half.csv", "w") as f:
        f.write('code,kind,name\nC-H1,person,Half One\nC-H2,nobody,Half Two\n')
    b = upload(shop, f"{shop.work}/half.csv", "parties", "a file with one good row and one bad one")
    shop.do(f"import map --batch {b} --proposed true --fixed roles:customer", what="mapped", events=None)
    shop.do(f"import preview --batch {b}", what="previewed: one of two would be done", events=None, dry=False)
    shop.do(
        f"import apply --batch {b}",
        what="one is applied, one fails",
        events=None,
        dry=False,
        test=lambda x: x["counts"].get("applied") == 1,
    )
    shop.do(
        f"import close --batch {b}",
        what="closed as it is: the answer says what was left undone",
        test=lambda x: x["left_undone"]["failed"] == 1,
    )
    shop.check(
        "and its rows are gone from the database",
        shop.sql(
            f"select count(*) from control.import_row where batch_code = '{b}' and cells is not null"
        ).strip() == "0",
        "rows left",
    )
    shop.ledgerd("job", "run", "clear-imports", what="the nightly job for files nobody finished runs")


def left_of(shop, *words):
    """Where any of these words still stands: every table of every schema of ours, taken from the catalogue."""
    found = {}
    for w in words:
        like = "%" + w.replace("'", "''") + "%"
        q = (
            "select n.nspname || '.' || c.relname from pg_class c join pg_namespace n on n.oid = c.relnamespace "
            "where c.relkind = 'r' and n.nspname !~ '^(pg_|information_schema)' "
            "and (xpath('/row/c/text()', query_to_xml(format("
            f"'select count(*) as c from %I.%I t where t::text like %L', n.nspname, c.relname, '{like}'"
            "), false, true, '')))[1]::text::int > 0 order by 1"
        )
        for x in shop.sql(q).split():
            found.setdefault(x, []).append(w)
    return found


def the_books(shop, sums):
    shop.section("every shelf and every account against the sums worked out by hand")
    rows = shop.read("balance list")["balances"]
    got = {}
    for b in rows:
        key = (b["account"], b["sku"]) if b.get("sku") else b["account"]
        v = b.get("quantity", b.get("quantity_posted", b.get("amount_minor", b.get("amount_minor_posted"))))
        got[key] = got.get(key, 0) + float(v)
    want = {**{a: v for a, v in sums.stock.items()}, **sums.money}
    wrong = {
        str(a): (got.get(a, 0), want.get(a, 0))
        for a in set(got) | set(want)
        if abs(got.get(a, 0) - want.get(a, 0)) > 1e-09
    }
    shop.check(
        f"all {len(want)} balances equal the hand-made key", not wrong,
        {"balance: (Ledger, key)": wrong, "row": rows[:1]},
    )
    shop.check("the key itself sums to nothing", sum(sums.money.values()) == 0, sum(sums.money.values()))
    on_hand = sum(
        v * {"SHOE-38-BLK": 2600, "SHOE-39-BLK": 2600, "SHOE-40-BLK": 2600, "BAG-1": 4000}.get(s, 0)
        for ((l, s), v) in sums.stock.items()
        if l.startswith("LOC")
    )
    shop.check(
        f"the stock's value in the books, S${sums.money['INVENTORY'] / 100:.2f}, is what the shelves hold "
        "at cost",
        on_hand == sums.money["INVENTORY"],
        on_hand,
    )
    # whatever moved goods at a place is read by the job that watches for low stock: a shop runs low by what it sells
    with open(f"{shop.repo}/crates/ledger-mod-stock/src/low.rs") as file:
        watched = set(re.findall(r'"([a-z.]+)"', re.search(r"MOVES_STOCK.*?= \[(.*?)\];", file.read(), re.S)[1]))
    moved = set(
        shop.rows(
            "select distinct e.command from kernel.event e "
            "join kernel.entry n on n.business_id = e.business_id and n.event_id = e.id "
            "join kernel.entry_line l on l.business_id = n.business_id and l.entry_id = n.id "
            "join kernel.account a on a.business_id = l.business_id and a.id = l.account_id "
            "where a.kind = 'quantity' and a.org_unit_id is not null"
        )
    )
    shop.check(
        f"all {len(moved)} commands that moved goods at a place are read for low stock", moved and moved <= watched,
        sorted(moved - watched),
    )
