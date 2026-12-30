#!/usr/bin/env python3
"""Tests of scripts/agent-plugin (M8, task T14c; cases PLG-001 to PLG-012), without an Agent and without Docker.

  scripts/tests/agent_plugin_test.py [NAME ...]

The Agent here is a small server of the test's own. It takes what the Agent's published interface takes (fixtures/agent-api-*.json,
cut from its openapi.json) and refuses the rest, and at a restart it reads its file as its manual says: an entry is taken when it is
new or changed, a deleted one is skipped as long as it stands there. `docker` and `ip` are two small programs that ask the same
server. What only a real Docker shows, the door itself, is in scripts/tests/install_test.sh.
"""
import fcntl
import hashlib
import ipaddress
import json
import os
import re
import runpy
import shutil
import signal
import subprocess
import sys
import tempfile
import threading
import time
import tomllib
import unittest
from concurrent.futures import ThreadPoolExecutor
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlsplit

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
TOKEN = "tqa_pat_" + "Ab3" * 14 + "x"
with open(os.path.join(HERE, "fixtures", "agent-api-18.6.4.json"), encoding="utf-8") as file:
    API = json.load(file)
KINDS = {"object": dict, "array": list, "string": str, "boolean": bool, "null": type(None)}
PROXY = f"""#!{sys.executable} -IS
import http.client, json, os, sys
line = http.client.HTTPConnection("127.0.0.1", int(os.environ["STAND_IN"]))
line.request("POST", "/stand-in", json.dumps([os.path.basename(sys.argv[0]), *sys.argv[1:]]))
code, out, err = json.load(line.getresponse())
sys.stdout.write(out); sys.stderr.write(err); sys.exit(code)
"""


def fault(schema, value, at="body"):
    """What is wrong with a value by its schema, or None: as much of JSON Schema as these routes use."""
    if "$ref" in schema:
        return fault(API["schemas"][schema["$ref"].split("/")[-1]], value, at)
    for several in ("oneOf", "anyOf"):
        if several in schema and all(fault(one, value, at) for one in schema[several]):
            return f"{at} fits none"
    kinds = schema.get("type")
    kinds = [kinds] if isinstance(kinds, str) else kinds or []
    if kinds:
        is_number = isinstance(value, int) and not isinstance(value, bool)
        if not any(is_number if kind in ("integer", "number") else isinstance(value, KINDS[kind]) for kind in kinds):
            return f"{at} is not {kinds}"
    if "enum" in schema and value not in schema["enum"]:
        return f"{at} is none of {schema['enum']}"
    if isinstance(value, str):
        if len(value) > schema.get("maxLength", 1 << 30) or len(value) < schema.get("minLength", 0):
            return f"{at} is too long or too short"
        if "pattern" in schema and not re.search(schema["pattern"], value):
            return f"{at} has not the form"
    if isinstance(value, list):
        return next((said for i, one in enumerate(value) if (said := fault(schema.get("items", {}), one, f"{at}[{i}]"))), None)
    if isinstance(value, dict):
        known = schema.get("properties", {})
        if missing := [name for name in schema.get("required", []) if name not in value]:
            return f"{at} lacks {missing}"
        if schema.get("additionalProperties") is False and (more := [name for name in value if name not in known]):
            return f"{at} has {more} too many"
        return next((said for name, one in value.items() if name in known and (said := fault(known[name], one, f"{at}.{name}"))), None)
    return None


