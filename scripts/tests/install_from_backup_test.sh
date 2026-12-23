#!/usr/bin/env bash
# A shop lost and brought back (milestone M8): an install, a day's work, a backup; the machine is lost, the record and the
# folder with it; the shop comes back from the backup in one command, with every event, and work goes on after the last one.
# And what must not happen: a damaged file, a file that is no Ledger, or a shop somebody works in, changes nothing.
#   scripts/tests/install_from_backup_test.sh
# Needs Docker (DOCKER_HOST as in .dev/local.env) and the Rust toolchain. Under names, ports and folders of its own.
set -u
root="$(cd "$(dirname "$0")/../.." && pwd)"; cd "$root"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
pass=0; fail=0
ok() { echo "ok   $1"; pass=$((pass + 1)); }
no() { echo "FAIL $1"; fail=$((fail + 1)); }
name="back$$"; port="$(scripts/free-port)"; hport="$(scripts/free-port)"
work="$(mktemp -d)"; kept="$work/kept"; mkdir "$kept"
export LEDGER_HOME="$work/installs"
bin="$work/bin"; folder="$LEDGER_HOME/$name"
fonts="$root/crates/ledger-services/tests/fixtures/fonts"
common=(--name "$name" --port "$port" --bin "$bin" --https localhost --https-port "$hport" --fonts "$fonts")
cleanup() { scripts/install --remove "$name" --delete-the-record >/dev/null 2>&1; rm -rf "$work"; }
trap cleanup EXIT
tql_here() { ( set -a; . "$folder/tql.env"; set +a; "$bin/tql" "$@" ); }
last() { tql_here status --json | python3 -c "import json,sys; e=json.load(sys.stdin)['result']['last_event']; print(e['seq'], e['command'])" 2>/dev/null; }
cash() { tql_here balance list --account CASH --output json 2>/dev/null | python3 -c "import json,sys; print(sum(b.get('amount_minor') or 0 for b in json.load(sys.stdin)['result']['balances']))" 2>/dev/null; }
sale() { tql_here journal post --kind money --line account=CASH,amount_minor=1000,currency=SGD --line account=SALES,amount_minor=-1000,currency=SGD --key "$1" >/dev/null 2>&1; }

# what an authenticator app does: `enrol` opens the owner's link and types the first code, keeping the app's key for later;
# `sign-in` signs in on the page with the code of now, and says the answer's status. The key is in this test's folder only.
cat > "$work/app.py" <<'PY'
import base64, hashlib, hmac, html, re, struct, sys, time, urllib.error, urllib.parse, urllib.request
what, base, kept, link = (sys.argv + [""])[1:5]
def code(key, step):
    digest = hmac.new(key, struct.pack(">Q", step), "sha1").digest()
    at = digest[-1] & 15
    return str((struct.unpack(">I", digest[at:at + 4])[0] & 0x7FFFFFFF) % 10**6).zfill(6)
class Stay(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *_): return None
page = urllib.request.build_opener(Stay)
def ask(path, form=None):
    data = urllib.parse.urlencode(form).encode() if form else None
    try:
        with page.open(base + path, data) as answer: return answer.status, answer.read().decode()
    except urllib.error.HTTPError as answer: return answer.code, ""
if what == "enrol":
    path = urllib.parse.urlparse(open(link).read().strip()).path
    shown = html.unescape(ask(path)[1])
    secret = re.search(r"secret=([A-Z2-7]+)", shown).group(1)
    key = base64.b32decode(secret + "=" * (-len(secret) % 8))
    step = int(time.time()) // 30
    print(ask(path, {"code": code(key, step)})[0])
    open(kept, "w").write(secret + " " + str(step))
else:
    secret, used = open(kept).read().split()
    key = base64.b32decode(secret + "=" * (-len(secret) % 8))
    while int(time.time()) // 30 <= int(used): time.sleep(1)   # a code works once
    step = int(time.time()) // 30
    print(ask("/connect", {"actor": "owner", "code": code(key, step)})[0])
    open(kept, "w").write(secret + " " + str(step))
