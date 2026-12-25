"""Real installs for the end-to-end run, made by `scripts/install` as a person makes one: names, ports and folders of
their own, and nothing of an install that was there before."""
import os
import secrets
import shutil
import subprocess
from types import SimpleNamespace

from harness import Shop
from made import Refused, words
from places import BUSINESS, ZONE, answers

ROOM = 20  # GB that must be free before it begins


def output(*command):
    """What a program prints when it ends well, else nothing."""
    done = subprocess.run(command, capture_output=True, text=True)
    return done.stdout.strip() if done.returncode == 0 else ""


def room(path):
    """GB free where `path` is, or where the nearest folder above it is that may be looked at."""
    while True:
        try:
            return shutil.disk_usage(path).free / 1e9
        except OSError:
            path = os.path.dirname(path)


def can_it_begin(repo):
    """Asked before anything is made."""
    missing = [name for name in ("docker", "git", "curl", "openssl") if not shutil.which(name)]
    if missing:
        raise Refused(f"it needs {', '.join(missing)}")
    store = output("docker", "info", "-f", "{{.DockerRootDir}}")
    if not store:
        raise Refused("Docker does not answer")
    for what, path in (("this repository", repo), ("Docker", store)):
        free = room(path)
        if free < ROOM:
            raise Refused(f"{free:.0f} GB are free for {what}, and it needs {ROOM}. Nothing was made")


def browser():
    """Whether the approval page can be tried here: `owner-browser.js` needs these two."""
    return all(shutil.which(name) for name in ("node", "google-chrome"))


class Installs:
    def __init__(self, repo, work, made, name=None):
        self.repo, self.work, self.made = repo, work, made
        self.name = name or "e2e-" + secrets.token_hex(4)
        # the scripts look for an install's folder here, and not among the owner's own
        self.home = f"{work}/installs"
        os.makedirs(self.home, mode=0o700)
        os.environ["LEDGER_HOME"] = self.home
        self.fonts = f"{repo}/crates/ledger-services/tests/fixtures/fonts"
        self.keep_the_image()

    def keep_the_image(self):
        """`scripts/install` gives every image of one version number the same name. Another install of this machine
        may live by the image that has it now: that one is held by a name of ours, and gets its own back."""
        with open(f"{self.repo}/Cargo.toml") as file:
            version = next(line for line in file if line.startswith("version = ")).split('"')[1]
        self.image = f"tensorquay-ledgerd:{version}"
        self.held = f"{self.name}:before"
        before = output("docker", "image", "inspect", "-f", "{{.Id}}", self.image)
        # removed last to first: our image, then the old one gets its name again, then our name for it goes
        if before:
            self.will_be_untagged(self.held)
            words("docker", "tag", before, self.held)
            self.made.will_be("docker", "tag", self.held, self.image)
        self.will_be_untagged(self.image)

    def will_be_untagged(self, name):
        """An image goes with its last name. `-f` is content when there is none of that name."""
        self.made.will_be("docker", "image", "rm", "-f", name)

    def port(self):
        return words(f"{self.repo}/scripts/free-port").strip()

    def not_there_yet(self, name):
        """An install that is there is not ours, whoever made it."""
        for kind, there in (
            ("container", (f"ledger-{name}", f"ledger-{name}-db", f"ledger-{name}-tls")),
            ("volume", (f"ledger-{name}-db", f"ledger-{name}-tls")),
            ("network", (f"ledger-{name}",)),
        ):
            for thing in there:
                if output("docker", kind, "inspect", "-f", "{{.Name}}", thing):
                    raise Refused(f"there is a {kind} {thing} already: it is not this run's, and stays as it is")

    def install(self, repo, name, *how):
        """`scripts/install` of one version, and the shop it made."""
        folder, port = f"{self.home}/{name}", self.port()
        self.not_there_yet(name)
        self.made.will_be(
            "env", f"LEDGER_HOME={self.home}", f"{self.repo}/scripts/install", "--remove", name, "--delete-the-record"
        )
        words(
            f"{repo}/scripts/install", "--name", name, "--port", port, "--bin", f"{self.work}/bin/{name}",
            "--fonts", self.fonts, *how, cwd=repo,
        )
        return self.shop(repo, name, folder, port)

    def shop(self, repo, name, folder, port):
        work = f"{self.work}/{name}"
        os.makedirs(work, mode=0o700, exist_ok=True)
        shop = Shop(
            tql=f"{self.work}/bin/{name}/tql", url=f"http://127.0.0.1:{port}", owner=f"{folder}/owner.credential",
            ledgerd=[f"{repo}/scripts/ledgerd", "--name", name],
            psql=["docker", "exec", f"ledger-{name}-db", "psql", "-U", "postgres", "-d", "ledger", "-Atc"],
            work=work, repo=self.repo,
        )
        shop.install = SimpleNamespace(name=name, folder=folder, port=port, repo=repo, https=None, browser=browser())
        shop.made = self.made

        def start():
            words("docker", "start", f"ledger-{name}")
            answers(shop.url)

        shop.kill, shop.start = lambda: words("docker", "kill", f"ledger-{name}"), start
        shop.another = lambda number: self.make(number, "Orchard Shoes")
        shop.from_backup = self.from_backup
        return shop

    def make(self, number, business=BUSINESS, https=False, repo=None):
        """A fresh install. With `https`, as another machine of the shop would reach it."""
        how, port = ["--business", business, "--time-zone", ZONE], None
        if https:
            port = self.port()
            how += ["--https", "localhost", "--https-port", port]
        shop = self.install(repo or self.repo, f"{self.name}-{number}", *how)
        shop.install.https = https and f"https://localhost:{port}"
        shop.install.how = how
        return shop

    def from_backup(self, dump, page_key, number="back"):
        """An install from a backup: the shop, or None and what was said."""
        try:
            how = ("--from-backup", dump, "--page-key", page_key)
            return self.install(self.repo, f"{self.name}-{number}", *how), ""
        except Refused as problem:
            return None, str(problem)

    def older(self, version):
        """An install of an older version, from a clone of its own, and the way to bring it up to this one."""
        clone = f"{self.repo}/target/{self.name}-old"  # beside the other builds: a build doesn't belong into /tmp
        self.made.will_be("rm", "-rf", clone)
        words("git", "clone", "--quiet", "--shared", "--no-checkout", self.repo, clone)
        try:
            words("git", "-C", clone, "checkout", "--quiet", "--detach", version)
        except Refused:
            raise Refused(f"there is no version {version} in this repository's history") from None
        # today's build will take the name of this one's image: under a name of its own it can still be removed
        self.will_be_untagged(f"{self.name}:old")
        shop = self.make("old", https=True, repo=clone)
        words("docker", "tag", self.image, f"{self.name}:old")

        def bring_up():
            here = shop.install
            words(
                f"{self.repo}/scripts/install", "--name", here.name, "--port", here.port,
                "--bin", f"{self.work}/bin/{here.name}", *here.how, cwd=self.repo,
            )
            here.repo = self.repo
            shop.ledgerd_words = [f"{self.repo}/scripts/ledgerd", "--name", here.name]

        shop.bring_up = bring_up
        return shop
