"""The agents sell, within limits; and what waits for whom."""
import json


def agents_sell(shop, sums):
    shop.section("the agents sell, within limits")
    sale = (
        "sale record --location LOC-BUGIS --line sku=SHOE-38-BLK,quantity=1,unit_price=59.00,tax_code=SR "
        "--payment method=cash,amount=59.00"
    )
    shop.read(
        "business describe",
        who="bugis-agent",
        what="the counter's agent is told today's date, how a sale is paid and its tax codes",
        test=lambda x: (
            x["today"]["date"] == str(shop.today)
            and {"cash", "card"} <= set(x["sales"]["ways_to_pay"])
            and any((c["code"] == "SR" and c["rate"] == "9" for c in x["sales"]["tax_codes"]))
            and "sale.record" in json.dumps(x["may"])
        ),
    )
    s = shop.do(sale, who="bugis-agent", what="it sells a pair for S$59.00 cash")
    sums.sold("LOC-BUGIS", "SHOE-38-BLK", price=5900, cost=2600)
    held = shop.do(
        f"refund record --of {s.get('document')} --line sku=SHOE-38-BLK,quantity=1 --restock true "
        "--payment method=cash,amount=59.00",
        who="bugis-agent",
        code=3,
        what="a refund it only proposes",
        rule="propose-only",
    )
    shop.do(
        f"approval reject --request {held['facts']['request']} --reason 'She kept them'",
        who="mgr",
        what="which the manager refuses",
        dry=False,
    )
    shop.do(
        f"invoice void --invoice {s.get('document')} --reason x",
        who="bugis-agent",
        code=5,
        what="an invoice it can't undo",
    )
    shop.do(
        "sale record --location LOC-TAMP --line sku=SHOE-38-BLK,quantity=1,unit_price=59.00,tax_code=SR "
        "--payment method=cash,amount=59.00",
        who="bugis-agent",
        code=5,
        what="nor sell at Tampines",
    )
    old = f" --effective-at {shop.day(-40)}T10:00:00+08:00"
    held = shop.do(
        sale + old,
        who="bugis-agent",
        code=3,
        what="its sale of 40 days ago waits: the shop's own rule holds it first",
        rule="sale-back-dated",
    )
    q = held["facts"]["request"]
    shop.read(
        f"approval get --request {q}",
        what="and both reasons stand in the request",
        test=lambda x: "sale-back-dated" in json.dumps(x) and "agent-other-day" in json.dumps(x),
    )
    shop.do(f"approval approve --request {q}", who="bugis-agent", code=5, what="the agent can't approve it")
    shop.do(
        f"approval reject --request {q} --reason 'Wrong day'",
        who="mgr",
        what="the manager says no",
        dry=False,
    )
    shop.do(
        sale + f" --effective-at {shop.day(1)}T10:00:00+08:00",
        who="mgr-agent",
        code=4,
        what="a sale of tomorrow is no sale yet",
    )
    held = shop.do(
        sale + f" --effective-at {shop.day(-1)}T10:00:00+08:00",
        who="mgr-agent",
        code=3,
        what="yesterday's sale by the manager's agent waits",
        rule="agent-other-day",
        test=lambda x: "yesterday" in x["message"],
    )
    ended, answer = shop.raw(["approval", "list"], "mgr")
    shop.check(
        "the manager can see what waits for them without being told the number",
        ended == 0 and held["facts"]["request"] in json.dumps(answer),
        (ended, (answer.get("error") or {}).get("message", "")[:90]),
    )
    what_waits(shop, held["facts"]["request"])
    shop.do(
        f"approval approve --request {held['facts']['request']}",
        who="mgr",
        what="its own person approves: recorded for yesterday",
        dry=False,
    )
    sums.sold("LOC-BUGIS", "SHOE-38-BLK", price=5900, cost=2600)
    shop.do(
        sale + " --effective-at 2026-11-31T10:00:00+08:00",
        who="bugis-agent",
        code=4,
        what="31 November is a wrong input, not a fault to try again",
    )
    shop.do(
        "rule set --code agent-other-day --applies-to group:sales --effect approval --condition 'true'",
        code=4,
        what="no rule takes the gate's own code",
    )


