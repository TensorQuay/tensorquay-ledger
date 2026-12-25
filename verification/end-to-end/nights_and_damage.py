"""The night's jobs, a database changed by hand, a service killed at work."""
import json
import subprocess
import time

from approvals_and_rules import J
from harness import outcome


def the_nights_jobs(shop, sums):
    shop.section("the night's checks, tampering, backup")
    shop.ledgerd("job", "run", "expire", what="the job that closes what ran out")
    shop.ledgerd("job", "run", "follow-up", what="the job that runs follow-ups")
    shop.ledgerd(
        "job", "run", "reconcile",
        what="every balance equals its lines", test=lambda said: outcome(said)["count"] == 0,
    )
    shop.ledgerd(
        "job", "run", "verify", what="the nightly check of the chain", test=lambda said: outcome(said)["ok"] is True,
    )


def changed_behind_its_back(shop, sums):
    shop.section("changed behind its back")

    def on_the_shelf(pairs):
        shop.change(
            f"update kernel.balance set quantity_posted = quantity_posted + {pairs} "
            "where account_id = (select id from kernel.account where code = 'LOC-TAMP')"
        )

    on_the_shelf(1)
    shop.ledgerd(
        "job", "run", "reconcile",
        what="a shelf changed in the database by hand", test=lambda said: outcome(said)["count"] > 0,
    )
    shop.read("task list", what="is found, and a task says where", test=lambda x: "LOC-TAMP" in json.dumps(x))
    # half an hour of the jobs that run every fifteen seconds, as the service writes them
    shop.change(
        "insert into control.job_run (business_id, kind, worker, started_at, finished_at, status, outcome) "
        "select b.id, k, 'tick', clock_timestamp(), clock_timestamp(), 'done', '{\"count\": 0}' "
        "from foundation.business b, generate_series(1, 120) n, unnest(array['expire', 'follow-up']) k"
    )
    shop.read(
        "status get", what="and the status says so still in the morning",
        test=lambda x: next(job for job in x["jobs"] if job["kind"] == "reconcile")["outcome"]["count"] > 0,
    )
    on_the_shelf(-1)
    shop.ledgerd(
        "job", "run", "reconcile",
        what="put right: nothing more to find", test=lambda said: outcome(said)["count"] == 0,
    )
    events_changed(shop)
    a_dollar_moved(shop)


def tampered(shop, seq, change):
    """What becomes of event `seq` changed by hand, one of three: its number is named; nobody notices; or the database
    doesn't even take the change. Then nothing was changed, and "nobody noticed" would say nothing of Ledger. The
    event is put back as it was."""
    shop.sql(f"create table public.e2e_was as select * from kernel.event where seq = {seq}")
    try:
        if shop.try_change(f"update kernel.event set {change} where seq = {seq}") is not None:
            return "can't be written"
        answer = shop.read("audit verify")
        columns = shop.sql(
            "select string_agg(format('%I = w.%I', attname, attname), ', ') from pg_attribute "
            "where attrelid = 'kernel.event'::regclass and attnum > 0 and not attisdropped and attgenerated = ''"
        )
        shop.change(f"update kernel.event e set {columns} from public.e2e_was w where e.seq = {seq}")
    finally:
        shop.sql("drop table public.e2e_was")
    if answer["ok"]:
        return "not noticed"
    return "named" if answer.get("at") == seq else f"another is named: {answer}"


def events_changed(shop):
    """An event for each part of it that says why, from where, for whom and when: one that has that part."""
    another_person = (
        "(select a.id from foundation.actor a where a.id not in (actor_id, on_behalf_of) order by a.code limit 1)"
    )
    import_of = '{"kind": "import", "reference": "IMP-9:9"}'
    own_reason = "reason = 'put in', reason_salt = '\\x01', reason_digest = kernel.salted('\\x01', 'put in')"
    for what, has, change, expected in (
        ("what was sent", "inputs", "inputs = inputs || '{\"note\": \"changed\"}'", "named"),
        ("its reason", "reason", "reason = 'another reason'", "named"),
        ("where it came from", "source", f"source = '{import_of}'", "named"),
        ("for whom an agent did it", "on_behalf_of", f"on_behalf_of = {another_person}", "named"),
        ("when it was made", "recorded_at", "recorded_at = recorded_at - interval '30 days'", "named"),
        ("which request it belongs to", "correlation_id", "correlation_id = 'x-1'", "named"),
        ("a reason put in, with all that belongs to one", "", own_reason, "named"),
        ("a reason put in by itself", "", "reason = 'put in'", "can't be written"),
    ):
        # the last without a reason: an older one may have lost its own to an erasure
        having = f"{has} is not null order by seq" if has else "reason is null order by seq desc"
        seq = shop.sql(f"select seq from kernel.event where {having} limit 1")
        seen = tampered(shop, int(seq), change) if seq else "no event has one"
        said = "its event is named by its number" if expected == "named" else "the database doesn't take it"
        shop.check(f"an old event changed by hand, {what}: {said}", seen == expected, f"event {seq}: {seen}")
    shop.read("audit verify", what="put back: the chain verifies", test=lambda x: x["ok"] is True)


