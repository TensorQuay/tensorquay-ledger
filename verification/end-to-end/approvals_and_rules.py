"""Previews that go stale, what waits for a person, rules in words, fields and calculations of the business's own."""
import json
import re
import time

# A journal of so many cents from the counter into the till, at Bugis.
J = (
    "journal post --kind money --unit SHOP-BUGIS --line account=TILL-B,amount_minor={0},currency=SGD "
    "--line account=SALES-B,amount_minor=-{0},currency=SGD"
)


def previews_approvals_and_files(shop, sums):
    shop.section("previews that go stale, approvals, files of commands")
    ended, answer = shop.raw([*shop.split(J.format(700)), "--dry-run"])
    token = answer["state_token"]
    shop.do(J.format(300), who="mgr", what="someone else changes the till after my preview")
    sums.book(TILL_B=300, SALES_B=-300)
    shop.do(J.format(700) + f" --state-token {token}", code=6, dry=False, what="my old preview is refused")
    shop.do(
        "rule set --code journal.big --applies-to group:journal --effect approval --fact amount_minor "
        "--currency SGD --over 1000 --roles manager,back-office-agent",
        what="a rule: a manager's journal over S$1,000 waits",
    )
    held = shop.do(J.format(150000), who="mgr", code=3, what="S$1,500.00 by the manager waits")
    request = held["facts"]["request"]
    shop.read(
        f"approval get --request {request}",
        what="the owner sees the request",
        test=lambda x: "mgr" in json.dumps(x),
    )
    shop.do(f"approval approve --request {request}", who="mgr", code=5, what="the manager can't approve their own")
    shop.do(f"approval approve --request {request}", who="mgr-agent", code=5, what="an agent can't approve")
    shop.do(f"approval approve --request {request}", what="the owner approves: it is recorded", dry=False)
    sums.book(TILL_B=150000, SALES_B=-150000)
    held = shop.do(J.format(160000), who="mgr-agent", code=3, what="S$1,600.00 by the manager's agent waits")
    shop.do(
        f"approval reject --request {held['facts']['request']} --reason 'Not today'",
        what="the owner refuses it",
        dry=False,
    )
    shop.do(
        f"approval approve --request {held['facts']['request']}",
        code=2,
        dry=False,
        what="a refused request can't be approved",
    )
    shop.do(
        "rule set --code journal.short --applies-to command:unit.update --effect approval "
        "--condition true --roles manager --expires-after 'PT1S'",
        code=0,
        what="a rule whose requests live one second",
    )
    shop.do(
        "permission set --role back-office-agent --resource command:field.add --scope unit --propose true",
        what="the agent may only propose a new field",
    )
    proposed = shop.do(
        "field add --record-type item --name brand --data-type text",
        who="mgr-agent",
        code=3,
        what="the agent's new field waits for its person",
    )
    shop.do(
        f"approval approve --request {proposed['facts']['request']}",
        dry=False,
        who="mgr",
        what="and its person decides",
    )
    shop.read("rule list", what="the rules are listed", test=lambda x: "journal.big" in json.dumps(x))
    shop.do("rule retire --code journal.big", what="a rule retired")
    path = f"{shop.work}/e2e-day.tql"
    open(path, "w").write(
        "# a morning\n"
            + J.format(500) + "\n"
            + J.format(250) + "\n"
            + "journal post --kind quantity --line account=LOC-TEST,sku=LACE-1,quantity=-99 "
            "--line account=BND-TEST,sku=LACE-1,quantity=99\n"
            + "balance list --account TILL-B\n",
    )
    ended, answer = shop.raw(["apply", "-f", path])
    # its four lines: two journals, the oversell, and a question at the end
    lines = (answer.get("result") or answer.get("error", {}).get("facts", {})).get("lines", [])
    shop.check(
        "a file of commands: two done, the oversell refused",
        [line["exit"] for line in lines] == [0, 0, 2, 0],
        (ended, json.dumps(answer)[:400]),
    )
    sums.book(TILL_B=750, SALES_B=-750)
    before = shop.seq()
    ended, answer = shop.raw(["apply", "-f", path])
    shop.check("the same file again changes nothing", shop.seq() == before, (ended, shop.seq() - before))
    ended, answer = shop.raw(["describe", "journal", "post"])
    shop.check("a command describes itself", ended == 0 and "inputs" in json.dumps(answer), answer)