def what_waits(shop, q):
    """What waits, and for whom, while request `q` waits: a sale of yesterday, asked for by the manager's agent."""

    def listed(who, *more):
        ended, answer = shop.raw(["approval", "list", *more], who)
        res = answer.get("result") or {} if ended == 0 else {}
        return ({x["request"]: x for x in res.get("requests", [])}, res, ended)

    mine, _, _ = listed("mgr")
    line = mine.get(q, {})
    shop.check(
        "their line says that it is theirs to decide, which command, which day and until when",
        (
            line.get("yours") is True
            and line.get("command") == "sale.record"
            and line.get("day")
            and line.get("expires")
        ),
        line,
    )
    shop.check(
        "and nothing of what was sold, for how much or to whom",
        line and not any(w in json.dumps(line) for w in ("SHOE", "59.00", "5900", "LOC-BUGIS")),
        line,
    )
    asked, whole, _ = listed("mgr-agent")
    shop.check(
        "their agent can say that it waits for its person, and never that it is its own to decide",
        (
            asked.get(q, {}).get("your_person") is True
            and asked[q].get("yours") is False
            and "your person" in whole.get("note", "")
        ),
        (asked.get(q), whole.get("note")),
    )
    others, _, ended = listed("bugis")
    shop.check("the counter's person doesn't see it", ended == 0 and q not in others, (ended, q))
    for read in ("status get", "business describe"):
        shop.read(
            read,
            who="mgr",
            what=f"{read} says how many wait for them",
            test=lambda x: x.get("waiting") == len([1 for y in mine.values() if y.get("yours")]),
        )
    shop.read(
        "status get",
        who="mgr-agent",
        what="and the agent's under a name of its own",
        test=lambda x: x.get("waiting_for_your_person", 0) >= 1 and "waiting" not in x,
    )
    shop.person("late")
    others, _, ended = listed("late")
    shop.check("somebody without a role sees nothing", ended == 0 and others == {}, (ended, others))
    g = shop.do(
        "role grant --actor late --role manager --units RETAIL",
        what="made a manager after it was asked",
    )
    shop.check(
        "it is theirs to decide at once", listed("late")[0].get(q, {}).get("yours") is True,
        listed("late")[0].get(q),
    )
    shop.do(f"role revoke --grant {g.get('grant') or g.get('id')}", what="and no manager any more")
    others, _, ended = listed("late")
    shop.check("it is gone from their list", ended == 0 and q not in others, (ended, others.get(q)))
    # one rule for both reads: in the list if and only if approval.get answers, for every request and
    # everybody
    numbers = [x for x in shop.sql("select number from control.pending_command order by 1").split('\n') if x]
    bad = []
    for who in ("owner", "mgr", "bugis", "tamp", "acct", "mgr-agent", "bugis-agent", "nobody", "late"):
        seen = {}
        for status in ("pending", "committed", "rejected", "refused", "expired"):
            cursor = []
            for _ in range(50):
                some, res, code = listed(who, "--status", status, "--limit", "7", *cursor)
                if code:
                    bad.append((who, status, "exit", code))
                    break
                twice = set(some) & set(seen)
                seen.update(some)
                bad += [(who, n, "twice") for n in twice]
                if not res.get("next_cursor"):
                    break
                cursor = ["--cursor", res["next_cursor"]]
        for n in numbers:
            answers = shop.raw(["approval", "get", "--request", n], who)[0] == 0
            if answers != (n in seen):
                bad.append(
                    (
                        who,
                        n,
                        "get answers" if answers else "get refuses",
                        "in the list" if n in seen else "not in the list",
                    ),
                )
    shop.check(
        f"the list has what approval get answers, no more and no less: {len(numbers)} requests, 9 people "
        "and agents",
        not bad and len(numbers) >= 8,
        bad[:8] or numbers,
    )
