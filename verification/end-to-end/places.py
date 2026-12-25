"""Practice shops for the end-to-end run: databases of the development server, services of the debug build."""
import os
import secrets
import signal
import subprocess
import time
import urllib.request

from harness import Shop
from made import Refused, words

BUSINESS, ZONE = "Bugis Shoes", "Asia/Singapore"


def answers(url, seconds=30):
    """Waits until a service answers."""
    until = time.monotonic() + seconds
    while time.monotonic() < until:
        try:
            with urllib.request.urlopen(url + "/v1/health", timeout=2):
                return
        except OSError:
            time.sleep(0.2)
    raise Refused(f"the service at {url} does not answer")


class PracticeShops:
    """Shops of the debug build on the development database: no install, no image, up in seconds. Each has a
    database and a process of its own, and both go at the end. A service ends by itself when this program
    does, however it ends: it reads the end of its standard input."""

    def __init__(self, repo, work, made, programs=None):
        self.repo, self.work, self.made = repo, work, made
        programs = programs or f"{repo}/target/debug"
        self.tag = "e2e_" + secrets.token_hex(4)
        self.services = []
        self.programs = {name: os.path.abspath(f"{programs}/{name}") for name in ("ledgerd", "tql")}
        missing = [path for path in self.programs.values() if not os.path.exists(path)]
        if missing:
            raise Refused(f"{', '.join(missing)}: build it first (cargo build -p ledgerd -p tql)")
        self.settings = self.development_database()
        name = '[ -f .dev/local.env ] && . .dev/local.env; echo "${LEDGER_DEV_DB_NAME:-ledger-dev-db}"'
        self.container = words("bash", "-c", name, cwd=repo).strip()

    def development_database(self):
        try:
            with open(f"{self.repo}/.dev/db.env") as file:
                lines = [line.strip() for line in file if "=" in line and not line.startswith("#")]
        except FileNotFoundError:
            raise Refused("there is no development database: scripts/dev-db up") from None
        return dict(line.split("=", 1) for line in lines)

    def psql(self, database):
        return ["docker", "exec", self.container, "psql", "-U", "postgres", "-d", database, "-Atc"]

    def make(self, number, business=BUSINESS):
        """A shop of its own: a new database, brought up to date, a business in it, and a service."""
        database = f"{self.tag}_{number}"
        folder = f"{self.work}/{number}"
        os.makedirs(folder, mode=0o700)
        port = words(f"{self.repo}/scripts/free-port").strip()
        page = f"{folder}/page"
        with open(page, "w") as file:
            file.write(secrets.token_hex(32))
        environment = {
            "PATH": os.environ["PATH"],
            **self.settings,
            "LEDGER_DB_NAME": database,
            "LEDGER_LISTEN": f"127.0.0.1:{port}",
            "LEDGER_STOP_WITH_STDIN": "1",
            "LEDGER_PAGE_KEY_FILE": page,
            "LEDGER_PUBLIC_URL": "https://localhost:7443",
            "LEDGER_FONTS_DIR": f"{self.repo}/crates/ledger-services/tests/fixtures/fonts",
        }
        service = Service(self.programs["ledgerd"], environment, f"http://127.0.0.1:{port}", f"{folder}/service.log")
        self.services.append(service)
        self.made.will_be(*self.psql("postgres"), f"drop database if exists {database} with (force)")
        words(*self.psql("postgres"), f"create database {database} owner {self.settings['LEDGER_DB_OWNER_USER']}")
        owner = f"{folder}/owner.credential"
        words(self.programs["ledgerd"], "migrate", env=environment)
        words(
            self.programs["ledgerd"], "init", "--business", business, "--time-zone", ZONE, "--credential-file", owner,
            env=environment,
        )
        service.start()
        shop = Shop(
            tql=self.programs["tql"], url=service.url, owner=owner, ledgerd=[self.programs["ledgerd"]],
            operator=environment, psql=self.psql(database), work=folder, repo=self.repo,
        )
        shop.install, shop.made = None, self.made
        shop.kill, shop.start = service.kill, service.start
        shop.another = lambda number: self.make(number)
        return shop

    def stop(self):
        for service in reversed(self.services):
            service.stop()
        self.services = []


class Service:
    """One `ledgerd serve` of ours."""

    def __init__(self, program, environment, url, log):
        self.program, self.environment, self.url, self.log, self.process = program, environment, url, log, None

    def start(self):
        with open(self.log, "a") as log:
            self.process = subprocess.Popen(
                [self.program, "serve"], env=self.environment, stdin=subprocess.PIPE, stdout=log, stderr=log
            )
        answers(self.url)

    def kill(self):
        """At once, as a power cut would."""
        self.process.send_signal(signal.SIGKILL)
        self.process.wait()

    def stop(self):
        if self.process and self.process.poll() is None:
            self.process.stdin.close()
            try:
                self.process.wait(timeout=20)
            except subprocess.TimeoutExpired:
                self.kill()
