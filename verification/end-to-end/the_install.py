"""What only a real install has: https, the approval page in a browser, PDFs, a backup restored."""
import json
import os
import subprocess
import time
import urllib.error
import urllib.request

from harness import outcome
from installs import output
from the_upgrade import BALANCES

ON_A_PHONE = "on a phone 360 px wide the page shows both of them whole, nothing beyond its edge"
ITS_KEYS = "and the connect page the owner's two keys, one of them resting, each with its button"


def over_https(shop, sums):
    shop.section("over https, as another machine of the shop would")
    install = shop.install
    plain, shop.url = shop.url, install.https
    shop.extra["SSL_CERT_FILE"] = f"{install.folder}/tls-root.crt"
    shop.read("status get", what="tql over https", test=lambda x: x["business"]["name"] == "Bugis Shoes")
    shop.do("note add --party C-DAN --body 'by https'", what="a command over https")
    shop.extra.pop("SSL_CERT_FILE")
    ended, answer = shop.raw(["status", "get"])
    shop.check("a machine that doesn't trust the certificate gets nothing", ended != 0, answer)
    shop.url = plain
    older = subprocess.run(
        ["openssl", "s_client", "-connect", install.https.split("//")[1], "-tls1_2"],
        input="",
        capture_output=True,
        text=True,
    )
    shop.check(
        "an older TLS is refused",
        "Cipher is (NONE)" in older.stdout and "CONNECTED" in older.stdout,
        older.stdout[-200:] + older.stderr[-200:],
    )
    ports = [
        line
        for container in (f"ledger-{install.name}", f"ledger-{install.name}-tls")
        for line in output("docker", "port", container).split("\n")
        if line
    ]
    shop.check(
        "nothing listens beyond this machine", len(ports) == 2 and all("-> 127.0.0.1:" in port for port in ports), ports
    )


def the_approval_page(shop, sums):
    shop.section("the approval page, in a real browser with an authenticator's codes")
    install = shop.install
    folder = f"{shop.work}/browser"
    os.makedirs(folder, mode=0o700, exist_ok=True)
    shop.do(
        "rule set --code page.big --applies-to group:journal --effect approval --fact amount_minor "
        "--currency SGD --over 100000 --roles back-office-agent",
        what="a rule: an agent's journal over S$1,000 waits",
    )
    held = shop.do(
        "journal post --kind money --unit SHOP-BUGIS "
        "--line account=TILL-B,amount_minor=123400,currency=SGD "
        "--line account=SALES-B,amount_minor=-123400,currency=SGD",
        who="mgr-agent",
        code=3,
        what="the agent's S$1,234.00 waits, with a link",
    )
    request = held["facts"]["request"]
    shop.check("the link leads to the page over https", install.https in json.dumps(held), json.dumps(held)[:300])
    others = on_a_small_phone(shop)
    if install.browser:
        spare = a_key_that_rests(shop)
        in_the_browser(shop, folder, request, others)
        ended, answer = shop.raw(["credential", "revoke", "--credential", spare, "--key", f"spare-gone-{shop.tag}"])
        if ended:
            shop.broke("the owner's spare key is taken away again", answer)
    else:
        # the owner decides it all the same, so that the books at the end are the same
        ended, answer = shop.raw(["approval", "approve", "--request", request, "--key", f"no-browser-{shop.tag}"])
        if ended:
            raise RuntimeError(f"the owner can't approve {request}: {answer}")
    shop.read(
        f"approval get --request {request}",
        what="it is recorded: asked by the agent, for the manager, decided by the owner",
        test=lambda x: all(word in json.dumps(x) for word in ("committed", "mgr-agent", "owner")),
    )
    sums.book(TILL_B=123400, SALES_B=-123400)
    for other in others:
        shop.do(
            f"approval reject --request {other} --reason 'Only looked at'",
            what="one that was only looked at is refused",
        )
    if not install.browser:
        why = "no browser here"
        shop.not_run("the owner enrols, signs in, reads the request and presses Approve", why)
        shop.not_run("the page says the money as a person does: S$1,234.00, not only the number of cents", why)
        shop.not_run(ON_A_PHONE, why)
        shop.not_run(ITS_KEYS, why)
        shop.not_run("the enrolment link works once only", why)
        shop.not_run("who is enrolled is listed: the owner", why)
        return
    again = opened(shop, install)
    shop.check("the enrolment link works once only", again in (403, 404, 410), again)
    shop.read(
        "signin list",
        what="who is enrolled is listed: the owner",
        test=lambda x: [row["actor"] for row in x["rows"]] == ["owner"],
    )