def fields_rules_and_calculations(shop, sums):
    shop.section("own fields, rules in words, calculations")
    shop.do(
        "field add --record-type item --name care --data-type choice --allowed-values wipe,wash "
        "--default wipe",
        what="a field of one's own",
    )
    shop.do(
        "item add --code SOLE --name Insole --variant sku=SOLE-1 --care burn",
        code=4,
        what="a value not in its list is refused",
    )
    shop.do("item add --code SOLE --name Insole --variant sku=SOLE-1", what="without one, the default")
    shop.read(
        "record get --type item --code SOLE",
        what="the default is there",
        test=lambda x: x["record"]["fields"]["care"] == "wipe",
    )
    shop.do(
        "field update --record-type item --name care --allowed-values wipe,wash,brush",
        what="a choice added",
    )
    shop.do("field rename --record-type item --name care --new-name upkeep", what="the field renamed")
    shop.do("item update --code SOLE --upkeep brush", what="the new name works")
    shop.do("field retire --record-type item --name upkeep", what="retired")
    shop.do("field restore --record-type item --name upkeep", what="and back")
    shop.read("field list", what="the fields are listed", test=lambda x: "upkeep" in json.dumps(x))
    shop.read(
        "rule check --applies-to group:journal --currency SGD "
        "--condition 'amount > 300.00 && lines.count() <= 20'",
        what="a rule is said back in words",
        test=lambda x: x["words"],
    )
    shop.do(
        "rule set --code sat --applies-to group:journal --effect refuse --condition 'amount > 5000.00' "
        f"--currency SGD --valid-from {shop.day(1)}",
        what="a rule that starts tomorrow",
    )
    shop.do(
        "journal post --kind money --line account=TILL,amount_minor=600000,currency=SGD "
        "--line account=FLOAT,amount_minor=-600000,currency=SGD",
        what="S$6,000.00 passes today",
    )
    sums.book(TILL=600000, FLOAT=-600000)
    shop.do("rule retire --code sat", what="that rule retired")
    shop.do("account add --code LEAVE --name Leave --kind quantity", what="a leave account")
    shop.do("account add --code BND-LEAVE --name Entitlement --kind boundary", what="where leave comes from")
    shop.do("item add --code LEAVE-IT --name Leave --kind day --variant sku=LEAVE-DAY", what="a day of leave")
    shop.do(
        "field add --record-type party --name level --data-type choice --allowed-values G1,G2,G3",
        what="a grade",
    )
    shop.do(
        "field add --record-type party --name started --data-type date --time-kind fact",
        what="a joining day",
    )
    shop.do(
        "party add --code P-MEI --kind person --name 'Mei Lin' --roles employee --level G2 "
        "--started 2025-03-15 --effective-at 2026-01-01T00:00:00+08:00",
        what="Mei, G2, since March 2025",
        test=lambda x: {"level": "G2", "started": "2025-03-15"}.items()
        <= shop.read("record get --type party --code P-MEI")["record"]["fields"].items(),
    )
    shop.do(
        "ratetable define --code leave_by_level --name 'Leave by grade' --keys level:text "
        "--values days:number",
        what="a table of leave by grade",
    )
    shop.do(
        "raterow set --table leave_by_level --keys level:G2 --values days:14 --valid-from 2026-01-01",
        what="G2: 14 days",
    )
    shop.do(
        "raterow set --table leave_by_level --keys level:G3 --values days:16 --valid-from 2026-01-01",
        what="G3: 16 days",
    )
    shop.read(
        "raterow find --table leave_by_level --keys level:G2 --on 2026-06-01",
        what="the row in force on a day is found",
        test=lambda x: "14" in json.dumps(x),
    )
    shop.do(
        "calculation define --code leave "
        "--formula 'min(lookup(leave_by_level, record.level).days + years_between(record.started, "
        "period.start), 18)' --record-type party --fields level,started --tables leave_by_level "
        "--period year --output-scale 1 --on-input-change adjust --valid-from 2026-01-01",
        what="the formula of her leave",
    )
    shop.do(
        "calculation post --calculation leave --for P-MEI --as-of 2027-01-01 --to LEAVE --from BND-LEAVE "
        "--sku LEAVE-DAY",
        what="2027: 14 + 1 year = 15 days",
        test=lambda x: float(x["value"]) == 15,
    )
    sums.move("LEAVE", "LEAVE-DAY", 15)
    sums.move("BND-LEAVE", "LEAVE-DAY", -15)
    shop.do(
        "party update --code P-MEI --level G3 --effective-at 2027-07-01T00:00:00+08:00",
        what="promoted from 1 July 2027",
    )
    # 181 of 365 days at 15, 184 of 365 at 17: 16.008…, one decimal: 16.0
    shop.do(
        "calculation recheck",
        what="the promotion adds the difference: 16.0 days",
        dry=False,
        again=False,
        test=lambda x: "16" in json.dumps(x),
    )
    sums.move("LEAVE", "LEAVE-DAY", 1)
    sums.move("BND-LEAVE", "LEAVE-DAY", -1)
    shop.read(
        "calculation explain --account LEAVE --party P-MEI --sku LEAVE-DAY",
        what="the number explains itself",
        test=lambda x: len(x["chain"]) == 2 and float(x["total"]) == 16,
    )
    shop.do(
        "rule set --code thank --applies-to command:externalid.map --effect follow-up --condition true "
        "--follow-command externalid.map "
        "--follow-inputs 'source:copy;external_id:F-1;type:variant;code:LACE-3'",
        what="a rule that asks for a follow-up",
    )
    shop.do(
        "externalid map --source webshop --external-id V-78 --type variant --code LACE-3",
        what="the command that sets it off",
    )
    for i in range(4):
        shop.ledgerd("job", "run", "follow-up", what=f"follow-ups, round {i + 1}")
    n = shop.sql(
        "select count(*) from kernel.event e join foundation.actor a on a.id = e.actor_id where a.code = "
        "'job' and e.command = 'externalid.map'",
    )
    shop.check("the follow-up ran once, and does not set itself off again", n == "1", f"{n} times")
    shop.do("rule retire --code thank", what="that rule retired")


