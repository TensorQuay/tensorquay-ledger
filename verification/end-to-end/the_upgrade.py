"""A shop that began on an older version: today's is installed over it, and its old backup comes back on today's."""
import json
import os
import subprocess

from harness import outcome

# Every balance of the business in one figure: a cent or a pair elsewhere, and it is another.
BALANCES = """
select md5(string_agg(x, '|' order by x)) from (
  select a.code || coalesce(v.sku, '') || coalesce(b.quantity_posted::text, '-') ||
         coalesce(b.amount_posted_minor::text, '-') || coalesce(b.currency, '') || coalesce(b.party_id::text, '') as x
    from kernel.balance b join kernel.account a on a.id = b.account_id
    left join kernel.item_variant v on v.id = b.variant_id) t"""


def the_record(shop, upto):
    """What must not change: the events up to `upto`, their hashes, and every balance."""
    return (
        shop.sql(f"select count(*) from kernel.event where seq <= {upto}"),
        shop.sql(f"select md5(string_agg(hash::text, '|' order by seq)) from kernel.event where seq <= {upto}"),
        shop.sql(BALANCES),
    )


def whole(shop, whose):
    shop.read("audit verify", what=f"the chain of {whose} verifies", test=lambda x: x["ok"] is True)
    shop.ledgerd(
        "job", "run", "reconcile",
        what=f"its balances are what its entries add up to: {whose}",
        test=lambda said: outcome(said)["count"] == 0,
    )


def from_an_older_version(shop, sums):
    shop.section("an older version's shop, brought up to this one")
    install = shop.install
    upto = shop.seq()
    before = the_record(shop, upto)
    dump = f"{shop.work}/old.dump"
    done = subprocess.run(
        [f"{install.repo}/scripts/backup", "--name", install.name, dump], cwd=install.repo,
        capture_output=True, text=True,
    )
    shop.check("the older version makes a backup", done.returncode == 0, (done.stdout + done.stderr)[-500:])
    shop.bring_up()
    after = the_record(shop, upto)
    shop.check(
        f"its {upto} events, their hashes and every balance are as they were",
        before == after and int(before[0]) > 20,
        (before, after),
    )
    whole(shop, "the shop brought up")
    pack = f"{shop.packs}/reference/ref-stock-country-1.0.toml"
    shop.ledgerd("pack", "install", pack, what="a pack of today goes into it")
    shop.do(
        "journal post --kind money --line account=TILL,amount_minor=100,currency=SGD "
        "--line account=FLOAT,amount_minor=-100,currency=SGD",
        what="and work goes on in it",
    )

    shop.section("the older version's backup, on this one")
    back, said = shop.from_backup(dump, f"{install.folder}/secrets/page", "oldback")
    shop.check("it comes back in one command, elsewhere", back, said)
    if back:
        there = the_record(back, upto)
        back.check("with the same events, hashes and balances", there == before, (before, there))
        whole(back, "the shop that came back")
        shop.joined_by(back)
    os.remove(dump)
