"""The tools of the end-to-end run: `tql` as a person has it, every command proved three ways, and sums of its own."""
import datetime
import json
import os
import re
import shlex
import subprocess
import time
import urllib.error
import urllib.request
from decimal import Decimal, ROUND_HALF_UP


def fresh(path):
    """The path of a file to be written: `tql` never writes over one that is there."""
    if os.path.exists(path):
        os.remove(path)
    return path


def outcome(said):
    """What a job says it found: the last line of its words. It ends well when it has looked, whatever it saw."""
    return json.loads(said.strip().splitlines()[-1])["outcome"]


class Shop:
    """One business and the way to it. What it is told to do goes through `tql`, by the credential of who
    asks; what it holds is read straight from its database, so that no answer is believed only because the
    service gave it."""

    def __init__(self, *, tql, url, owner, ledgerd, psql, work, repo, operator=None):
        # `ledgerd` and `psql` are the words that start them; `owner` is the file with the owner's credential.
        # `operator` is the whole environment `ledgerd` is started with, None for this program's own. The database's
        # passwords are in it: they never stand among the words, where `ps` shows them to everybody on the machine.
        self.operator = operator
        self.tql, self.url, self.owner, self.ledgerd_words, self.psql_words = tql, url, owner, ledgerd, psql
        self.work, self.repo, self.packs = work, repo, f"{repo}/packs"
        self.credentials = {}  # of everybody but the owner, by their code
        self.extra = {}  # more variables for `tql`
        self.steps = []  # every check: where, its words, whether it holds, what was seen when it doesn't
        self.left_out = []  # the words of checks that can't be made here
        self.trouble = []  # what went wrong outside a check: it fails the run, and is no check
        self.used = {}  # every command and read that was used, with its exit codes
        self.asked = []  # every question the owner asked, for `nothing_personal_is_shown`
        self.also = set()  # commands seen in another business's events
        self.count = 0
        self.where = ""
        self.today = datetime.datetime.now(datetime.timezone(datetime.timedelta(hours=8))).date()
        self.tag = time.strftime("%H%M%S")  # keys of this run are not those of another

    def day(self, ahead):
        """A day before or after today, as it is written."""
        return str(self.today + datetime.timedelta(days=ahead))

    # ---------------------------------------------------------------- what is said

    def section(self, title):
        self.where = title
        print(f"\n=== {title}", flush=True)

    def check(self, words, holds, seen=""):
        """One check: it holds, or what was seen instead is printed."""
        seen = "" if holds else str(seen)[:600]
        self.steps.append((self.where, words, bool(holds), seen))
        print(f"  ok    {words}" if holds else f"  FAIL  {words}\n          saw: {seen}", flush=True)
        return holds

    def joined_by(self, other):
        """What was checked and used in another shop counts here."""
        self.steps += other.steps
        self.trouble += other.trouble
        self.left_out += other.left_out
        for name, codes in other.used.items():
            self.used.setdefault(name, set()).update(codes)

    def broke(self, words, seen):
        """Something the run leans on didn't work. No check: the number of checks doesn't hang on it."""
        self.trouble.append(words)
        print(f"  BROKE {words}\n          saw: {str(seen)[-700:]}", flush=True)

    def not_run(self, words, why):
        """A check that can't be made here: said, and never counted as one that holds."""
        self.left_out.append(words)
        print(f"  --    {words}: not run, {why}", flush=True)

    # ---------------------------------------------------------------- tql

    def environment(self, who, credential=None):
        """What `tql` is told by its environment: where the service is, and by whose credential."""
        env = {"PATH": os.environ["PATH"], "HOME": os.environ["HOME"], "LEDGER_URL": self.url, **self.extra}
        if credential is not None:
            env["LEDGER_CREDENTIAL"] = credential
        elif who == "owner":
            env["LEDGER_CREDENTIAL_FILE"] = self.owner
        elif who != "nobody-at-all":
            env["LEDGER_CREDENTIAL"] = self.credentials[who]
        return env

    def raw(self, words, who="owner", cred=None):
        """`tql` with these words: its exit code and its answer."""
        done = subprocess.run(
            [self.tql, *words], env=self.environment(who, cred), capture_output=True, text=True, timeout=120
        )
        try:
            answer = json.loads(done.stdout)
        except ValueError:
            answer = {"ok": False, "error": {"code": "not-json", "message": (done.stdout + done.stderr)[:400]}}
        name = re.match(r"([a-z]+\.[a-z_]+)-", answer.get("correlation_id") or "")
        if name:
            self.used.setdefault(name.group(1), set()).add(done.returncode)
        return done.returncode, answer

    def split(self, line):
        return shlex.split(line)

    def read(self, line, who="owner", code=0, what=None, test=None):
        """A question. With `what` it is a check: it ends as it should, and its answer passes the test. Without, it is
        asked for what it says, and must end as it should."""
        if who == "owner" and code == 0:
            self.asked.append(line)
        ended, answer = self.raw(self.split(line), who)
        said = answer.get("result") if ended == 0 else answer.get("error")
        if what is None:
            assert test is None, f"a test without words: {line}"
            if ended != code:
                self.broke(line, f"exit {ended}: {said}")
            return said
        holds, seen = ended == code, json.dumps(said)
        if holds and test:
            try:
                holds = bool(test(said))
            except Exception as problem:
                holds, seen = False, f"{type(problem).__name__}: {problem}; {seen[:400]}"
        self.check(what, holds, f"exit {ended}: {seen}")
        return said

    def do(
        self, line, who="owner", code=0, what=None, test=None, rule=None, dry=True, again=True, events=1, key=None
    ):
        """A command, proved three ways. Its dry run changes nothing and ends as the command will. The command
        writes `events` events: none when it is refused, one when it is held for an approval; None asks
        nothing of the number. The same key again changes nothing and gives the first answer."""
        self.count += 1
        key = key or f"e2e-{self.tag}-{self.count}"
        words = self.split(line)
        problems = []
        before = self.seq()
        if dry:
            ended, answer = self.raw([*words, "--key", key, "--dry-run"], who)
            if ended != code:
                problems.append(f"dry run: exit {ended} {json.dumps(answer.get('error') or '')[:300]}")
            if self.seq() != before:
                problems.append(f"the dry run wrote {self.seq() - before} event(s)")

        ended, answer = self.raw([*words, "--key", key], who)
        after = self.seq()
        said = answer.get("result") if ended == 0 else answer.get("error") or {}
        if ended != code:
            problems.append(f"exit {ended}, not {code}: {json.dumps(said)[:420]}")
        expected = {0: events, 3: 1}.get(code, 0)
        if ended == code and expected is not None and after - before != expected:
            problems.append(f"{after - before} event(s), not {expected}")
        if rule and (said.get("rule") or {}).get("id") != rule:
            problems.append(f"rule {(said.get('rule') or {}).get('id')}, not {rule}")

        if again and ended == code == 0:
            twice, second = self.raw([*words, "--key", key], who)
            if twice != 0 or self.seq() != after:
                error = json.dumps(second.get("error") or "")[:200]
                problems.append(f"sent again: exit {twice}, {self.seq() - after} event(s) more, {error}")
        if test and ended == code:
            try:
                if not test(said):
                    problems.append(f"answer: {json.dumps(said)[:420]}")
            except Exception as problem:
                problems.append(f"{type(problem).__name__}: {problem}; answer: {json.dumps(said)[:360]}")
        self.check(what or line[:150], not problems, "; ".join(problems))
        said = said if isinstance(said, dict) else {"value": said}
        said["_warnings"], said["_key"] = answer.get("warnings"), key
        return said

    def person(self, code, kind="person", for_=None, role=None, units=None):
        """Somebody new, a person or an agent for one: added, given a role, and given a key."""
        whose = f" --for {for_}" if for_ else ""
        self.do(f"actor add --code {code} --kind {kind}{whose}", what=f"{code} added ({kind})")
        if role:
            at = f" --units {units}" if units else ""
            self.do(
                f"role grant --actor {code} --role {role}{at}",
                what=f"{code} is given {role}" + (f" at {units}" if units else ""),
            )
        issued = self.do(
            f"credential issue --actor {code}",
            what=f"{code} is given a key",
            dry=False,
            test=lambda x: x["credential"],
        )
        self.credentials[code] = issued.pop("credential")

    def guesses(self, credential):
        """Thirty addresses that aren't there, asked by one key: whether the owner is given one more task about it. The
        task is an event a moment later, and mustn't fall into a command that counts its own."""

        def tasks():
            return json.dumps(self.raw(["task", "list"])[1]).count("tried 30 different")

        before = tasks()
        for number in range(30):
            asked = urllib.request.Request(
                f"{self.url}/nothing-here-{number}", headers={"Authorization": "Bearer " + credential}
            )
            try:
                urllib.request.urlopen(asked, timeout=10).close()
            except urllib.error.HTTPError:
                pass  # not there, as it should be
        for _ in range(50):
            if tasks() > before:
                return True
            time.sleep(0.2)
        return False

    def registry(self):
        """Every command and read of the service, as it describes them itself."""
        signed = {"Authorization": f"Bearer {self.owners_key()}"}
        question = urllib.request.Request(f"{self.url}/v1/commands", headers=signed)
        with urllib.request.urlopen(question, timeout=30) as answer:
            described = json.loads(answer.read())
        return described.get("result", described)

    def owners_key(self):
        with open(self.owner) as file:
            return file.read().strip()

    # ---------------------------------------------------------------- the machine the service runs on

    def ledgerd(self, *words, code=0, what=None, test=None, checked=True):
        """`ledgerd`, as who runs the service calls it: a job, a pack. What it said; or, unchecked, whether it
        ended well. The service runs the same jobs by itself: while it does, a call of ours does nothing, says so and
        ends well. It is asked again then, for a minute; one that never came to run doesn't hold."""
        for _ in range(60):
            done = subprocess.run(
                [*self.ledgerd_words, *words], env=self.operator, capture_output=True, text=True, timeout=300
            )
            said = done.stdout + done.stderr
            busy = words[:2] == ("job", "run") and '"status":"busy"' in said
            if not busy:
                break
            time.sleep(1)
        holds = done.returncode == code and not busy
        if holds and test:
            try:
                holds = bool(test(said))
            except Exception as problem:
                holds, said = False, f"{problem}: {said}"
        if not checked:
            return holds
        self.check(what or "ledgerd " + " ".join(words), holds, f"exit {done.returncode}: {said[-500:]}")
        return said

    def sql(self, statement):
        """The database's own answer, as text; as its administrator, past the service. What the database refuses is an
        error here and never an answer: a check that looks for the absence of a word would hold on it."""
        answer, refused = self.try_sql(statement)
        if refused is not None:
            raise RuntimeError(f"the database refuses: {statement[:200]}\n{refused}")
        return answer

    def try_sql(self, statement):
        """For a statement that may be refused: the answer and None, or None and the database's words."""
        done = subprocess.run([*self.psql_words, statement], capture_output=True, text=True, timeout=60)
        if done.returncode != 0:
            return None, done.stderr.strip()[:300] or "no words"
        return done.stdout.strip(), None

    def try_change(self, statement):
        """A change of the record behind Ledger's back, by somebody with the administrator's password, every guard
        of the database that can be switched off switched off. None when it is made; the database's words when it can't
        even be written. One that meets no row has changed nothing, and nothing can be said of it."""
        answer, refused = self.try_sql(f"set session_replication_role = replica; {statement}")
        if refused is None and not re.search(r"^(UPDATE|DELETE) [1-9]|^INSERT 0 [1-9]", answer, re.M):
            raise RuntimeError(f"nothing was changed ({answer}): {statement[:200]}")
        return refused

    def change(self, statement):
        """The same of one that must be made."""
        refused = self.try_change(statement)
        if refused is not None:
            raise RuntimeError(f"the database refuses: {statement[:200]}\n{refused}")

    def rows(self, statement):
        return [row for row in self.sql(statement).split("\n") if row]

    def events(self):
        """All of them, the jobs' own too."""
        return int(self.sql("select count(*) from kernel.event"))

    def seq(self):
        """How many events people and agents have made. The jobs of the service make theirs at any moment."""
        return int(
            self.sql(
                "select count(*) from kernel.event e join foundation.actor a on a.id = e.actor_id where a.code <> 'job'"
            )
        )


