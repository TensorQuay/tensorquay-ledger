#!/usr/bin/env bash
# The approval page in a real browser, 360 px wide (milestone M8): an install of its own, a journal of S$1,234.00 for yesterday
# that an agent asks for and a rule of the shop holds, the owner signing in with an app's code. It says the money as money and the time by the
# shop's clock, is no wider than the screen, and the owner approves on it.
#   verification/M8/fix-e2e-3-page.sh [<picture.png>]
# Needs Docker, the Rust toolchain and Chrome (CHROME names another one). Under a name, ports and folders of its own, taken down
# at the end.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
picture="${1:-}"; name="page$$"; port="$(scripts/free-port)"; work="$(mktemp -d)"
export LEDGER_HOME="$work/installs"
bin="$work/bin"; folder="$LEDGER_HOME/$name"
cleanup() { scripts/install --remove "$name" --delete-the-record >/dev/null 2>&1; rm -rf "$work"; }
trap cleanup EXIT
scripts/install --business "Page Shoes" --time-zone Asia/Singapore --name "$name" --port "$port" --bin "$bin" \
  --https localhost --https-port "$(scripts/free-port)" --fonts "$root/crates/ledger-services/tests/fixtures/fonts" > "$work/install.out" 2>&1 \
  || { echo "FAIL the install: $(tail -2 "$work/install.out")"; exit 1; }
as_owner() { ( set -a; . "$folder/tql.env"; set +a; "$bin/tql" "$@" ); }
must() { as_owner "$@" > "$work/said" 2>&1 || { echo "FAIL tql $1 $2: $(tail -1 "$work/said")"; exit 1; }; }
must account add --code CASH --name "Cash in the till at Bugis Junction" --kind money --currency SGD --key a1
must account add --code SALES --name "Sales" --kind money --currency SGD --allow-negative true --key a2
must actor add --code mei --kind person --key a6
must role grant --actor mei --role manager --units ROOT --key a7
must actor add --code helper --kind agent --for mei --key a3
must role grant --actor helper --role back-office-agent --units ROOT --key a4
must rule set --code large --applies-to group:journal --effect approval --fact amount_minor --currency SGD --over 100000 --roles back-office-agent --key a8
as_owner credential issue --actor helper --key a5 --output json | python3 -c "import json,sys; print(json.load(sys.stdin)['result']['credential'])" > "$work/helper.key"
yesterday="$(TZ=Asia/Singapore date -d yesterday +%F)"
python3 -I - "$port" "$work/helper.key" "$yesterday" > "$work/request" <<'PY' || { echo "FAIL the agent's request"; exit 1; }
import json, sys, urllib.error, urllib.request
port, key, day = sys.argv[1:4]
body = {"inputs": {"kind": "money", "effective_at": day + "T10:00:00+08:00", "lines": [
    {"account": "CASH", "amount_minor": 123400, "currency": "SGD"}, {"account": "SALES", "amount_minor": -123400, "currency": "SGD"}]}}
ask = urllib.request.Request(f"http://127.0.0.1:{port}/v1/commands/journal.post", json.dumps(body).encode(),
    {"Content-Type": "application/json", "Idempotency-Key": "j1", "Authorization": "Bearer " + open(key).read().strip()})
try: answer = urllib.request.urlopen(ask).read()
except urllib.error.HTTPError as refused: answer = refused.read()
said = json.loads(answer).get("error", {})
if "request" not in said.get("facts", {}): sys.exit(f"not held: {said}")
print(said["facts"]["request"])
PY
CHROME="${CHROME:-google-chrome}" python3 -I - "$port" "$folder/owner-enrol.url" "$(cat "$work/request")" "$work/browser" "$picture" <<'PY'
# a small driver of Chrome's own remote interface: nothing to install
import base64, hashlib, hmac, html, json, os, re, secrets, socket, struct, subprocess, sys, time, urllib.parse, urllib.request
port, link, request, profile, picture = sys.argv[1:6]
base = f"http://127.0.0.1:{port}"
failed = 0
def say(good, what):
    global failed
    print(("ok   " if good else "FAIL ") + what); failed += not good
def code(key, step):
    digest = hmac.new(key, struct.pack(">Q", step), "sha1").digest(); at = digest[-1] & 15
    return str((struct.unpack(">I", digest[at:at + 4])[0] & 0x7FFFFFFF) % 10**6).zfill(6)
