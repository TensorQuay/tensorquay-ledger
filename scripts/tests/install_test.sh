#!/usr/bin/env bash
# Tests of the install (M7, task 7c; design m7-shared-services.md, "Task 7c in detail"), on this machine, under a
# name, a port and folders of the test's own. From clean (no folder, no volume, no container, no network of that
# name) it installs, checks, runs again, restarts, removes and installs again, and leaves nothing of itself behind.
#   scripts/tests/install_test.sh
# Needs Docker (DOCKER_HOST as in .dev/local.env) and the Rust toolchain: the install builds the binaries.
set -u
root="$(cd "$(dirname "$0")/../.." && pwd)"; cd "$root"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
pass=0; fail=0
ok() { echo "ok   $1"; pass=$((pass + 1)); }
no() { echo "FAIL $1"; fail=$((fail + 1)); }
check() { local name="$1"; shift; if "$@" >/dev/null 2>&1; then ok "$name"; else no "$name"; fi; }

name="t7c$$"
port="$(scripts/free-port)"
hport="$(scripts/free-port)"   # the https address (M7, task 10a)
work="$(mktemp -d)"
export LEDGER_HOME="$work/installs"
bin="$work/bin"
folder="$LEDGER_HOME/$name"
service="ledger-$name"; db="ledger-$name-db"; network="ledger-$name"; volume="ledger-$name-db"
tls="ledger-$name-tls"; tls_volume="ledger-$name-tls"
business="Install Test Shoes"
fonts_given="$root/crates/ledger-services/tests/fixtures/fonts"   # the tests' fonts (M7, task 8c)
install() {
  scripts/install --business "$business" --time-zone Asia/Singapore --name "$name" --port "$port" --bin "$bin" \
    --https localhost --https-address 127.0.0.1 --https-port "$hport" --fonts "$fonts_given" "$@"
}
gone() {
  ! docker container inspect "$service" >/dev/null 2>&1 && ! docker container inspect "$db" >/dev/null 2>&1 &&
    ! docker container inspect "$tls" >/dev/null 2>&1 && ! docker network inspect "$network" >/dev/null 2>&1
}
cleanup() {
  docker rm -f -v "$service" "$db" "$tls" >/dev/null 2>&1
  docker network rm "$network" >/dev/null 2>&1
  docker volume rm "$volume" "$tls_volume" >/dev/null 2>&1
  rm -rf "$work"
}
trap cleanup EXIT
tql_here() { ( set -a; . "$folder/tql.env"; set +a; "$bin/tql" "$@" ); }
status_field() { tql_here status --json | python3 -c "import json,sys; print(json.load(sys.stdin)['result']['$1'])"; }
id_of() { docker inspect -f '{{.Id}}' "$1" 2>/dev/null; }
answers_at() { python3 -c "import socket,sys; socket.create_connection((sys.argv[1], int(sys.argv[2])), timeout=3)" "$1" "$2" 2>/dev/null; }
healthy() {
  for _ in $(seq 1 120); do
    curl -fsS "http://127.0.0.1:$port/v1/health" >/dev/null 2>&1 && return 0; sleep 0.5
  done
  return 1
}

# from clean
check "clean: no container, network or volume of the test's name" gone
check "clean: no volume of the test's name" bash -c "! docker volume inspect $volume"

# the install
out="$work/install.out"
if install > "$out" 2>&1; then ok "the install ends well"; else no "the install ends well: $(tail -3 "$out")"; fi
running() { [ "$(docker inspect -f '{{.State.Running}}' "$1" 2>/dev/null)" = true ]; }
restarted() { [ "$(docker inspect -f '{{.HostConfig.RestartPolicy.Name}}' "$1" 2>/dev/null)" = unless-stopped ]; }
check "the service's container runs" running "$service"
check "the database's container runs" running "$db"
check "the service's container is restarted unless stopped" restarted "$service"
check "the database's container is restarted unless stopped" restarted "$db"
check "the database has no port on the machine" bash -c "docker inspect $db >/dev/null && [ -z \"\$(docker port $db)\" ]"
check "the database is on the install's network only" \
  bash -c "[ \"\$(docker inspect -f '{{range \$k, \$v := .NetworkSettings.Networks}}{{\$k}} {{end}}' $db)\" = '$network ' ]"