def on_a_small_phone(shop):
    """Two requests with much in them: a sale of two lines, one with a discount, and an item with a pack's fields."""
    shop.do(
        "rule set --code page.item --applies-to command:item.add --effect approval --condition 'true' "
        "--roles back-office-agent",
        what="a rule: an agent's new item waits",
    )
    day = shop.day(-1)
    asked = (
        (
            "sale record --location LOC-BUGIS --line sku=SHOE-38-BLK,quantity=1,unit_price=59.00,tax_code=SR "
            "--line sku=SHOE-39-BLK,quantity=1,unit_price=59.00,tax_code=SR,discount=5.00 "
            f"--payment method=cash,amount=113.00 --effective-at {day}T10:00:00+08:00",
            "its sale of two lines, of yesterday, waits",
        ),
        (
            "item add --code BOOT --name 'A boot with a long name for a narrow screen' --kind good "
            "--variant sku=BOOT-38-BLACK-LEATHER,attributes=size:38;colour:black "
            "--variant sku=BOOT-39-BLACK-LEATHER,attributes=size:39 "
            "--category footwear --season core",
            "its new item with the fields of a pack waits",
        ),
    )
    held = [shop.do(line, who="mgr-agent", code=3, what=what) for line, what in asked]
    return [one["facts"]["request"] for one in held if "request" in one.get("facts", {})]


def a_key_that_rests(shop):
    """A second key of the owner's, after thirty addresses that aren't there; its id. The first one goes on."""
    ended, answer = shop.raw(
        ["credential", "issue", "--actor", "owner", "--label", "the spare till", "--key", f"spare-{shop.tag}"]
    )
    if ended:
        raise RuntimeError(f"no second key for the owner: {answer.get('error')}")
    issued = answer["result"]
    for number in range(30):
        asked = urllib.request.Request(
            f"{shop.url}/nothing-here-{number}", headers={"Authorization": "Bearer " + issued["credential"]}
        )
        try:
            urllib.request.urlopen(asked, timeout=10).close()
        except urllib.error.HTTPError:
            pass  # not there, as it should be
    # the owner is told a moment later, by an event: it mustn't fall into a command that counts its own
    for _ in range(50):
        if "tried 30 different" in json.dumps(shop.read("task list")):
            break
        time.sleep(0.2)
    else:
        shop.broke("the owner is told of a key that guesses", "no task within ten seconds")
    return issued.get("id") or issued.get("credential_id") or issued.get("prefix")


def opened(shop, install):
    """The status the enrolment link gives. It lets its holder in, so it is no word of a command: `ps` would show it."""
    with open(f"{install.folder}/owner-enrol.url") as file:
        link = file.read().strip()
    try:
        # by the service itself: the proxy before it takes no part in this
        with urllib.request.urlopen(link.replace(install.https, shop.url), timeout=10) as page:
            return page.status
    except urllib.error.HTTPError as refused:
        return refused.code