def two_rules_and_a_stopped_agent(shop, sums):
    shop.section("two rules on one command, and an agent that was stopped")
    shop.do(
        "rule set --code two.a --applies-to group:journal --effect approval --fact amount_minor "
        "--currency SGD --over 50000 --roles manager,back-office-agent",
        what="a first rule: over S$500 waits",
    )
    shop.do(
        "rule set --code two.b --applies-to command:journal.post --effect approval "
        "--condition 'amount > 600.00' --currency SGD --roles manager,back-office-agent",
        what="a second one: over S$600 waits",
    )
    held = shop.do(J.format(70000), who="mgr", code=3, what="S$700.00 is held by both")
    request = held["facts"]["request"]
    shop.read(
        f"approval get --request {request}",
        what="the request names both rules",
        test=lambda x: "two.a" in json.dumps(x) and "two.b" in json.dumps(x),
    )
    before = shop.sql("select count(*) from kernel.entry")
    shop.do(f"approval approve --request {request}", dry=False, what="one approval settles it")
    done = shop.sql("select count(*) from kernel.entry") != before
    shop.check("and the entry is in the books", done, "no entry")
    if done:
        sums.book(TILL_B=70000, SALES_B=-70000)
    shop.person("tmp-agent", "agent", "mgr", "back-office-agent", "RETAIL")
    held = shop.do(J.format(80000), who="tmp-agent", code=3, what="an agent asks for S$800.00")
    request = held["facts"]["request"]
    shop.do("actor disable --actor tmp-agent", what="the agent is stopped")
    before = shop.sql("select count(*) from kernel.entry")
    ended, answer = shop.raw(["approval", "approve", "--request", request, "--key", "stopped-" + shop.tag])
    went = shop.sql("select count(*) from kernel.entry") != before
    shop.check(
        "its waiting request no longer goes through", ended != 0 and (not went), (ended, json.dumps(answer)[:300]),
    )
    if went:
        sums.book(TILL_B=80000, SALES_B=-80000)
    shop.do("rule retire --code two.a", what="the first rule retired")
    shop.do("rule retire --code two.b", what="and the second")