path = urllib.parse.urlparse(open(link).read().strip()).path
shown = html.unescape(urllib.request.urlopen(base + path).read().decode())
secret = re.search(r"secret=([A-Z2-7]+)", shown).group(1); key = base64.b32decode(secret + "=" * (-len(secret) % 8))
used = int(time.time()) // 30
urllib.request.urlopen(base + path, urllib.parse.urlencode({"code": code(key, used)}).encode())
chrome = subprocess.Popen([os.environ["CHROME"], "--headless=new", "--remote-debugging-port=0", f"--user-data-dir={profile}", "--no-first-run",
                           "--disable-gpu", "about:blank"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
try:
    for _ in range(100):
        if os.path.exists(profile + "/DevToolsActivePort"): break
        time.sleep(0.1)
    debug = open(profile + "/DevToolsActivePort").read().split()[0]
    page = next(t for t in json.load(urllib.request.urlopen(f"http://127.0.0.1:{debug}/json")) if t["type"] == "page")
    wire = socket.create_connection(("127.0.0.1", int(debug)))
    wire.sendall((f"GET {urllib.parse.urlparse(page['webSocketDebuggerUrl']).path} HTTP/1.1\r\nHost: 127.0.0.1:{debug}\r\nUpgrade: websocket\r\n"
                  f"Connection: Upgrade\r\nSec-WebSocket-Key: {base64.b64encode(secrets.token_bytes(16)).decode()}\r\nSec-WebSocket-Version: 13\r\n\r\n").encode())
    flow = wire.makefile("rb")
    while flow.readline() not in (b"\r\n", b""): pass
    def message():
        whole = b""
        while True:
            first, size = flow.read(2); size &= 127
            if size == 126: size = struct.unpack(">H", flow.read(2))[0]
            elif size == 127: size = struct.unpack(">Q", flow.read(8))[0]
            part = flow.read(size)
            if first & 15 in (0, 1, 2): whole += part
            if first & 128 and first & 15 in (0, 1, 2): return json.loads(whole)
    count = 0
    def ask(method, **params):
        global count
        count += 1
        body = json.dumps({"id": count, "method": method, "params": params}).encode(); mask = secrets.token_bytes(4)
        size = bytes([128 | len(body)]) if len(body) < 126 else bytes([254]) + struct.pack(">H", len(body))
        wire.sendall(b"\x81" + size + mask + bytes(b ^ mask[i % 4] for i, b in enumerate(body)))
        while True:
            answer = message()
            if answer.get("id") == count: return answer.get("result", {})
    def now(expression): return ask("Runtime.evaluate", expression=expression, returnByValue=True).get("result", {}).get("value")
    def until(expression):
        for _ in range(100):
            if now(expression): return True
            time.sleep(0.1)
        return False
    ask("Page.enable")
    ask("Emulation.setDeviceMetricsOverride", width=360, height=740, deviceScaleFactor=2, mobile=True)
    ask("Page.navigate", url=f"{base}/approve/{request}")
    say(until("!!document.getElementById('code')"), "the page asks who it is")
    while int(time.time()) // 30 <= used: time.sleep(1)   # a code works once
    now(f"document.getElementById('actor').value='owner'; document.getElementById('code').value='{code(key, int(time.time()) // 30)}'; document.querySelector('button').click()")
    say(until("!!document.querySelector('button[value=approve]')"), "the owner signs in with the app's code and sees the request")
    text = now("document.body.innerText") or ""
    say("1,234.00" in text, "the amount is said as money: 1,234.00")
    say("Cash in the till at Bugis Junction" in text, "the account is said by its name")
    say("10:00" in text and "Z" not in re.findall(r"until ([^\n]*)", text)[0], "the times are the shop's own clock's")
    wide = now("document.documentElement.scrollWidth"); say(wide == 360, f"the page is no wider than the screen: {wide} of 360")
    small = now("[...document.querySelectorAll('button')].filter(b => b.getBoundingClientRect().right > 360).length"); say(small == 0, "both buttons are on it")
    if picture:
        tall = now("document.documentElement.scrollHeight")
        shot = ask("Page.captureScreenshot", format="png", captureBeyondViewport=True, clip={"x": 0, "y": 0, "width": 360, "height": tall, "scale": 1})
        open(picture, "wb").write(base64.b64decode(shot["data"]))
    now("document.querySelector('button[value=approve]').click()")
    say(until("/approved|committed/i.test(document.body.innerText)"), "the owner approves on it")
finally:
    chrome.terminate(); chrome.wait(10)
sys.exit(failed > 0)
PY
seen=$?
[ "$(as_owner balance list --account CASH --output json | python3 -c "import json,sys; print(sum(b.get('amount_minor') or 0 for b in json.load(sys.stdin)['result']['balances']))")" = 123400 ] \
  && echo "ok   and the books have it" || { echo "FAIL and the books have it"; seen=1; }
exit $seen