class World:
    """This machine's Docker, its routes, and the Agent."""

    def __init__(self, folder):
        self.toml = os.path.join(folder, "agent", "gateway.toml")
        self.up, self.role, self.restarts, self.asked, self.docked = True, "admin", 0, [], []
        self.refuse_block = self.check_refuses = self.redirect = False
        self.bad_image = None
        self.gone_routes, self.hang = set(), False
        self.connectors, self.seeds, self.buried, self.profiles, self.next = {}, {}, {}, {}, 1
        self.routes = "default via 192.168.1.1 dev eth0\n192.168.1.0/24 dev eth0 scope link\nlocal 127.0.0.0/8 dev lo\n"
        self.networks = {"bridge": self.a_network("172.17.0.0/16")}
        self.containers = {}
        for name in ("main", "two"):
            self.networks[f"ledger-{name}"] = self.a_network("172.18.0.0/16")
            self.containers[f"ledger-{name}"] = self.a_container(f"ledger-{name}", env=[f"LEDGER_PUBLIC_URL=https://{name}.shop.lan:7443"])
            self.containers[f"ledger-{name}-tls"] = self.a_container(f"ledger-{name}-tls", image="sha256:tls")
        gateway = self.a_container("tqa-gateway-1", labels={"com.docker.compose.service": "gateway"})
        gateway["Mounts"] = [{"Source": self.toml, "Destination": "/etc/tqa/gateway.toml"}]
        self.containers["tqa-gateway-1"] = gateway

    def a_network(self, subnet, labels=None, internal=False):
        return {"Labels": labels or {}, "Internal": internal, "IPAM": {"Config": [{"Subnet": subnet}]}}

    def a_container(self, name, env=(), image="sha256:one", labels=None):
        return {"Id": f"id-{name}", "Name": f"/{name}", "Image": image, "Config": {"Env": list(env), "User": "1000:1000", "Labels": labels or {}},
                "Mounts": [], "State": {"Running": True}, "NetworkSettings": {"Networks": {}}}

    def of(self, name):
        return next((one for one in self.containers.values() if name in (one["Id"], one["Name"][1:])), None)

    # --- docker and ip

    def program(self, words):
        if words[0] == "ip":
            return [0, self.routes, ""] if self.routes else [1, "", "no ip"]
        self.docked.append(words[1:])
        said = self.docker(words[1:])
        return said if isinstance(said, list) else [0, said or "", ""]

    def docker(self, words):
        what = " ".join(words[:2])
        flags, plain = {}, []
        alone = {"--internal", "--read-only", "-f", "-a", "-q"}
        rest = iter(words)
        for word in rest:
            if word.startswith("-") and word not in alone:
                flags.setdefault(word, []).append(next(rest))
            elif not word.startswith("-"):
                plain.append(word)
        if what in ("network inspect", "container inspect"):
            found = self.networks.get(words[2]) if words[0] == "network" else self.of(words[2])
            return json.dumps([found]) if found else [1, "", "no such object"]
        if words[0] == "ps":
            return "\n".join(one["Id"] for one in self.containers.values() if "com.docker.compose.service" in one["Config"]["Labels"])
        if what == "network ls":
            return "\n".join(self.networks)
        if what == "network create":
            labels = dict(one.split("=", 1) for one in flags.get("--label", []))
            self.networks[plain[-1]] = self.a_network(flags["--subnet"][0], labels, "--internal" in words)
        elif what == "network connect":
            self.of(plain[-1])["NetworkSettings"]["Networks"][plain[-2]] = {"IPAddress": flags.get("--ip", ["?"])[0]}
        elif what == "network disconnect":
            self.of(plain[-1])["NetworkSettings"]["Networks"].pop(plain[-2], None)
        elif what == "network rm":
            if any(plain[-1] in one["NetworkSettings"]["Networks"] for one in self.containers.values()):
                return [1, "", "network has active endpoints"]
            self.networks.pop(plain[-1], None)
        elif words[0] == "create":
            made = self.a_container(flags["--name"][0], image=plain[-1], labels=dict(one.split("=", 1) for one in flags["--label"]))
            made["State"]["Running"] = False
            made["NetworkSettings"]["Networks"][flags["--network"][0]] = {"IPAddress": flags["--ip"][0]}
            made["words"], made["config"] = words, flags["-v"][0].split(":")[0]
            self.containers[flags["--name"][0]] = made
        elif words[0] == "rm":
            self.containers.pop(plain[-1], None)
        elif words[0] == "rename":
            moved = self.containers.pop(plain[-2])
            moved["Name"] = f"/{plain[-1]}"
            self.containers[plain[-1]] = moved
        elif words[0] == "stop":
            self.of(plain[-1])["State"]["Running"] = False
        elif words[0] == "start":
            self.of(plain[-1])["State"]["Running"] = True
        elif words[0] == "restart":
            self.restart()
        elif words[0] == "logs":
            return [0, "", f"INFO started\nERROR connectors: invalid entry, Authorization: Bearer {TOKEN}\n"]
        elif words[0] == "exec" and "wget" in words:
            door = self.of(words[1])
            inner = words[1].removesuffix("-agent")
            whole = door["State"]["Running"] and door["Image"] != self.bad_image and inner in door["NetworkSettings"]["Networks"]
            return [1, "", "wget: server returned error: HTTP/1.1 401 Unauthorized" if whole else "wget: server returned error: HTTP/1.1 502 Bad Gateway"]
        elif words[0] == "exec" and words[2:4] == ["/tqa-gateway", "check"]:
            if self.check_refuses and "[[connectors]]" in self.file():
                return [1, "", "configuration invalid: connectors.tools"]
        elif words[0] not in ("network", "exec", "info"):
            return [1, "", f"the stand-in has no docker {words[0]}"]
        return ""

    # --- the Agent

    def file(self):
        with open(self.toml, encoding="utf-8") as file:
            return file.read()

    def restart(self):
        self.restarts += 1
        self.up = False
        if self.hang:
            return
        try:
            entries = tomllib.loads(self.file()).get("connectors", [])
        except tomllib.TOMLDecodeError:
            return
        if self.refuse_block and entries:
            return
        names = [one["name"] for one in entries]
        self.buried = {name: seed for name, seed in self.buried.items() if name in names}
        for one in entries:
            seed = hashlib.sha256(json.dumps(one, sort_keys=True).encode()).hexdigest()
            if seed in (self.seeds.get(one["name"]), self.buried.get(one["name"])):
                continue
            self.buried.pop(one["name"], None)
            self.seeds[one["name"]] = seed
            version = self.connectors.get(one["name"], {}).get("version", 0) + 1
            self.connectors[one["name"]] = {**one, "key_missing": False, "version": version, "seed": "current", "last_set_by": "seed", "updated_at": "2026-12-28T00:00:00Z"}
        self.up = True

    def answer(self, method, target, headers, body):
        at = urlsplit(target)
        if self.redirect:
            return 302, {}
        if headers.get("Authorization") != f"Bearer {TOKEN}":
            return 401, self.error("unauthorized")
        if at.path == "/readyz":
            return 200, {"ready": True, "runs_active": 2}
        route, given = next(((name, found.groupdict()) for name in API["paths"]
                             if (found := re.fullmatch(re.sub(r"\{(\w+)\}", r"(?P<\1>[^/]+)", name), at.path))), (None, {}))
        if route is None or method.lower() not in API["paths"][route] or route in self.gone_routes:
            return 404, self.error("not_found")
        if route == "/api/v1/auth/me":
            return 200, {"id": "u1", "email": "owner@shop.example", "role": self.role}
        if self.role != "admin" and "/admin/" in route:
            return 403, self.error("forbidden")
        schema = API["paths"][route][method.lower()]["body"]
        if schema and (wrong := fault(schema, body)):
            return 400, self.error("invalid_request", wrong)
        store = self.connectors if "connectors" in route else self.profiles
        if method == "GET":
            return 200, {"items": list(store.values()), "generation": 1}
        if method == "POST":
            made = {"skills": "all", **body, "id": f"p{self.next}", "version": 1, "updated_at": "2026-12-28T00:00:00Z", "usable": True}
            self.next += 1
            store[made["id"]] = made
            return 201, made
        key = given.get("name") or given.get("id")
        there = store.get(key)
        version = body.get("version") if body else int(parse_qs(at.query).get("version", ["0"])[0])
        if not there or there["version"] != version:
            return (404, self.error("not_found")) if not there else (409, self.error("conflict"))
        if method == "DELETE":
            del store[key]
            if key in self.seeds:
                self.buried[key] = self.seeds.pop(key)
            return 204, None
        store[key] = {**{k: there[k] for k in ("id", "shared", "updated_at", "usable") if k in there}, **body, "version": version + 1}
        return 200, store[key]

    def error(self, code, said=""):
        return {"error": {"code": code, "message": said, "retryable": False}}


