#!/usr/bin/env bash
# The door between a Ledger that runs and the Agent's gateway, on the real Docker (M8, task T14c; case PLG-013):
#   scripts/tests/agent_door_test.sh NAME FOLDER [--keep]   an install (LEDGER_HOME as it was made with) and an empty folder;
#                                                           --keep: it is set up and left so, for what an install does with it
# scripts/tests/install_test.sh runs it on the install it has made. The Agent is the test's own server; its gateway is a container
# that does nothing but stand where the real one would.
set -u
root="$(cd "$(dirname "$0")/../.." && pwd)"; cd "$root"
name="$1"; work="$2"; mkdir -p "$work"
pass=0; fail=0
ok() { echo "ok   $1"; pass=$((pass + 1)); }
no() { echo "FAIL $1"; fail=$((fail + 1)); }
service="ledger-$name"; gateway="ledger-$name-gateway"; server=""
cleanup() { [ -n "$server" ] && kill "$server" 2>/dev/null; docker rm -f "$gateway" >/dev/null 2>&1; }
trap cleanup EXIT
printf '[server]\nlisten = "0.0.0.0:8080"\n' > "$work/gateway.toml"
image="$(docker inspect -f '{{.Image}}' "$service-tls")"
docker run -d --name "$gateway" --pull never --network none --label com.docker.compose.service=gateway \
  -v "$work/gateway.toml:/etc/tqa/gateway.toml:ro" --entrypoint sleep "$image" 600 >/dev/null || { no "a container stands for the gateway"; exit 1; }
docker network disconnect none "$gateway" >/dev/null 2>&1
scripts/tests/agent_plugin_test.py --serve "$work" > "$work/address" 2> "$work/server.err" & server=$!
for _ in $(seq 1 50); do [ -s "$work/address" ] && break; sleep 0.1; done
plugin() { AGENT_PLUGIN_WAIT=40 scripts/agent-plugin --name "$name" --agent "$(cat "$work/address")" --agent-dir "$work" --token-file "$work/token" "$@"; }

if plugin --restart > "$work/first.out" 2>&1; then ok "it is set up"; else no "it is set up: $(tail -3 "$work/first.out")"; fi
[ "${3:-}" = --keep ] && exit "$fail"
at="$(sed -nE 's#^url = "(http://[^/]+)/mcp/compact"$#\1#p' "$work/gateway.toml")"
# the status a path has for the Agent's gateway, without a key
asked() { docker exec "$gateway" wget -T 5 -q -O /dev/null "${@:2}" "$at$1" 2>&1 | grep -oE 'HTTP/1.1 [0-9]+' | cut -d' ' -f2; }
[ "$(asked /mcp/compact --post-data '{}')" = 401 ] && ok "the Agent's gateway reaches /mcp/compact, which asks for a key" \
  || no "the Agent's gateway reaches /mcp/compact, which asks for a key"
open=""
for path in / /mcp /v1/health /v1/commands /v1/reads/business.describe /connect /connect/key /approve/APR-000001 /approve/enrol/x \
  /mcp/compact/../../connect /mcp/compact/x; do
  [ "$(asked "$path")" = 404 ] || open="$open $path"
done
[ -n "$at" ] && [ -z "$open" ] && ok "nothing else of the Ledger answers there" || no "nothing else of the Ledger answers there:$open"
docker exec "$gateway" wget -T 5 -q -O /dev/null "http://$service:7460/v1/health" >/dev/null 2>&1 && no "the Ledger itself is out of its reach" \
  || ok "the Ledger itself is out of its reach"
[ "$(docker port "$service-agent")" = "" ] && ok "the door has no port on the machine" || no "the door has no port on the machine"

docker restart "$service" >/dev/null 2>&1
for _ in $(seq 1 60); do [ "$(asked /mcp/compact --post-data '{}')" = 401 ] && break; sleep 0.5; done
[ "$(asked /mcp/compact --post-data '{}')" = 401 ] && ok "after the Ledger's restart the way is whole" || no "after the Ledger's restart the way is whole"
# an upgrade is the same install again: scripts/install makes the ledger's containers anew
if [ -n "${AGENT_DOOR_AGAIN-}" ]; then
  "$AGENT_DOOR_AGAIN" > "$work/again.out" 2>&1
  for _ in $(seq 1 60); do [ "$(asked /mcp/compact --post-data '{}')" = 401 ] && break; sleep 0.5; done
  [ "$(asked /mcp/compact --post-data '{}')" = 401 ] && ! grep -q "the Agent isn't connected" "$work/again.out" &&
    ok "installed again beside it, the way is whole" || no "installed again beside it, the way is whole: $(tail -3 "$work/again.out")"
fi
plugin --check > "$work/check.out" 2>&1 && ok "--check finds it in order" || no "--check finds it in order: $(tail -3 "$work/check.out")"
if plugin --remove --restart > "$work/remove.out" 2>&1 && ! docker network inspect "$service-agent" >/dev/null 2>&1 &&
  ! docker container inspect "$service-agent" >/dev/null 2>&1; then ok "removed: no door and no network"
else no "removed: no door and no network: $(tail -3 "$work/remove.out")"; fi
echo "agent door: $pass passed, $fail failed"
[ "$fail" -eq 0 ]
