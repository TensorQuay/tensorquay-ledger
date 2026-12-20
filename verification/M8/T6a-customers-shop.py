"""Exercise a fresh local shop using ledgerd and tql. Run from the repository root."""

import datetime
import json
import os
from pathlib import Path
import subprocess
import tempfile
import uuid


def settings():
    values = {}
    for line in Path(".dev/db.env").read_text().splitlines():
        key, _, value = line.partition("=")
        if key.startswith("LEDGER_DB_"):
            values[key.removeprefix("LEDGER_DB_")] = value
    if values["HOST"] not in {"127.0.0.1", "localhost", "::1"}:
        raise ValueError("This exercise uses a local test server only")
    return values


def exercise(url, credential, directory):
    env = {"LEDGER_URL": url, "LEDGER_CREDENTIAL_FILE": str(credential)}

    def tql(*args, code=0):
        result = subprocess.run(
            ["target/debug/tql", *args], env=env, text=True, capture_output=True, timeout=30
        )
        answer = json.loads(result.stdout)
        assert result.returncode == code, (args[:2], answer.get("error"))
        return answer["error" if code else "result"]

    today = datetime.datetime.now(datetime.timezone.utc).date()
    tql("customer", "add", "--code", "C1", "--kind", "person", "--name", "Example customer")
    record = ["consent", "record", "--party", "C1", "--channel", "sms", "--source", "shop"]
    assert tql(*record, "--status", "given", "--evidence", "paper slip")["now"] == "given"
    plan = tql(
        "contact", "plan", "--party", "C1", "--channel", "sms", "--reason", "marketing",
        "--due-on", str(today), "--change-reason", "shop follow up",
    )
    assert plan["status"] == "planned"
    assert tql(*record, "--status", "withdrawn")["now"] == "withdrawn"
    assert tql("contact", "done", "--contact", plan["contact"])["status"] == "stopped"
    assert tql("customer", "get", "--party", "C1")["consent"]["sms"]["status"] == "withdrawn"
    print("A withdrawal stopped planned SMS marketing")

    path = directory / "example.csv"
    path.write_text("code,kind,name,marketing email,SMS opt-in\nC2,person,Second customer,given,given\n")
    batch = tql("import", "upload", str(path), "--kind", "customers")["batch"]
    tql("import", "map", "--batch", batch, "--proposed")
    preview = tql("import", "preview", "--batch", batch)
    assert len(preview["warnings"]) == 2 and preview["counts"] == {"would_be_done": 1}
    assert tql("import", "apply", "--batch", batch)["counts"] == {"applied": 1}
    book = tql("customer", "get", "--party", "C2")["consent"]
    assert all(book[channel]["status"] == "unknown" for channel in ("email", "sms"))
    print("CSV preview warned twice and both consent values became unknown")

    def registry(age, code, due=today, party="C2", channel="voice"):
        checked = today - datetime.timedelta(days=age)
        return tql(
            "contact", "plan", "--party", party, "--channel", channel, "--reason", "marketing",
            "--registry-checked-on", str(checked), "--due-on", str(due), code=code,
        )

    setting = ["--code", "customers.registry_valid_days"]
    assert tql("setting", "get", *setting)["value"] is None
    assert registry(10, 2)["rule"]["id"] == "contact.registry-off"
    tql("setting", "set", *setting, "--value", "21")
    assert tql("setting", "get", *setting)["value"] == "21"
    action = registry(10, 0)
    assert action["status"] == "planned"
    assert tql("contact", "done", "--contact", action["contact"])["status"] == "done"
    assert registry(22, 2)["rule"]["id"] == "contact.registry-expired"
    print("An unset lifetime refused planning. With 21 days set, 10 passed and 22 failed")

    tomorrow = today + datetime.timedelta(days=1)
    future = tql(*record, "--status", "given", "--at", f"{tomorrow}T00:00:00Z",
                 "--evidence", "future form", code=2)
    assert future["rule"]["id"] == "consent.at-future"
    withdrawn = registry(0, 2, party="C1", channel="sms")
    assert withdrawn["rule"]["id"] == "contact.needs-consent" and "withdrawn" in withdrawn["message"]
    print("Neither a future grant nor a fresh registry check overrode the withdrawal")

    late = registry(0, 2, due=today + datetime.timedelta(days=21))
    assert late["rule"]["id"] == "contact.registry-expired"
    assert str(today + datetime.timedelta(days=20)) in late["message"]
    made = registry(10, 0)
    close = tql("task", "close", "--task", made["task"], "--note", "finish", code=2)
    assert close["rule"]["id"] == "contact.task-owned" and made["contact"] in close["message"]
    tql("setting", "set", *setting, "--value", "10")
    stop = tql("contact", "done", "--contact", made["contact"])
    assert stop["status"] == "stopped"
    assert tql("task", "close", "--task", stop["task"], "--note", "read")["status"] == "closed"
    print("Expiry stopped the contact. Only the follow-up flag could be closed directly")
    assert tql("audit", "verify")["ok"]
    print("audit.verify passed")