check "the service's port is published on 127.0.0.1 only" \
  bash -c "[ \"\$(docker port $service)\" = '7460/tcp -> 127.0.0.1:$port' ]"
check "the service holds no capabilities" bash -c "[ \"\$(docker inspect -f '{{.HostConfig.CapDrop}}' $service)\" = '[ALL]' ]"
check "the service gains no new privileges" \
  bash -c "docker inspect -f '{{.HostConfig.SecurityOpt}}' $service | grep -q no-new-privileges"
check "the service's file system is read-only" bash -c "[ \"\$(docker inspect -f '{{.HostConfig.ReadonlyRootfs}}' $service)\" = true ]"
check "the service says it is reached only as far as its port is published" \
  bash -c "docker logs $service 2>&1 | grep -q 'reached only as far as'"
check "the database's image is the pinned one" \
  bash -c "docker inspect -f '{{.Config.Image}}' $db | grep -q '^postgres:18@sha256:'"

# tql reaches it
last_migration="$(ls migrations | sort | tail -1 | cut -c1-4 | sed 's/^0*//')"
registry="$(grep -oE 'REGISTRY_VERSION: &str = "[^"]+"' crates/ledger-gate/src/lib.rs | cut -d'"' -f2)"
[ "$(status_field schema_version 2>/dev/null)" = "$last_migration" ] && ok "tql status: the schema is at migration $last_migration" \
  || no "tql status: the schema is at migration $last_migration"
# the core's version, and after it each module's
[[ "$(status_field registry_version 2>/dev/null)" =~ ^"$registry"([^0-9]|$) ]] && ok "tql status: the registry is $registry" \
  || no "tql status: the registry is $registry"
[ "$(tql_here profile export 2>/dev/null | python3 -c "import json,sys; print(json.load(sys.stdin)['result']['profile']['profile']['name'])" 2>/dev/null)" = "$business" ] &&
  ok "the business is the one named" \
  || no "the business is the one named"
check "tql is in the folder given" test -x "$bin/tql"

# the fonts folder (M7, task 8c): filled from --fonts, read-only in the service at /fonts; a journal renders through it
check "the fonts folder holds the fonts given, with their licence" bash -c \
  "cmp -s $fonts_given/LedgerTestSans-Regular.ttf $folder/fonts/LedgerTestSans-Regular.ttf && cmp -s $fonts_given/LedgerTestCJK.ttc $folder/fonts/LedgerTestCJK.ttc && test -s $folder/fonts/OFL.txt"
check "the service reads the fonts folder at /fonts, read-only" bash -c \
  "docker inspect -f '{{range .Mounts}}{{.Destination}}:{{.RW}} {{end}}' $service | grep -qw '/fonts:false'"
steps="$work/voucher-steps.out"
{ tql_here account add --code CASH --name Cash --kind money --currency SGD --key t8c-cash
  tql_here account add --code SALES --name Sales --kind money --currency SGD --allow-negative true --key t8c-sales
} > "$steps" 2>&1
tql_here journal post --kind money --line account=CASH,currency=SGD,amount_minor=1000 \
  --line account=SALES,currency=SGD,amount_minor=-1000 --reason "First sale" --key t8c-sale --output json > "$work/post.json" 2>>"$steps"
number="$(python3 -c "import json,sys; print(json.load(open(sys.argv[1]))['result']['document'])" "$work/post.json" 2>/dev/null)"
tql_here document render "${number:-none}" --file "$work/voucher.pdf" >> "$steps" 2>&1
if [ "$(head -c 5 "$work/voucher.pdf" 2>/dev/null)" = '%PDF-' ]; then ok "a journal renders as its voucher through the install"
else no "a journal renders as its voucher through the install: $(tail -c 400 "$work/post.json"; tail -c 600 "$steps")"; fi

# the https address (M7, task 10a): a proxy in front of the service, TLS 1.3 with the hybrid key exchange only
check "the proxy's container runs" running "$tls"
check "the proxy's container is restarted unless stopped" restarted "$tls"
check "the proxy holds no capabilities" bash -c "[ \"\$(docker inspect -f '{{.HostConfig.CapDrop}}' $tls)\" = '[ALL]' ]"
check "the proxy gains no new privileges" bash -c "docker inspect -f '{{.HostConfig.SecurityOpt}}' $tls | grep -q no-new-privileges"
check "the proxy's file system is read-only" bash -c "[ \"\$(docker inspect -f '{{.HostConfig.ReadonlyRootfs}}' $tls)\" = true ]"
check "the proxy's port is published on the address given only" \
  bash -c "[ \"\$(docker port $tls)\" = '8443/tcp -> 127.0.0.1:$hport' ]"
check "the proxy is on the install's network" \
  bash -c "docker inspect -f '{{range \$k, \$v := .NetworkSettings.Networks}}{{\$k}} {{end}}' $tls | grep -qw $network"
check "the authority's root is in the folder" test -s "$folder/tls-root.crt"

# the approval page (M7, task 10b, part 3): its key, the ledger's address, the owner's enrolment link, through the proxy
check "the page's key is made: 64 hexadecimal digits, its owner's only" \
  bash -c "grep -qxE '[0-9a-f]{64}' $folder/secrets/page && [ \"\$(stat -c %a $folder/secrets/page)\" = 600 ]"
check "the service is given the page's key as a file" \
  bash -c "docker inspect -f '{{range .Config.Env}}{{println .}}{{end}}' $service | grep -qx LEDGER_PAGE_KEY_FILE=/run/secrets/page && docker inspect -f '{{range .Mounts}}{{.Destination}} {{end}}' $service | grep -q /run/secrets/page"
check "the service knows its https address" \
  bash -c "docker inspect -f '{{range .Config.Env}}{{println .}}{{end}}' $service | grep -qx LEDGER_PUBLIC_URL=https://localhost:$hport"
check "the owner's enrolment link is in the folder" \
  bash -c "grep -qxE 'https://localhost:$hport/approve/enrol/[0-9a-f]{64}' $folder/owner-enrol.url"
# a client of the hybrid exchange other than tql: the pinned PostgreSQL image's OpenSSL (3.5), on the install's network,
# trusting the install's root and nothing else
through_proxy() {
  printf 'GET %s HTTP/1.1\r\nHost: localhost:%s\r\nConnection: close\r\n\r\n' "$1" "$hport" |
    timeout 30 docker run --rm -i --pull never --network "$network" -v "$folder/tls-root.crt:/root.crt:ro" \
      --entrypoint openssl "$pg_image" s_client -connect "$tls:8443" -servername localhost -tls1_3 \
      -groups X25519MLKEM768 -CAfile /root.crt -verify_return_error -quiet 2>/dev/null
}
pg_image="$(sed -n 's/^pg_image="\${LEDGER_DB_IMAGE:-\(.*\)}"$/\1/p' scripts/install)"
through_proxy /approve/APR-000001 > "$work/page.answer"
check "the approval page answers through the proxy, by the hybrid exchange" \
  bash -c "head -1 $work/page.answer | grep -q ' 200 ' && grep -q 'Sign in' $work/page.answer"
check "  with the page's headers" \
  bash -c "grep -qi \"^content-security-policy:.*frame-ancestors 'none'\" $work/page.answer && grep -qi '^cache-control: no-store' $work/page.answer"
https_status() { ( set -a; . "$folder/tql.env"; set +a; LEDGER_URL="https://localhost:$hport" SSL_CERT_FILE="$1" "$bin/tql" status --json ); }
[ "$(https_status "$folder/tls-root.crt" 2>/dev/null | python3 -c "import json,sys; print(json.load(sys.stdin)['result']['schema_version'])" 2>/dev/null)" = "$last_migration" ] &&
  ok "tql over https, trusting the root, reaches the same service" \
  || no "tql over https, trusting the root, reaches the same service"
: > "$work/empty.pem"
https_status "$work/empty.pem" 2>/dev/null | grep -q "not trusted" && ok "without the root, tql says it is not trusted" \
  || no "without the root, tql says it is not trusted"
check "plain http to the https port gets no answer of the ledger" \
  bash -c "! curl -fsS -m 5 http://127.0.0.1:$hport/v1/health | grep -q '\"service\"'"
check "a client of TLS 1.2 only is refused" \
  bash -c "! (echo | timeout 5 openssl s_client -connect 127.0.0.1:$hport -servername localhost -tls1_2 2>&1 | grep -q 'Cipher is TLS')"
# refused for its version, not only for want of a key exchange: the curves alone would refuse it too (found by the
# break "TLS 1.2 is allowed")
check "  for its version" \
  bash -c "echo | timeout 5 openssl s_client -connect 127.0.0.1:$hport -servername localhost -tls1_2 2>&1 | grep -q 'alert protocol version'"
# (127.0.0.11 is Docker's own name server, in every container on a network of its own)
check "the proxy listens on its one port only" \
  bash -c "[ \"\$(docker exec $tls netstat -ltn | awk 'NR>2 && \$4 !~ /^127[.]0[.]0[.]11:/ {print \$4}')\" = ':::8443' ]"
check "the proxy's log holds no error" bash -c "docker logs $tls >/dev/null 2>&1 && ! docker logs $tls 2>&1 | grep -q '\"level\":\"error\"'"
check "a client of the classic key exchange only is refused" \
  bash -c "! (echo | timeout 5 openssl s_client -connect 127.0.0.1:$hport -servername localhost -tls1_3 -groups X25519 2>&1 | grep -q 'Cipher is TLS')"
check "the handshake works at all (the refusals above are not a closed port)" \
  bash -c "echo | timeout 5 openssl s_client -connect 127.0.0.1:$hport -servername localhost -tls1_3 2>&1 | grep -q 'alert handshake failure'"

# the folder and its secrets
check "the install's folder is its owner's only (0700)" bash -c "[ \"\$(stat -c %a $folder)\" = 700 ]"
check "every file in it is its owner's only (0600)" \
  bash -c "[ -n \"\$(ls -A $folder)\" ] && [ -z \"\$(find $folder -type f ! -perm 600)\" ]"
secrets="$work/secrets"
for f in "$folder"/secrets/* "$folder/owner.credential" "$folder/owner-enrol.url"; do [ -f "$f" ] && { cat "$f"; echo; }; done |
  grep -v '^$' > "$secrets"
check "the folder holds the three passwords and the credential" bash -c "[ \$(grep -c . $secrets) -ge 4 ] && [ -z \"\$(grep -h PASSWORD= $folder/ledger.env)\" ]"
check "no password and no credential in the install's output" bash -c "[ -s $secrets ] && ! grep -qFf $secrets $out"
check "no password and no credential in what Docker shows of the containers" \
  bash -c "[ -s $secrets ] && docker inspect $service $db > $work/inspect && ! grep -qFf $secrets $work/inspect"

# run again: nothing changes
before_ids="$(id_of "$service") $(id_of "$db")"
before_tls="$(id_of "$tls")"
before_root="$(sha256sum < "$folder/tls-root.crt" 2>/dev/null)"
before_page="$(sha256sum < "$folder/secrets/page" 2>/dev/null)"
before_link="$(sha256sum < "$folder/owner-enrol.url" 2>/dev/null)"
before_credential="$(sha256sum < "$folder/owner.credential" 2>/dev/null)"
before_event="$(status_field last_event 2>/dev/null)"
chmod 755 "$folder" "$folder/secrets"; chmod 644 "$folder/ledger.env" "$folder/secrets/app" "$folder/owner.credential"
cp "$fonts_given/LedgerTestCJK-Regular.otf" "$folder/fonts/Owners-Own.otf"   # a font the owner put there, by hand
if install > "$work/again.out" 2>&1; then ok "run again, it ends well"; else no "run again, it ends well: $(tail -3 "$work/again.out")"; fi
check "run again: the same containers" bash -c "[ -n '${before_ids// /}' ] && [ '$before_ids' = \"\$(docker inspect -f '{{.Id}}' $service) \$(docker inspect -f '{{.Id}}' $db)\" ]"
check "run again: the folder made loose is its owner's only again" \
  bash -c "[ \"\$(stat -c %a $folder $folder/secrets)\" = \"\$(printf '700\n700')\" ] && [ -z \"\$(find $folder -type f ! -perm 600)\" ]"
check "run again: the same page key, and no new enrolment link" \
  bash -c "[ -n '$before_page' ] && [ '$before_page' = \"\$(sha256sum < $folder/secrets/page)\" ] && [ -n '$before_link' ] && [ '$before_link' = \"\$(sha256sum < $folder/owner-enrol.url)\" ]"
check "run again: a font the owner added is kept, and the fonts given are not copied again" bash -c \
  "cmp -s $fonts_given/LedgerTestCJK-Regular.otf $folder/fonts/Owners-Own.otf && ! grep -q 'fonts:' $work/again.out"
check "run again: the same proxy" bash -c "[ -n '$before_tls' ] && [ '$before_tls' = \"\$(docker inspect -f '{{.Id}}' $tls)\" ]"
check "run again: the same credential" bash -c "[ -s $folder/owner.credential ] && [ '$before_credential' = \"\$(sha256sum < $folder/owner.credential)\" ]"
[ -n "$before_event" ] && [ "$(status_field last_event 2>/dev/null)" = "$before_event" ] && ok "run again: nothing written to the record" \
  || no "run again: nothing written to the record"

# the service comes back with its container
docker restart "$service" >/dev/null 2>&1
if healthy && [ "$(status_field last_event 2>/dev/null)" = "$before_event" ]; then ok "restarted, it answers with the record as it was"
else no "restarted, it answers with the record as it was"; fi

# stopped, the install starts them again
docker stop "$service" "$db" "$tls" >/dev/null 2>&1
install > "$work/stopped.out" 2>&1
if running "$service" && running "$db" && running "$tls" && [ "$(status_field last_event 2>/dev/null)" = "$before_event" ]; then
  ok "stopped, the install starts all three again, with the record as it was"
else no "stopped, the install starts all three again, with the record as it was: $(tail -2 "$work/stopped.out")"; fi
check "  and in the same containers" \
  bash -c "[ -n '${before_ids// /}' ] && [ '$before_ids' = \"\$(docker inspect -f '{{.Id}}' $service) \$(docker inspect -f '{{.Id}}' $db)\" ] && [ '$before_tls' = \"\$(docker inspect -f '{{.Id}}' $tls)\" ]"

# the https address: refused where it would reach every address or clash, and removed when not asked for
said="$(install --https-address 0.0.0.0 2>&1)"; code=$?
[ $code -eq 64 ] && echo "$said" | grep -q "every address" && ok "--https-address 0.0.0.0 is refused" \
  || no "--https-address 0.0.0.0 is refused (exit $code: $(echo "$said" | tail -1))"
said="$(install --https-port "$port" 2>&1)"; code=$?
[ $code -ne 0 ] && echo "$said" | grep -q "is in use" && [ -n "$before_tls" ] && [ "$(id_of "$tls")" = "$before_tls" ] &&
  ok "an https port in use stops the install before the proxy is touched" \
  || no "an https port in use stops the install before the proxy is touched (exit $code: $(echo "$said" | tail -1))"
check "the proxy's admin endpoint is off" \
  bash -c "docker exec $tls true && ! docker exec $tls wget -q -O- -T 3 http://127.0.0.1:2019/config/"
scripts/install --business "$business" --time-zone Asia/Singapore --name "$name" --port "$port" --bin "$bin" \
  > "$work/plain.out" 2>&1
check "without --https, the proxy is removed" bash -c "! docker container inspect $tls"
check "  its authority is kept" docker volume inspect "$tls_volume"
check "  and the service has no https address" \
  bash -c "docker inspect $service >/dev/null && ! docker inspect -f '{{range .Config.Env}}{{println .}}{{end}}' $service | grep -q LEDGER_PUBLIC_URL"
check "  and the service still answers" healthy
install > "$work/https-again.out" 2>&1
check "with --https again, the proxy answers with the same authority" \
  bash -c "[ -n '$before_root' ] && [ '$before_root' = \"\$(sha256sum < $folder/tls-root.crt)\" ] && [ \"\$(docker port $tls)\" = '8443/tcp -> 127.0.0.1:$hport' ]"
[ "$(https_status "$folder/tls-root.crt" 2>/dev/null | python3 -c "import json,sys; print(json.load(sys.stdin)['result']['schema_version'])" 2>/dev/null)" = "$last_migration" ] &&
  ok "  and tql reaches the service through it" || no "  and tql reaches the service through it"

# an install reached by an IP address: a client sends no server name (SNI) for an address, and the proxy still answers
install --https 127.0.0.1 > "$work/https-ip.out" 2>&1
[ "$( ( set -a; . "$folder/tql.env"; set +a; LEDGER_URL="https://127.0.0.1:$hport" SSL_CERT_FILE="$folder/tls-root.crt" \
  "$bin/tql" status --json ) 2>/dev/null | python3 -c "import json,sys; print(json.load(sys.stdin)['result']['schema_version'])" 2>/dev/null)" = "$last_migration" ] &&
  ok "with --https an IP address, tql reaches the service by that address" \
  || no "with --https an IP address, tql reaches the service by that address ($(tail -1 "$work/https-ip.out"))"
no_name() { # a client that names no server: openssl's own options follow
  echo | timeout 30 docker run --rm -i --pull never --network "$network" -v "$folder/tls-root.crt:/root.crt:ro" \
    --entrypoint openssl "$pg_image" s_client -connect "$tls:8443" -noservername -CAfile /root.crt -verify_return_error "$@" 2>&1
}
no_name -tls1_3 -groups X25519MLKEM768 | grep -q 'group: X25519MLKEM768' &&
  ok "  a client that names no server gets the hybrid key exchange" \
  || no "  a client that names no server gets the hybrid key exchange"
no_name -tls1_2 | grep -q 'alert protocol version' && ok "  and TLS 1.2 is still refused to it" \
  || no "  and TLS 1.2 is still refused to it"
no_name -tls1_3 -groups X25519 | grep -q 'alert handshake failure' && ok "  and so is the classic key exchange alone" \
  || no "  and so is the classic key exchange alone"
install > "$work/https-name.out" 2>&1
[ "$(https_status "$folder/tls-root.crt" 2>/dev/null | python3 -c "import json,sys; print(json.load(sys.stdin)['result']['schema_version'])" 2>/dev/null)" = "$last_migration" ] &&
  ok "  installed again with a name, tql reaches the service by the name" \
  || no "  installed again with a name, tql reaches the service by the name"

# this machine's other addresses
outward="$(python3 -c "import socket; s=socket.socket(socket.AF_INET, socket.SOCK_DGRAM); s.connect(('192.0.2.1', 9)); print(s.getsockname()[0])")"
check "it answers at 127.0.0.1" answers_at 127.0.0.1 "$port"
check "it does not answer at this machine's address $outward" bash -c "python3 -c \"import socket; socket.create_connection(('127.0.0.1', $port), timeout=3)\" && ! python3 -c \"import socket; socket.create_connection(('$outward', $port), timeout=3)\""

# a business without its credential file
mv "$folder/owner.credential" "$work/kept.credential"
said="$(install 2>&1)"; code=$?
[ $code -ne 0 ] && echo "$said" | grep -q "reset-owner" && ok "a business with no credential file stops the install, naming reset-owner" \
  || no "a business with no credential file stops the install, naming reset-owner (exit $code: $(echo "$said" | tail -1))"
mv "$work/kept.credential" "$folder/owner.credential"

# the owner's enrolment link, opened through the proxy: the app's link, once
through_proxy "$(sed 's|^https://[^/]*||' "$folder/owner-enrol.url")" > "$work/enrol.answer"
check "the owner's enrolment link opens through the proxy, with the app's link" \
  bash -c "head -1 $work/enrol.answer | grep -q ' 200 ' && grep -q 'otpauth://totp/' $work/enrol.answer"

# the Agent (M8, task T14c): the door to it, tried on this install; and what a removal and a new install do with it
export -f install; export business name port bin hport fonts_given
said="$(AGENT_DOOR_AGAIN=install scripts/tests/agent_door_test.sh "$name" "$work/agent" 2>&1)"; code=$?
printf '%s\n' "$said" | grep -E '^(ok  |FAIL) ' | sed 's/^/     /'
if [ $code = 0 ]; then ok "the door to the Agent passes its own cases"
else no "the door to the Agent passes its own cases: $(printf '%s\n' "$said" | grep '^FAIL' | head -3)"; fi
check "the Agent is set up for this install" scripts/tests/agent_door_test.sh "$name" "$work/agent-kept" --keep

# removed, and installed again over the kept record
existed=no; running "$service" && running "$db" && existed=yes
scripts/install --remove "$name" > "$work/refused.out" 2>&1; code=$?
[ $code = 1 ] && running "$service" && grep -q "scripts/agent-plugin --name $name --remove" "$work/refused.out" &&
  ok "with an Agent set up it isn't removed, and says what comes first" || no "with an Agent set up it isn't removed, and says what comes first ($code)"
scripts/install --remove "$name" --leave-the-agent > "$work/remove.out" 2>&1
[ $existed = yes ] && gone && ok "removed: no container and no network of it" \
  || no "removed: no container and no network of it (it existed: $existed)"
check "removed: the record's volume is kept" docker volume inspect "$volume"
check "removed: the folder is kept" test -s "$folder/owner.credential"
check "removed: the proxy's authority is kept" docker volume inspect "$tls_volume"
check "removed: no door to the Agent and no network for it" \
  bash -c "! docker container inspect $service-agent && ! docker network inspect $service-agent"
install > "$work/third.out" 2>&1
grep -q "the Agent isn't connected as it should be" "$work/third.out" && ok "installed again, it says that the Agent isn't connected" \
  || no "installed again, it says that the Agent isn't connected: $(tail -3 "$work/third.out")"
[ -n "$before_event" ] && [ "$(status_field last_event 2>/dev/null)" = "$before_event" ] && ok "installed again, it serves the same record" \
  || no "installed again, it serves the same record: $(tail -2 "$work/third.out")"

check "installed again: the same authority" \
  bash -c "[ -n '$before_root' ] && [ '$before_root' = \"\$(sha256sum < $folder/tls-root.crt)\" ]"

# a backup of the install, restored elsewhere, verifies
backup="$work/install.backup"
restored="ledger-restore-$name"
if scripts/backup --name "$name" "$backup" > "$work/backup.out" 2>&1 &&
  LEDGER_DB_NAME=ledger scripts/restore "$backup" "$restored" > "$work/restore.out" 2>&1; then
  settings="$(sed -n 's/^restore: the settings are in //p' "$work/restore.out")"
  if [ -n "$settings" ] && ( set -a; . "$settings"; set +a; export LEDGER_DB_NAME=ledger
       target/release/ledgerd job run verify ) > "$work/verify.out" 2>&1 && grep -q '"ok":true' "$work/verify.out"; then
    ok "a backup through --name restores elsewhere and verifies"
  else no "a backup through --name restores elsewhere and verifies: $(tail -2 "$work/verify.out" 2>/dev/null)"; fi
else no "a backup through --name restores elsewhere: $(tail -1 "$work/backup.out")"; fi
scripts/restore --remove "$restored" >/dev/null 2>&1

# removed with the record
existed=no; running "$service" && docker volume inspect "$volume" >/dev/null 2>&1 && existed=yes
scripts/install --remove "$name" --delete-the-record --leave-the-agent > "$work/purge.out" 2>&1
[ $existed = yes ] && gone && ok "removed with the record: no container and no network" \
  || no "removed with the record: no container and no network (it existed: $existed)"
check "removed with the record: no volume" bash -c "[ $existed = yes ] && ! docker volume inspect $volume"
check "removed with the record: no authority's volume" bash -c "[ $existed = yes ] && ! docker volume inspect $tls_volume"
check "removed with the record: no folder" bash -c "[ $existed = yes ] && [ ! -e $folder ]"

echo "install: $pass passed, $fail failed"
[ "$fail" -eq 0 ]