def a_dollar_moved(shop):
    """An entry and both its balances changed alike: the sums agree, so the check of balances has nothing to find."""
    entry, seq = shop.sql(
        "select l.entry_id, v.seq from kernel.entry_line l join kernel.entry e on e.id = l.entry_id "
        "join kernel.event v on v.id = e.event_id "
        "where l.amount_minor is not null and l.values_variant_id is null and e.phase = 'posted' "
        "group by l.entry_id, v.seq having count(*) = 2 and count(distinct l.account_id) = 2 order by v.seq limit 1"
    ).split("|")

    def shift(cents):
        shop.change(
            "with x as (select l.account_id, l.party_id, l.currency, "
            f"sign(l.amount_minor) * {cents} as d from kernel.entry_line l where l.entry_id = '{entry}') "
            "update kernel.balance k set amount_posted_minor = k.amount_posted_minor + x.d from x where "
            "k.account_id = x.account_id and k.currency = x.currency and k.party_id is not distinct from x.party_id"
        )
        shop.change(
            f"update kernel.entry_line set amount_minor = amount_minor + sign(amount_minor) * {cents} "
            f"where entry_id = '{entry}'"
        )

    shift(100)
    shop.read(
        "audit verify",
        what="S$1.00 changed by hand in an entry and in both balances alike: its event is named by its number",
        test=lambda x: x["ok"] is False and x["at"] == int(seq),
    )
    shop.ledgerd(
        "job", "run", "verify", what="and by the night's check", test=lambda said: outcome(said)["ok"] is False,
    )
    shift(-100)
    shop.read("audit verify", what="put back: it verifies", test=lambda x: x["ok"] is True)
    shop.ledgerd(
        "job", "run", "reconcile", what="and nothing to find", test=lambda said: outcome(said)["count"] == 0,
    )


def what_the_service_may_not(shop, sums):
    shop.section("the service's own database user, and SQL typed as a name")
    for q, n in (
        ("insert into kernel.entry default values", "write an entry"),
        ("update kernel.balance set quantity_posted = 0", "change a balance"),
        ("delete from kernel.event", "delete history"),
        ("truncate kernel.event cascade", "empty history"),
        ("select phone from kernel.party_version limit 1", "read a phone number"),
    ):
        answer, refused = shop.try_sql(f"set role ledger_app; {q}")
        shop.check(f"the service's own database user can't {n}", "denied" in (refused or ""), refused or answer)
    shop.do(
        "party add --code P-SQL --kind person --name \"Robert'); drop table kernel.event;--\" "
        "--roles customer",
        what="SQL typed as a name is only a name",
    )
    shop.read(
        "record get --type party --code P-SQL",
        what="kept as written",
        test=lambda x: "drop table" in x["record"]["name"],
    )


def killed_at_work(shop, sums):
    shop.section("the service killed in the middle of work")
    f = f"{shop.work}/many.tql"
    open(f, "w").write('\n'.join((J.format(100 + i) for i in range(60))) + '\n')
    p = subprocess.Popen(
        [shop.tql, "apply", "-f", f],
        env=shop.environment("owner"),
        stdout=subprocess.PIPE,
        text=True,
    )
    time.sleep(0.35)
    s0 = shop.seq()
    shop.kill()
    out = json.loads(p.communicate()[0] or "{}")
    c = (out.get("result") or (out.get("error") or {}).get("facts") or {}).get("counts", {})
    shop.check(
        f"killed while a file of 60 was being recorded ({c.get('done')} were done)",
        0 < (c.get("done") or 0) < 60,
        c,
    )
    shop.start()
    ended, answer = shop.raw(["apply", "-f", f])
    c2 = answer["result"]["counts"] if ended == 0 else answer
    shop.check(
        "started again, the same file: the rest is done, none twice",
        ended == 0 and c2["done"] + c2["replayed"] == 60,
        c2,
    )
    total = sum((100 + i for i in range(60)))
    sums.book(TILL_B=total, SALES_B=-total)
    shop.read("audit verify", what="and the chain verifies", test=lambda x: x["ok"])