def in_the_browser(shop, folder, request, others):
    """The owner's part, by a browser that trusts this install's certificate and no other."""
    install = shop.install
    certificate = output(
        "docker", "exec", f"ledger-{install.name}-tls", "cat", "/data/caddy/certificates/local/localhost/localhost.crt"
    )
    with open(f"{folder}/leaf.crt", "w") as file:
        file.write(certificate + "\n")
    its_key = output(
        "bash", "-c",
        'openssl x509 -in "$1" -pubkey -noout | openssl pkey -pubin -outform der '
        "| openssl dgst -sha256 -binary | base64",
        "its-key", f"{folder}/leaf.crt",
    )
    done = subprocess.run(
        [
            "node", f"{shop.repo}/verification/M7/hand-check/owner-browser.js", folder,
            f"{install.folder}/owner-enrol.url", install.https, request, its_key, *others, "/connect",
        ],
        capture_output=True,
        text=True,
        timeout=240,
    )
    shop.check(
        "the owner enrols, signs in, reads the request and presses Approve",
        done.returncode == 0,
        (done.stdout + done.stderr)[-700:],
    )
    whole = "".join(line for line in done.stdout.splitlines() if line.startswith("the request says: "))
    shop.check(
        "the page says the money as a person does: S$1,234.00, not only the number of cents",
        "\\nS$1,234.00" in whole and "-S$1,234.00" in whole,
        whole[:600] or done.stdout[-500:],
    )
    pages = [json.loads(line.split(": ", 1)[1]) for line in done.stdout.splitlines() if line.startswith("at 360 px: ")]
    shop.check(
        ON_A_PHONE,
        len(pages) == 2
        and all(page["screen"] == page["page"] == 360 and not page["too_wide"] for page in pages)
        and "113.00" in pages[0]["text"]
        and "BOOT-39-BLACK-LEATHER" in pages[1]["text"],
        pages or done.stdout[-500:],
    )
    begins = "/connect at 360 px: "
    keys = [json.loads(line[len(begins):]) for line in done.stdout.splitlines() if line.startswith(begins)]
    shop.check(
        ITS_KEYS,
        len(keys) == 1
        and keys[0]["screen"] == keys[0]["page"] == 360
        and not keys[0]["too_wide"]
        and keys[0]["text"].count("Take back") == 2
        and "the spare till" in keys[0]["text"]
        and keys[0]["text"].count("resting until") == 1,
        keys or done.stdout[-500:],
    )


def pages_to_print(shop, sums):
    shop.section("pages a person can print")
    for number, what in (
        ("J-000001", "a journal's voucher"),
        ("I-000001", "the tax invoice"),
        ("S-000001", "a sale's voucher"),
    ):
        drawn = []
        for time in (1, 2):
            path = f"{shop.work}/{number}-{time}.pdf"
            ended, answer = shop.raw(["document", "render", number, "--file", path])
            if ended == 0 and os.path.exists(path):
                with open(path, "rb") as file:
                    drawn.append(file.read())
        shop.check(
            f"{what} as a PDF, the same bytes twice",
            len(drawn) == 2 and drawn[0][:4] == b"%PDF" and drawn[0] == drawn[1],
            (ended, answer),
        )


def backup_and_restore(shop, sums):
    shop.section("a backup, and the record whole on a new server")
    dump = f"{shop.work}/e2e.dump"
    server = f"{shop.install.name}-restored"

    def script(*command):
        done = subprocess.run(command, cwd=shop.repo, capture_output=True, text=True, timeout=300)
        return done.returncode, (done.stdout + done.stderr)[-500:]

    def restore(name):
        shop.made.will_be(f"{shop.repo}/scripts/restore", "--remove", name)
        return script("scripts/restore", dump, name)

    ended, said = script("scripts/backup", "--name", shop.install.name, dump)
    shop.check("the backup is made, with its checksum", ended == 0 and os.path.exists(dump + ".sha256"), said)
    ended, said = restore(server)
    shop.check("and restored into a new, empty server", ended == 0, said)
    for statement, what in (
        (BALANCES, "every balance is the same"),
        ("select count(*), max(seq) from kernel.event", "every event is there"),
        ("select count(*) from kernel.entry", "and every entry"),
    ):
        here = shop.sql(statement)
        there = output("docker", "exec", server, "psql", "-U", "postgres", "-d", "ledger", "-Atc", statement)
        shop.check(what, here == there and here, (here, there))
    for job in ("verify", "reconcile"):
        ended, said = script(
            "bash", "-c", 'set -a; . "$1"; set +a; exec target/release/ledgerd job run "$2"', "a-job",
            f".dev/{server}.env", job,
        )
        shop.check(f"the restored record passes the job {job}", ended == 0 and clean(job, said), said)
    with open(dump, "r+b") as file:
        file.seek(5000)
        was = file.read(4)
        file.seek(5000)
        file.write(bytes(255 - byte for byte in was))
    ended, said = restore(f"{server}-bad")
    shop.check("a damaged backup is refused", ended != 0 and "SHA-256" in said, said)


def clean(job, said):
    """The job ends well when it has looked; whether what it saw is clean is in its answer."""
    found = outcome(said)
    return found.get("ok") is True if job == "verify" else found.get("count") == 0