def check_events(owner):
    query = """select c.channel, c.status, t.status, e.command, t.closed_event_id = e.id as same_event
from mod_customers.contact c
join control.task t on t.business_id = c.business_id and t.id = c.task_id
join kernel.event e on e.business_id = c.business_id and e.id = c.closed_event_id
order by c.channel, c.status"""
    result = subprocess.check_output(
        ["psql", "-XAtw", "-v", "ON_ERROR_STOP=1", "-c", query], env=owner, text=True
    )
    print(query, result, sep="\n")
    assert result.splitlines() == [
        "sms|stopped|closed|contact.done|t",
        "voice|done|closed|contact.done|t",
        "voice|stopped|closed|contact.done|t",
    ]


def main():
    if not __debug__:
        raise RuntimeError("Run with Python assertions enabled")
    db = settings()
    name = "customers_test_" + uuid.uuid4().hex

    def pg(role):
        return dict(os.environ, PGHOST=db["HOST"], PGPORT=db["PORT"], PGDATABASE=name,
                    PGUSER=db[role + "_USER"], PGPASSWORD=db[role + "_PASSWORD"])

    def service(role):
        keys = ("HOST", "PORT", role + "_USER", role + "_PASSWORD")
        return dict({"LEDGER_DB_" + key: db[key] for key in keys}, LEDGER_DB_NAME=name)

    subprocess.run(["createdb", "-w", "-O", db["OWNER_USER"], name], env=pg("ADMIN"), check=True)
    try:
        with tempfile.TemporaryDirectory(dir=".dev") as folder:
            directory = Path(folder).resolve()
            credential = directory / "owner"
            for args in [
                ["migrate"],
                ["init", "--business", "Example Shop", "--time-zone", "UTC", "--credential-file", credential],
                ["pack", "install", "packs/domain/customers-1.0.toml"],
            ]:
                subprocess.run(["target/debug/ledgerd", *args], env=service("OWNER"),
                               stdout=subprocess.DEVNULL, check=True)
            print("Migrated and initialised the shop and installed the customers pack")
            app = dict(service("APP"), LEDGER_LISTEN="127.0.0.1:0", LEDGER_STOP_WITH_STDIN="1")
            with subprocess.Popen(["target/debug/ledgerd", "serve"], env=app, stdin=subprocess.PIPE,
                                  stdout=subprocess.PIPE, text=True) as server:
                try:
                    address = server.stdout.readline().strip().removeprefix("listening on ")
                    assert address.startswith("127.0.0.1:")
                    exercise("http://" + address, credential, directory)
                    check_events(pg("OWNER"))
                finally:
                    server.stdin.close()
                    try:
                        server.wait(timeout=15)
                    except subprocess.TimeoutExpired:
                        server.kill()
                        raise
    finally:
        subprocess.run(["dropdb", "-w", name], env=pg("ADMIN"), check=True)
        print("Removed the temporary database")


if __name__ == "__main__":
    main()