PY
app() { python3 -I "$work/app.py" "$1" "http://127.0.0.1:$port" "$work/app.key" "${2:-}" 2>&1 | tail -1; }

# the shop and its day
if scripts/install --business "Lost Shoes" --time-zone Asia/Singapore "${common[@]}" > "$work/1.out" 2>&1; then ok "a shop is installed"
else no "a shop is installed: $(tail -2 "$work/1.out")"; fi
tql_here account add --code CASH --name Cash --kind money --currency SGD --key a1 >/dev/null 2>&1
tql_here account add --code SALES --name Sales --kind money --currency SGD --allow-negative true --key a2 >/dev/null 2>&1
sale s1; sale s2
# an agent with a key of its own, as an open terminal on another machine holds it
tql_here actor add --code mei --kind person --key a3 >/dev/null 2>&1
tql_here actor add --code mei-agent --kind agent --for mei --key a4 >/dev/null 2>&1
# with a role, so that what its key opens is seen
tql_here role grant --actor mei --role manager --key a6 >/dev/null 2>&1; tql_here role grant --actor mei-agent --role back-office-agent --key a7 >/dev/null 2>&1
tql_here credential issue --actor mei-agent --key a5 --output json 2>/dev/null |
  python3 -c "import json,sys; print(json.load(sys.stdin)['result']['credential'])" > "$work/agent.key"