class Case(unittest.TestCase):
    def setUp(self):
        self.folder = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, self.folder)
        for name in ("agent", "bin", "ledgers/main", "ledgers/two"):
            os.makedirs(os.path.join(self.folder, name))
        self.first = '# the shop\'s own words\n[server]\nlisten = "0.0.0.0:8080"\n\n[[mcp.servers]]\nname = "files"\n'
        self.world = World(self.folder)
        self.write(self.first)
        os.chmod(self.world.toml, 0o640)
        # an install's removal looks at this user's timers too: never the real ones
        for name in ("docker", "ip", "crontab", "systemctl"):
            path = os.path.join(self.folder, "bin", name)
            with open(path, "w", encoding="utf-8") as file:
                file.write(PROXY if name in ("docker", "ip") else "#!/bin/sh\nexit 1\n")
            os.chmod(path, 0o755)
        self.token = os.path.join(self.folder, "token")
        with open(os.open(self.token, os.O_WRONLY | os.O_CREAT, 0o600), "w", encoding="utf-8") as file:
            file.write(TOKEN + "\n")
        self.serve()
        self.addCleanup(self.server.server_close)
        self.addCleanup(self.server.shutdown)
        self.said = ""

    def serve(self):
        world = self.world

        class Handler(BaseHTTPRequestHandler):
            def handle_one(self):
                size = int(self.headers.get("Content-Length") or 0)
                body = json.loads(self.rfile.read(size)) if size else None
                if self.path == "/stand-in":
                    return self.reply(200, world.program(body))
                if not world.up:
                    self.close_connection = True
                    return None
                world.asked.append((self.command, self.path, body))
                return self.reply(*world.answer(self.command, self.path, self.headers, body))

            do_GET = do_POST = do_PUT = do_DELETE = handle_one

            def reply(self, status, said):
                text = json.dumps(said).encode() if said is not None else b""
                self.send_response(status)
                if status == 302:
                    self.send_header("Location", "http://127.0.0.1:1/elsewhere")
                self.send_header("Content-Length", str(len(text)))
                self.end_headers()
                self.wfile.write(text)

            def log_message(self, *_):
                pass

        self.server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        threading.Thread(target=self.server.serve_forever, daemon=True).start()
        self.address = f"http://127.0.0.1:{self.server.server_port}"

    def write(self, text):
        with open(self.world.toml, "w", encoding="utf-8") as file:
            file.write(text)

    def start(self, *words, name="main", token=True, agent=True, wait="3"):
        given = [os.path.join(ROOT, "scripts", "agent-plugin"), "--name", name, *words]
        if token:
            given += ["--token-file", self.token]
        if agent:
            given += ["--agent", self.address, "--agent-dir", os.path.join(self.folder, "agent")]
        env = {"PATH": f"{self.folder}/bin:{os.environ['PATH']}", "HOME": self.folder, "LEDGER_HOME": f"{self.folder}/ledgers",
               "STAND_IN": str(self.server.server_port), "AGENT_PLUGIN_WAIT": wait, "http_proxy": "http://127.0.0.1:1"}
        return subprocess.Popen(given, env=env, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)

    def run_it(self, *words, code=0, **more):
        done = self.start(*words, **more)
        said, _ = done.communicate(timeout=60)
        self.said += said
        self.assertEqual(done.returncode, code, said)
        return said

    def note(self, name="main"):
        with open(f"{self.folder}/ledgers/{name}/agent-plugin.json", encoding="utf-8") as file:
            return json.load(file)

    def writes(self):
        return [one for one in self.world.asked if one[0] != "GET"]

    def changes(self):
        """What docker was asked that changes anything."""
        looks = {"inspect", "ls", "check"}
        return [one for one in self.world.docked if one[0] not in ("ps", "logs") and not looks & set(one[1:4])]

    def as_it_was(self):
        self.assertEqual(self.world.file(), self.first)
        self.assertEqual([one for one in self.world.networks if "agent" in one], [])
        self.assertNotIn("ledger-main-agent", self.world.containers)
        self.assertEqual(self.world.containers["tqa-gateway-1"]["NetworkSettings"]["Networks"], {})
        self.assertEqual(self.world.profiles, {})
        self.assertFalse(os.path.exists(f"{self.folder}/ledgers/main/agent-plugin.json"))
        self.assertTrue(self.world.up)

    def tearDown(self):
        # whatever happened, the token is in no word, no file and no argument
        self.assertNotIn(TOKEN, self.said)
        self.assertNotIn(TOKEN, json.dumps(self.world.docked))
        for folder, _, files in os.walk(self.folder):
            for name in files:
                path = os.path.join(folder, name)
                if path != self.token:
                    with open(path, encoding="utf-8") as file:
                        self.assertNotIn(TOKEN, file.read(), path)

    # PLG-001
    def test_the_first_run_sets_everything_up(self):
        said = self.run_it("--restart")
        network = self.world.networks["ledger-main-agent"]
        self.assertTrue(network["Internal"])
        door = self.world.containers["ledger-main-agent"]
        self.assertEqual(set(door["NetworkSettings"]["Networks"]), {"ledger-main-agent", "ledger-main"})
        for word in ("--read-only", "ALL", "no-new-privileges", "unless-stopped", "never"):
            self.assertIn(word, door["words"])
        self.assertNotIn("-p", door["words"])
        self.assertEqual(set(self.world.containers["tqa-gateway-1"]["NetworkSettings"]["Networks"]), {"ledger-main-agent"})
        made = self.world.connectors["ledger"]
        where = door["NetworkSettings"]["Networks"]["ledger-main-agent"]["IPAddress"]
        self.assertEqual(made["url"], f"http://{where}:7461/mcp/compact")
        self.assertEqual(made["auth"], {"scheme": "bearer", "required": True})
        self.assertNotIn("secret_ref", made)
        self.assertEqual(made["tools"], {"allow": ["ledger_commands", "ledger_describe", "ledger_run"]})
        self.assertIs(made["enabled_by_default"], False)
        (profile,) = self.world.profiles.values()
        self.assertTrue(profile["shared"])
        self.assertEqual(profile["connectors"], ["ledger"])
        self.assertTrue(profile["instructions"].startswith("# TensorQuay Ledger"))
        self.assertIn("https://main.shop.lan:7443/connect", said)
        self.assertIn("delete the token", said)
        self.assertIn("2 tasks work on a step now", said)
        self.assertEqual(self.world.restarts, 1)
        self.assertTrue(self.world.file().startswith(self.first), "the shop's own lines stay")
        self.assertEqual(os.stat(self.world.toml).st_mode & 0o777, 0o640)

    # PLG-002
    def test_a_second_run_writes_nothing(self):
        self.run_it("--restart")
        text, asked, docked = self.world.file(), len(self.writes()), len(self.changes())
        self.assertIn("nothing to change", self.run_it())
        self.assertEqual((self.world.file(), len(self.writes()), len(self.changes()), self.world.restarts), (text, asked, docked, 1))

    # PLG-003
    def test_without_the_word_nothing_is_written(self):
        said = self.run_it(code=1)
        self.assertIn("Answers in progress are lost", said)
        self.assertIn("--restart", said)
        self.assertEqual((self.writes(), self.changes(), self.world.restarts), ([], [], 0))
        self.as_it_was()

    # PLG-004
    def test_a_gateway_that_does_not_come_back_gets_its_file_back(self):
        self.world.refuse_block = True
        said = self.run_it("--restart", code=1)
        self.assertIn("did not come back", said)
        self.assertIn("its log: ERROR connectors", said)
        self.assertIn("its gateway answers again", said)
        self.assertEqual(self.world.restarts, 2)
        self.as_it_was()
        (copy,) = [one for one in os.listdir(f"{self.folder}/agent") if ".before-ledger-" in one]
        self.assertIn(copy, said)
        with open(f"{self.folder}/agent/{copy}", encoding="utf-8") as file:
            self.assertEqual(file.read(), self.first)

    def test_what_the_agents_own_check_refuses_restarts_nothing(self):
        self.world.check_refuses = True
        self.assertIn("own check refuses", self.run_it("--restart", code=1))
        self.assertEqual(self.world.restarts, 0)
        self.as_it_was()

    def test_a_run_that_is_stopped_puts_the_file_back(self):
        self.world.hang = True
        run = self.start("--restart", wait="20")
        until = time.monotonic() + 20
        while not self.world.restarts and time.monotonic() < until:
            time.sleep(0.05)
        self.world.hang = False
        run.send_signal(signal.SIGTERM)
        said, _ = run.communicate(timeout=60)
        self.said += said
        self.assertEqual(run.returncode, 1, said)
        self.as_it_was()

    def test_a_gateway_that_stays_away_is_said(self):
        self.world.hang = True
        self.assertIn("does not answer yet", self.run_it("--restart", code=1, wait="1"))
        self.assertEqual(self.world.file(), self.first)

    # PLG-005
    def test_a_range_in_use_is_left_alone(self):
        self.world.routes += "10.200.0.0/14 via 192.168.1.9 dev eth0\n"
        self.world.networks["other"] = self.world.a_network("10.87.0.0/16")
        self.run_it("--restart")
        taken = ipaddress.ip_network(self.world.networks["ledger-main-agent"]["IPAM"]["Config"][0]["Subnet"])
        for used in ("10.200.0.0/14", "10.87.0.0/16", "192.168.1.0/24", "172.17.0.0/16"):
            self.assertFalse(taken.overlaps(ipaddress.ip_network(used)), taken)
        self.assertEqual(self.note()["subnet"], str(taken))

    def test_a_range_can_be_named(self):
        self.assertIn("in use", self.run_it("--restart", "--subnet", "192.168.1.8/29", code=1))
        self.run_it("--restart", "--subnet", "8.8.8.0/29", code=64)
        self.as_it_was()
        self.run_it("--restart", "--subnet", "10.44.0.0/28")
        self.assertIn("http://10.44.0.2:7461/", self.world.connectors["ledger"]["url"])

    def test_routes_nobody_can_read_ask_for_a_range(self):
        self.world.routes = ""
        self.assertIn("--subnet", self.run_it("--restart", code=1))
        self.as_it_was()

    # PLG-006
    def test_a_token_that_is_refused_changes_nothing(self):
        for role, token, words in (("member", TOKEN, "administrator"), ("admin", TOKEN[:-1] + "y", "refused the token"), ("admin", "hunter2", "not a personal API token")):
            self.world.role = role
            with open(self.token, "w", encoding="utf-8") as file:
                file.write(token)
            said = self.run_it("--restart", code=1)
            self.assertIn(words, said)
            self.assertNotIn(token, said)
        self.assertEqual({one[1] for one in self.world.asked}, {"/api/v1/auth/me"}, "nothing else is asked")
        self.world.role = "admin"
        self.as_it_was()

    def test_a_token_others_can_read_is_not_used(self):
        os.chmod(self.token, 0o644)
        self.assertIn("others can read", self.run_it("--restart", code=1))
        self.assertEqual(self.world.asked, [])

    def test_the_token_goes_to_one_address_only(self):
        self.world.redirect = True
        self.assertIn("sends elsewhere", self.run_it("--restart", code=1))
        self.assertEqual(len(self.world.asked), 1)
        clear = ["--restart", "--agent-dir", f"{self.folder}/agent", "--agent", "http://agent.shop.lan"]
        self.assertIn("travel in clear", self.run_it(*clear, agent=False, code=64))

    # PLG-007
    def test_an_older_agent_is_left_alone(self):
        for route in ("/api/v1/admin/connectors", "/api/v1/profiles"):
            self.world.gone_routes = {route}
            self.assertIn(f"has no {route}", self.run_it("--restart", code=1))
            self.as_it_was()

    def test_a_connector_of_somebody_else_is_left_alone(self):
        self.world.connectors["ledger"] = {"name": "ledger", "url": "https://books.example.com/mcp", "version": 4}
        self.assertIn("did not make", self.run_it("--restart", code=1))
        self.as_it_was()
        self.run_it("--restart", "--connector", "shop_ledger")
        self.assertEqual(self.world.connectors["ledger"]["version"], 4)
        self.assertEqual([one["connectors"] for one in self.world.profiles.values()], [["shop_ledger"]])

    def test_a_tool_server_of_the_same_name_is_seen(self):
        self.first = self.first.replace('"files"', '"ledger"')
        self.write(self.first)
        self.assertIn("did not make", self.run_it("--restart", code=1))
        self.as_it_was()

    def test_a_ledger_without_https_is_stopped_first(self):
        self.world.containers["ledger-main"]["Config"]["Env"] = []
        self.assertIn("/connect", self.run_it("--restart", code=1))
        self.assertEqual(self.world.asked, [])
        self.as_it_was()

    # PLG-008
    def test_an_upgrade_puts_right_what_is_out_of_date(self):
        self.run_it("--restart")
        (profile,) = self.world.profiles.values()
        old = "# TensorQuay Ledger\n\nAn earlier skill."
        profile.update(instructions=old, model_route="local", version=7)
        note = {**self.note(), "instructions": hashlib.sha256(old.encode()).hexdigest()}
        with open(f"{self.folder}/ledgers/main/agent-plugin.json", "w", encoding="utf-8") as file:
            json.dump(note, file)
        # both containers made anew by their own upgrades
        self.world.containers["ledger-main-tls"]["Image"] = "sha256:newer"
        self.world.containers["tqa-gateway-1"]["NetworkSettings"]["Networks"] = {}
        said = self.run_it("--check", code=1)
        for words in ("the profile has the skill of an earlier Ledger", "the door is out of date", "the gateway is not on the Ledger's network"):
            self.assertIn(words, said)
        said = self.run_it()
        (profile,) = self.world.profiles.values()
        self.assertTrue(profile["instructions"].startswith("# TensorQuay Ledger\n\nThe Ledger is"))
        self.assertEqual(profile["model_route"], "local", "what the administrator chose stays")
        self.assertEqual(self.world.containers["ledger-main-agent"]["Image"], "sha256:newer")
        self.assertEqual(self.world.restarts, 1, "none of it needs a restart")
        self.assertIn("in order", self.run_it("--check"))

    def test_a_new_door_that_does_not_open_leaves_the_old_one(self):
        self.run_it("--restart")
        with open(f"{self.folder}/ledgers/main/agent-door.Caddyfile", "r+", encoding="utf-8") as file:
            config = file.read() + "# of an earlier version\n"
            file.write("# of an earlier version\n")
        self.world.containers["ledger-main-tls"]["Image"] = self.world.bad_image = "sha256:newer"
        said = self.run_it(code=1, wait="1")
        self.assertIn("does not answer through its door", said)
        self.assertIn("The door of before is back", said)
        door = self.world.containers["ledger-main-agent"]
        self.assertEqual((door["Image"], door["State"]["Running"]), ("sha256:tls", True))
        self.assertNotIn("ledger-main-agent-before", self.world.containers)
        with open(f"{self.folder}/ledgers/main/agent-door.Caddyfile", encoding="utf-8") as file:
            self.assertEqual(file.read(), config)
        # and a run that was cut off between the two: the next one goes on from the old door
        self.world.docker(["rename", "ledger-main-agent", "ledger-main-agent-before"])
        self.world.bad_image = None
        self.run_it()
        self.assertEqual(self.world.containers["ledger-main-agent"]["Image"], "sha256:newer")
        self.assertNotIn("ledger-main-agent-before", self.world.containers)

    # PLG-009
    def test_what_was_changed_by_hand_is_named_and_left(self):
        self.run_it("--restart")
        (profile,) = self.world.profiles.values()
        profile.update(instructions="Our own words.", version=2)
        self.assertIn("the profile ledger-bookkeeper was changed by hand", self.run_it(code=1))
        self.assertEqual(profile["instructions"], "Our own words.")
        self.run_it("--overwrite")
        (profile,) = self.world.profiles.values()
        self.assertTrue(profile["instructions"].startswith("# TensorQuay Ledger"))

    def test_a_shared_key_on_it_is_said_and_taken_off(self):
        self.run_it("--restart")
        self.world.connectors["ledger"].update(secret_ref="secrets/ledger", version=2)
        self.assertIn("has a shared key", self.run_it("--check", code=1))
        self.assertIn("has a shared key", self.run_it(code=1))
        self.assertEqual(self.world.restarts, 1)
        self.run_it("--overwrite", "--restart")
        self.assertNotIn("secret_ref", self.world.connectors["ledger"])

    def test_a_block_changed_by_hand_is_named_and_left(self):
        self.run_it("--restart")
        text = self.world.file().replace("call_timeout_seconds = 60", "call_timeout_seconds = 90")
        self.write(text)
        self.assertIn("was changed by hand", self.run_it(code=1))
        self.assertEqual(self.world.file(), text)
        self.run_it("--overwrite", "--restart")
        self.assertIn("call_timeout_seconds = 60", self.world.file())
        self.assertEqual(self.world.connectors["ledger"]["call_timeout_seconds"], 60)

    def test_a_connector_deleted_by_hand_comes_back_only_when_asked(self):
        self.run_it("--restart")
        self.world.buried["ledger"] = self.world.seeds.pop("ledger")
        del self.world.connectors["ledger"]
        self.assertIn("was deleted by hand", self.run_it(code=1))
        self.assertEqual(self.world.restarts, 1)
        self.run_it("--overwrite", "--restart")
        self.assertIn("ledger", self.world.connectors)
        self.assertIn("in order", self.run_it("--check"))

    # PLG-010
    def test_check_writes_nothing(self):
        self.assertIn("not set up", self.run_it("--check", code=1))
        self.run_it("--restart")
        asked, docked, text, note = len(self.writes()), len(self.changes()), self.world.file(), self.note()
        self.assertIn("in order", self.run_it("--check"))
        self.world.containers["tqa-gateway-1"]["NetworkSettings"]["Networks"] = {}
        self.world.containers["ledger-main-agent"]["State"]["Running"] = False
        said = self.run_it("--check", token=False, agent=False, code=1)
        self.assertIn("the gateway is not on the Ledger's network", said)
        self.assertIn("the door does not run", said)
        self.assertIn("the Agent itself was not asked", said)
        self.assertEqual((len(self.writes()), len(self.changes()), self.world.file(), self.note()), (asked, docked, text, note))

    def test_check_tells_parted_from_unknown_and_from_changed(self):
        self.run_it("--restart")
        look = lambda code: self.run_it("--check", token=False, agent=False, code=code)
        look(0)
        text = self.world.file()
        # it works, though not as it was made: a time limit of their own, the skill's text, a door of an earlier version
        self.write(text.replace("call_timeout_seconds = 60", "call_timeout_seconds = 90"))
        self.assertIn("was changed by hand", look(3))
        self.write(text)
        self.world.containers["ledger-main-tls"]["Image"] = "sha256:newer"
        self.assertIn("the door is out of date", look(3))
        # it doesn't: whatever of the way is broken
        self.world.containers["ledger-main-agent"]["State"]["Running"] = False
        self.assertIn("the door does not run", look(1))
        self.world.containers["ledger-main-agent"]["State"]["Running"] = True
        self.world.containers["ledger-main-tls"]["Image"] = "sha256:tls"
        for broken in (text.replace("enabled = true", "enabled = false", 1), text.replace(":7461/", ":7462/"), self.first):
            self.write(broken)
            look(1)
        self.write(text)
        gateway = self.world.containers.pop("tqa-gateway-1")
        self.assertIn("no gateway", look(1))
        self.world.containers["tqa-gateway-1"] = gateway
        # nobody can tell
        ledger = self.world.containers.pop("ledger-main")
        self.assertIn("does not run", look(2))
        self.world.containers["ledger-main"] = ledger
        # a set-up that runs keeps nobody from looking
        with open(os.path.join(self.folder, "held"), "w", encoding="utf-8") as _:
            held = os.open(f"{self.folder}/ledgers/main", os.O_RDONLY)
            self.addCleanup(os.close, held)
            fcntl.flock(held, fcntl.LOCK_EX)
            look(0)
            self.assertIn("runs already", self.run_it("--restart", code=1))

    # PLG-011
    def test_remove_works_beside_a_ledger_that_is_gone(self):
        self.run_it("--restart")
        for name in ("ledger-main", "ledger-main-tls", "ledger-main-agent"):
            del self.world.containers[name]
        self.run_it("--remove", "--restart")
        self.as_it_was()
        self.assertEqual(self.world.connectors, {})

    def test_an_install_is_not_removed_before_its_agent_is(self):
        self.run_it("--restart")
        env = {"PATH": f"{self.folder}/bin:{os.environ['PATH']}", "HOME": self.folder, "LEDGER_HOME": f"{self.folder}/ledgers", "STAND_IN": str(self.server.server_port)}

        def removes(*words):
            self.world.docked.clear()
            done = subprocess.run([os.path.join(ROOT, "scripts", "install"), "--remove", "main", "--delete-the-record", *words],
                                  env=env, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=60)
            return done.returncode, done.stdout + done.stderr, [one for one in self.world.docked if one[0] != "info"]

        code, said, asked = removes()
        self.assertEqual((code, asked), (1, []), said)
        self.assertIn("scripts/agent-plugin --name main --remove", said)
        self.assertTrue(self.note())
        code, said, asked = removes("--leave-the-agent")
        self.assertEqual(code, 0, said)
        self.assertTrue(asked)
        self.assertFalse(os.path.exists(f"{self.folder}/ledgers/main"))

    def test_remove_takes_its_own_and_nothing_else(self):
        self.world.profiles["mine"] = {"id": "mine", "name": "reader", "shared": True, "version": 1, "instructions": "Read."}
        self.world.connectors["tracker"] = {"name": "tracker", "url": "https://t.example.com", "version": 1}
        self.run_it("--restart")
        self.assertIn("nothing was changed", self.run_it("--remove", code=1))
        self.assertIn("ledger", self.world.connectors)
        self.assertIn("tql credential revoke", self.run_it("--remove", "--restart"))
        self.assertEqual((list(self.world.connectors), list(self.world.profiles)), (["tracker"], ["mine"]))
        self.world.profiles.clear()
        self.as_it_was()
        self.assertIn("nothing to remove", self.run_it("--remove"))
        # and set up again: what was deleted there is not skipped
        self.run_it("--restart")
        self.assertIn("ledger", self.world.connectors)

    # PLG-012
    def test_two_ledgers_in_one_agent(self):
        self.run_it("--restart")
        self.run_it("--restart", name="two")
        self.assertEqual(sorted(self.world.connectors), ["ledger", "ledger_two"])
        self.assertEqual(len({one["url"] for one in self.world.connectors.values()}), 2)
        self.assertIn("nothing to change", self.run_it())
        self.run_it("--remove", "--restart")
        self.assertEqual(sorted(self.world.connectors), ["ledger_two"])
        self.assertIn("in order", self.run_it("--check", name="two"))

    def test_the_skill_fits_and_begins_with_the_connectors_tools(self):
        self.run_it("--restart")
        (profile,) = self.world.profiles.values()
        text = profile["instructions"]
        self.assertLessEqual(len(text.encode()), 16 * 1024)
        self.assertNotIn("\nname: tensorquay-ledger", text)
        self.assertLess(text.index("`ledger_run`"), text.index("`LEDGER_URL`"))

    def test_a_log_without_its_keys_and_with_its_paths(self):
        clean = runpy.run_path(os.path.join(ROOT, "scripts", "agent-plugin"), run_name="read")["clean"]
        path = "/etc/tqa/connectors/ledger/certificates/authority"
        for key in ("Zm9v/YmFyYmF6/cXV4cXV1eGNvcmdlZ3JhdWx0", "/Zm9vYmFyYmF6cXV4cXV1eGNv/cmdlZ3JhdWx0", "a" * 32):
            said = clean(f"ERROR {key} at {path}: not found")
            self.assertEqual(said, f"ERROR ... at {path}: not found")
        self.assertEqual(clean("Bearer /a/b/c/d"), "Bearer ...")