def what_runs_out_and_fails(shop, sums):
    shop.section("what runs out, moves, fails and is closed")
    shop.do(
        "unit move --unit SHOP-TAMP --under WHOLESALE",
        what="a shop moved to another part of the business",
    )
    shop.read(
        "balance list --account LOC-TAMP",
        who="mgr",
        what="the retail manager no longer sees it",
        test=lambda x: x["balances"] == [],
    )
    shop.do("unit move --unit SHOP-TAMP --under RETAIL", what="and back")
    shop.read(
        "balance list --account LOC-TAMP",
        who="mgr",
        what="and sees it again",
        test=lambda x: len(x["balances"]) > 0,
    )
    shop.do(
        "rule set --code short --applies-to group:journal --effect approval --fact amount_minor "
        "--currency SGD --over 100000 --roles manager --expires-after '1 second'",
        what="a rule whose requests live one second",
    )
    held = shop.do(J.format(110000), who="mgr", code=3, what="a request that will run out")
    request = held["facts"]["request"]
    time.sleep(1.5)
    shop.do(f"approval approve --request {request}", code=2, dry=False, what="too late to approve")
    shop.ledgerd("job", "run", "expire", what="the job closes it")
    shop.read(
        f"approval get --request {request}",
        what="it says expired",
        test=lambda x: "expired" in json.dumps(x),
    )
    shop.do("rule retire --code short", what="the rule retired")
    shop.do(
        "rule set --code bad-follow --applies-to command:note.add --effect follow-up --condition true "
        "--follow-command unit.close --follow-inputs 'unit:NO-SUCH'",
        what="a rule whose follow-up can't work",
    )
    shop.do("note add --party C-DAN --body again", what="set off")
    shop.ledgerd("job", "run", "follow-up", what="the follow-up is refused")
    t = shop.read(
        "task list",
        what="and a person is told by a task",
        test=lambda x: any("bad-follow" in task["sentence"] and "NO-SUCH" in task["sentence"] for task in x["tasks"]),
    )
    f = re.search('"follow_up": "([^"]+)"', json.dumps(t))
    shop.check("the task names the follow-up", f, json.dumps(t)[:500])
    ended, answer = shop.raw(
        ["document", "move", "--number", "S-000001", "--to", "reversed", "--key", "mv-" + shop.tag],
    )
    shop.check("a sale can't be moved to reversed by hand", ended == 2, (ended, answer))
    shop.do("note add --party C-DAN --body third", what="set off once more")
    w = shop.sql(
        "select f.id from control.follow_up f where f.status not in ('done', 'refused', 'closed') order by "
        "f.id desc limit 1",
    )
    shop.do(
        f"followup close --follow-up {w} --why 'Not needed'",
        what="a waiting follow-up closed by a person",
        dry=False,
    )
    shop.do("rule retire --code bad-follow", what="that rule retired")
    shop.read(
        "state hash",
        what="the state has a hash",
        test=lambda x: re.fullmatch("[0-9a-f]{128}", x["hash"]),
    )