cp "$folder/owner.credential" "$work/owner.key"
# whoever has a key that lives may ask how the service stands (200); one that is dead is told nothing (403). The key goes to
# curl on its standard input
lets_in() { [ "$(sed 's/^/Authorization: Bearer /' "$1" | curl -s -o "$work/said" -w '%{http_code}' -H @- "http://127.0.0.1:$port/v1/reads/status.get")" = "${2:-200}" ]; }
lets_in "$work/agent.key" && ok "an agent works with a key of its own" || no "an agent works with a key of its own"
said="$(app enrol "$folder/owner-enrol.url") $(app sign-in)"
[ "$said" = "200 303" ] && ok "the owner enrols for the approval page, and signs in" || no "the owner enrols for the approval page, and signs in: $said"
before="$(last)"; [ "$(cash)" = 2000 ] && ok "a day's work: $before" || no "a day's work: $before"
scripts/backup --name "$name" "$kept/shop.dump" > "$work/backup.out" 2>&1 && ok "it is backed up" || no "it is backed up: $(tail -1 "$work/backup.out")"
[ "$(stat -c %a "$kept/shop.dump")" = 600 ] && grep -q "$folder/secrets/page" "$work/backup.out" && ok "for its owner only, and it says to keep the page's key too" || no "for its owner only, and it says to keep the page's key too"
cp "$folder/secrets/page" "$kept/page"
old="$(sha256sum < "$folder/owner.credential")"

# not over a shop somebody works in
if scripts/install --from-backup "$kept/shop.dump" "${common[@]}" > "$work/2.out" 2>&1; then no "a shop with work in it is not written over"
elif grep -q "has a record of its own" "$work/2.out" && [ "$(last)" = "$before" ]; then ok "a shop with work in it is not written over, and still serves"
else no "a shop with work in it is not written over, and still serves: $(tail -2 "$work/2.out")"; fi

# the machine is lost
scripts/install --remove "$name" --delete-the-record >/dev/null 2>&1
[ ! -e "$folder" ] && ! docker volume inspect "ledger-$name-db" >/dev/null 2>&1 && ok "everything on it is gone" || no "everything on it is gone"

# a damaged file, and a file that is a backup of something else
cp "$kept/shop.dump" "$work/bad.dump"; cp "$kept/shop.dump.sha256" "$work/bad.dump.sha256"; sed -i 's/shop\.dump/bad.dump/' "$work/bad.dump.sha256"
printf 'x' | dd of="$work/bad.dump" bs=1 seek=2000 conv=notrunc 2>/dev/null
if scripts/install --from-backup "$work/bad.dump" "${common[@]}" > "$work/3.out" 2>&1; then no "a damaged backup is refused"
elif grep -q "does not match its SHA-256" "$work/3.out" && [ ! -e "$folder" ]; then ok "a damaged backup is refused before anything is made"
else no "a damaged backup is refused before anything is made: $(tail -2 "$work/3.out")"; fi
echo "not a backup" > "$work/other.dump"; ( cd "$work" && sha256sum other.dump > other.dump.sha256 )
if scripts/install --from-backup "$work/other.dump" "${common[@]}" > "$work/4.out" 2>&1; then no "a file that is no backup is refused"
elif grep -q "was not taken over" "$work/4.out" && ! docker container inspect "ledger-$name" >/dev/null 2>&1; then ok "a file that is no backup is refused, and nothing serves"
else no "a file that is no backup is refused, and nothing serves: $(tail -2 "$work/4.out")"; fi

# a backup of a record somebody changed by hand: the file is whole, the chain is not
scripts/install --business "Lost Shoes" --time-zone Asia/Singapore "${common[@]}" >/dev/null 2>&1
tql_here account add --code CASH --name Cash --kind money --currency SGD --key a1 >/dev/null 2>&1
docker exec -i "ledger-$name-db" psql -U postgres -d ledger -q >/dev/null 2>&1 <<'SQL'
set session_replication_role = replica;
update kernel.event set inputs = inputs || '{"name": "Another"}' where idempotency_key = 'a1';
SQL
scripts/backup --name "$name" "$work/changed.dump" >/dev/null 2>&1
scripts/install --remove "$name" --delete-the-record >/dev/null 2>&1
if scripts/install --from-backup "$work/changed.dump" "${common[@]}" > "$work/7.out" 2>&1; then no "a record changed by hand is not taken over"
elif grep -q "verify is not clean" "$work/7.out" && ! docker container inspect "ledger-$name" >/dev/null 2>&1; then ok "a record changed by hand is not taken over, and nothing serves"
else no "a record changed by hand is not taken over, and nothing serves: $(tail -2 "$work/7.out")"; fi

# a backup of a newer version: its record has a migration this program does not know
scripts/install --business "Lost Shoes" --time-zone Asia/Singapore "${common[@]}" >/dev/null 2>&1
docker exec -i "ledger-$name-db" psql -U postgres -d ledger -q >/dev/null 2>&1 <<'SQL'
insert into _sqlx_migrations (version, description, success, checksum, execution_time) values (9999, 'of a later version', true, '\x00', 0);
SQL
scripts/backup --name "$name" "$work/newer.dump" >/dev/null 2>&1
scripts/install --remove "$name" --delete-the-record >/dev/null 2>&1
if scripts/install --from-backup "$work/newer.dump" "${common[@]}" > "$work/10.out" 2>&1; then no "a backup of a newer version is refused"
elif grep -q "newer than this program knows" "$work/10.out" && ! docker container inspect "ledger-$name" >/dev/null 2>&1; then ok "a backup of a newer version is refused in words, and nothing serves"
else no "a backup of a newer version is refused in words, and nothing serves: $(tail -2 "$work/10.out")"; fi

# back, in one command
if scripts/install --from-backup "$kept/shop.dump" --page-key "$kept/page" "${common[@]}" > "$work/5.out" 2>&1; then ok "the shop comes back in one command"
else no "the shop comes back in one command: $(tail -3 "$work/5.out")"; fi
grep -q "brought Lost Shoes back" "$work/5.out" && ok "it says whose record it is" || no "it says whose record it is"
chain="$(tql_here audit verify --output json 2>/dev/null)"
echo "$chain" | grep -q '"ok":true' && ok "every event is there and the chain holds" || no "every event is there and the chain holds: $chain"
[ "$(cash)" = 2000 ] && ok "the till has what it had" || no "the till has what it had: $(cash)"
lets_in "$work/owner.key" 403 && ok "the owner's old key is dead" || no "the owner's old key is dead"
lets_in "$work/agent.key" && tail -2 "$work/5.out" | grep -q "still work: 1, of mei-agent" && tail -1 "$work/5.out" | grep -q -- "--name $name credential reset-owner --stolen" &&
  ok "the agent's key works, and the last lines say so and how to end it" || no "the agent's key works, and the last lines say so and how to end it: $(tail -2 "$work/5.out")"
[ "$old" != "$(sha256sum < "$folder/owner.credential")" ] && ok "the owner has a new credential" || no "the owner has a new credential"
cmp -s "$kept/page" "$folder/secrets/page" && ok "the page's key is the old one" || no "the page's key is the old one"
said="$(app sign-in)"; [ "$said" = 303 ] && ok "the owner signs in on the approval page with the app as before" || no "the owner signs in on the approval page with the app as before: $said"
sale s3 && [ "$(cash)" = 3000 ] && ok "work goes on after the last event: $(last)" || no "work goes on after the last event: $(last)"
sale s1 && [ "$(cash)" = 3000 ] && ok "and what was done before the loss is known: its key is a replay" || no "and what was done before the loss is known: its key is a replay"

# once more without the page's key: it says that people enrol again
scripts/install --remove "$name" --delete-the-record >/dev/null 2>&1
if scripts/install --from-backup "$kept/shop.dump" "${common[@]}" > "$work/6.out" 2>&1 && [ -s "$folder/owner-enrol.url" ] && ! cmp -s "$kept/page" "$folder/secrets/page"; then
  ok "without the page's key the rest comes back, and the owner has a link to enrol"
else no "without the page's key the rest comes back, and the owner has a link to enrol: $(tail -3 "$work/6.out")"; fi
grep -q "to enrol again: owner" "$work/6.out" && [ "$(app sign-in)" = 401 ] && ok "it says who enrols again, and the old app signs no one in" || no "it says who enrols again, and the old app signs no one in"
said="$(app enrol "$folder/owner-enrol.url") $(app sign-in)"
[ "$said" = "200 303" ] && ok "the owner enrols again, and signs in" || no "the owner enrols again, and signs in: $said"

# the one command, on the shop as it runs
scripts/ledgerd --name "$name" credential reset-owner --stolen > "$work/8.out" 2>&1
lets_in "$work/agent.key" 403 && lets_in "$folder/owner.credential" && [ "$(app sign-in)" = 401 ] &&
  ok "the one command ends every key and enrolment on a running shop, but the owner's new key" || no "the one command ends every key and enrolment on a running shop, but the owner's new key: $(tail -2 "$work/8.out")"

# the machine was stolen
scripts/install --remove "$name" --delete-the-record >/dev/null 2>&1
if scripts/install --from-backup "$kept/shop.dump" --page-key "$kept/page" --stolen "${common[@]}" >/dev/null 2>&1; then no "a stolen page key is not taken"; else ok "a stolen page key is not taken"; fi
scripts/install --from-backup "$kept/shop.dump" --stolen "${common[@]}" > "$work/9.out" 2>&1 && ok "it comes back from a theft" || no "it comes back from a theft: $(tail -2 "$work/9.out")"
lets_in "$work/agent.key" 403 && lets_in "$work/owner.key" 403 && lets_in "$folder/owner.credential" && tail -1 "$work/9.out" | grep -q "no key from before works" &&
  ok "no key from before works, the owner's new one does, and the last line says so" || no "no key from before works, the owner's new one does, and the last line says so: $(tail -1 "$work/9.out")"
said="$(app sign-in) $(app enrol "$folder/owner-enrol.url") $(app sign-in)"
[ "$said" = "401 200 303" ] && ok "the old app signs no one in, and the owner enrols again" || no "the old app signs no one in, and the owner enrols again: $said"

echo "back from a backup: $pass passed, $fail failed"
[ "$fail" -eq 0 ]