class AnswerKey:
    """What every shelf and every account must hold, worked out here, by hand and nowhere in Ledger.

    Nothing in it may be read from the service, or the run would compare Ledger with itself. A sale of one
    pair at S$59.00 with 9 % GST in the price: the tax is 5900 x 9 / 109 = 487 cents, so CASH goes up by 5900,
    SALES down by 5413 and GST-OUTPUT down by 487 (what is earned or owed is below zero). The pair cost
    S$26.00: COGS up by 2600, INVENTORY down by 2600; and one pair moves from the shop's shelf to the
    customers. Each of those is one line where the sale is made."""

    def __init__(self):
        self.stock, self.money = {}, {}

    def move(self, shelf, sku, units):
        self.stock[(shelf, sku)] = self.stock.get((shelf, sku), 0) + units

    def book(self, **accounts):
        """Cents, by account: what goes in goes out. An account's `-` is written `_`."""
        assert sum(accounts.values()) == 0, accounts
        for account, cents in accounts.items():
            account = account.replace("_", "-")
            self.money[account] = self.money.get(account, 0) + cents

    def sold(self, shelf, sku, price, cost, paid="CASH"):
        """One pair sold over the counter: the price goes into the till, part of it is tax and the rest a sale;
        its cost leaves the stock's value; the pair goes from the shelf to the customers. Cents, all of them
        given by who writes the sale."""
        tax = self.gst(price)
        self.book(**{paid: price, "SALES": -(price - tax), "GST_OUTPUT": -tax})
        self.book(COGS=cost, INVENTORY=-cost)
        self.move(shelf, sku, -1)
        self.move("BND-CUSTOMERS", sku, 1)

    @staticmethod
    def gst(cents, rate=9):
        """The tax inside a price, rounded half up."""
        return int((Decimal(cents) * rate / (100 + rate)).quantize(Decimal(1), ROUND_HALF_UP))