def serve(folder):
    """The Agent alone, for scripts/tests/agent_door_test.sh, where Docker is the real one: it reads its file again whenever that changed."""
    case = Case("test_check_writes_nothing")
    case.world, case.folder = World(folder), folder
    case.world.toml = os.path.join(folder, "gateway.toml")
    known, answer = [None], case.world.answer

    def answer_anew(*asked):
        if known[0] != case.world.file():
            known[0] = case.world.file()
            case.world.restart()
        return answer(*asked)

    case.world.answer = answer_anew
    case.serve()
    with open(os.open(os.path.join(folder, "token"), os.O_WRONLY | os.O_CREAT, 0o600), "w", encoding="utf-8") as file:
        file.write(TOKEN)
    print(case.address, flush=True)
    signal.pause()


def main():
    if sys.argv[1:2] == ["--serve"]:
        return serve(sys.argv[2])
    names = [one for one in unittest.TestLoader().getTestCaseNames(Case) if not sys.argv[1:] or one in sys.argv[1:]]

    def run(name):
        result = unittest.TestResult()
        Case(name).run(result)
        return name, "".join(said for _, said in result.failures + result.errors)

    failed = 0
    with ThreadPoolExecutor(4) as pool:
        for name, said in pool.map(run, names):
            failed += bool(said)
            print(f"FAIL {name}" if said else f"ok   {name}", flush=True)
            if said:
                print("     " + said.strip().replace("\n", "\n     "))
    print(f"agent plugin: {len(names) - failed} passed, {failed} failed")
    return 1 if failed or not names else 0


if __name__ == "__main__":
    sys.exit(main())
