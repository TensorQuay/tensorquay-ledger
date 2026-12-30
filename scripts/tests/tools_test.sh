#!/usr/bin/env bash
# Tests of the tools (milestone M1's first task, and later):
#   BLD-012  every break of every break script still finds its text (scripts/check-break-anchors)
#   BLD-013  a break on a migration changes a definition in force, not one a later migration replaced
#   BLD-016  the same for a view that a later migration replaces
#   BLD-023  the same for a trigger, an index and a constraint that a later migration drops, made anew or not
#   BLD-024  a break on Rust code changes the program, not what stands behind #[cfg(test)]
#   BLD-020  a break whose broken code does not build is never counted as caught, in any break script
#   DEP-001  the crate graph has only the edges the design allows (scripts/check-crate-graph)
#   BLD-017  every package the build may use carries a licence the project accepts (scripts/check-licences)
#   the development database (scripts/dev-db): a PostgreSQL of the developer's own, on this machine only,
#   with passwords that are made here and never shown.
#   BLD-021  the README's first steps run as they are printed, in a clone nobody has worked in
#   BLD-022  no test names a day still to come without saying why (scripts/check-test-dates)
#   BLD-026  the guard tests leave nothing in the temporary folder, at their end and when they are stopped half-way
#   BLD-029  a break script builds the test programs it runs, no others (scripts/check-break-anchors)
#   BLD-030  a pack that is in main never changes (scripts/check-packs, by packs_test.sh)
#   BLD-031  a break on a pack changes a version that its tests read (scripts/check-break-anchors, by read_packs_test.sh)
#   BLD-032  PostgreSQL takes every broken text of a break on a migration (scripts/check-broken-sql, by broken_sql_test.sh)
#   BLD-027  a break is run again by the tests that saw it last time, and by every test before it is called missed
# The database tests start and stop a container of their own, under another name and port than the developer's.
set -u
root="$(cd "$(dirname "$0")/../.." && pwd)"
# A commit hands its own repository and index to its hooks: what is made below must not write into them (BLD-028).
unset GIT_DIR GIT_INDEX_FILE GIT_WORK_TREE GIT_PREFIX
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
developers="${LEDGER_DEV_DB_NAME:-ledger-dev-db}"   # the database tests below put their own container's name in its place
pass=0; fail=0
ok() { echo "ok   $1"; pass=$((pass + 1)); }
no() { echo "FAIL $1"; fail=$((fail + 1)); }
expect_refused() { # name, words the tool must say, command...
  local name="$1" why="$2" out
  if out="$("${@:3}" 2>&1)"; then no "$name (it was accepted)"; return; fi
  if echo "$out" | grep -qE "$why"; then ok "$name"; else no "$name (it failed for another reason: $(echo "$out" | tail -1))"; fi
}
expect_accepted() { local out; if out="$("${@:2}" 2>&1)"; then ok "$1"; else no "$1 ($(echo "$out" | tail -1))"; fi; }
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT

# ---------------------------------------------------------------- DEP-001: the crate graph

graph="$root/scripts/check-crate-graph"
design="$root/docs/design/DEPENDENCIES.md"
# A workspace as cargo describes it: each argument is "crate" or "crate:dependency,dependency" ("dev=" marks a
# dependency of the tests only).
workspace() {
  local out="$tmp/meta-$RANDOM.json" first=1 spec name deps dep kind
  printf '{"packages":[' > "$out"
  for spec in "$@"; do
    name="${spec%%:*}"; deps=""; [ "$spec" != "$name" ] && deps="${spec#*:}"
    [ $first -eq 1 ] || printf ',' >> "$out"; first=0
    printf '{"name":"%s","dependencies":[{"name":"serde","kind":null}' "$name" >> "$out"
    for dep in ${deps//,/ }; do
      kind=null; case "$dep" in dev=*) kind='"dev"'; dep="${dep#dev=}";; esac
      printf ',{"name":"%s","kind":%s}' "$dep" "$kind" >> "$out"
    done
    printf ']}' >> "$out"
  done
  printf ']}' >> "$out"; echo "$out"
}
allowed() { "$graph" --design "$design" --metadata "$(workspace "$@")"; }

expect_accepted "DEP-001 the workspace as it is has only edges the design allows" "$graph"
expect_accepted "DEP-001 the crates of the design, wired as the design says, pass" allowed \
  ledger-api ledger-expr ledger-kernel:ledger-api ledger-control:ledger-kernel,ledger-expr,ledger-api \
  ledger-gate:ledger-control,ledger-kernel,ledger-api ledger-services:ledger-gate,ledger-control,ledger-kernel \
  ledger-mod-stock:ledger-gate,ledger-kernel,ledger-api ledger-mod-sales:ledger-gate \
  ledgerd:ledger-services,ledger-gate,ledger-mod-stock,ledger-mod-sales,ledger-kernel,ledger-api tql:ledger-api ledger-sim
expect_refused "DEP-001 the command line may not use the kernel" "tql depends on ledger-kernel" allowed ledger-api ledger-kernel:ledger-api tql:ledger-api,ledger-kernel
expect_refused "DEP-001 the simulator may use nothing of the workspace" "ledger-sim depends on ledger-api" allowed ledger-api ledger-sim:ledger-api
expect_refused "DEP-001 a module may not use another module" "ledger-mod-stock depends on ledger-mod-sales" allowed ledger-api ledger-kernel:ledger-api ledger-gate:ledger-kernel ledger-mod-sales:ledger-gate ledger-mod-stock:ledger-gate,ledger-mod-sales
expect_refused "DEP-001 nothing depends upward" "ledger-kernel depends on ledger-gate" allowed ledger-api ledger-kernel:ledger-api,ledger-gate ledger-gate:ledger-api
expect_refused "DEP-001 a dependency of the tests counts too" "ledger-api depends on ledger-kernel" allowed ledger-api:dev=ledger-kernel ledger-kernel
expect_refused "DEP-001 the service may not use the simulator" "ledgerd depends on ledger-sim" allowed ledger-api ledger-sim ledgerd:ledger-api,ledger-sim
expect_refused "DEP-001 the service may not use the command line" "ledgerd depends on tql" allowed ledger-api tql:ledger-api ledgerd:ledger-api,tql
expect_refused "DEP-001 a crate the design does not know is refused" "ledger-extra is not in the design" allowed ledger-api ledger-extra:ledger-api
expect_refused "DEP-001 the shared services may not use the service itself" "ledger-services depends on ledgerd" allowed ledger-api ledger-gate:ledger-api ledgerd:ledger-api ledger-services:ledger-gate,ledgerd
out="$(allowed ledger-api ledger-sim:ledger-api tql:ledger-api,ledger-sim 2>&1)"
if [ "$(echo "$out" | grep -c 'depends on')" = 2 ]; then ok "DEP-001 every edge that is not allowed is named, not only the first"; else no "DEP-001 every edge that is not allowed is named, not only the first ($out)"; fi

# ---------------------------------------------------------------- BLD-017: the licences (M7, task 8c)

licences="$root/scripts/check-licences"
# A dependency graph as cargo metadata gives it: each argument is "name=licence" ("name=" for a package that gives
# only a licence file).
graph_of() {
  local out="$tmp/licences-$RANDOM.json" first=1 spec name licence
  printf '{"workspace_members":[],"packages":[' > "$out"
  for spec in "$@"; do
    name="${spec%%=*}"; licence="${spec#*=}"
    [ $first -eq 1 ] || printf ',' >> "$out"; first=0
    if [ -n "$licence" ]; then
      printf '{"id":"%s 1.0.0","name":"%s","version":"1.0.0","license":"%s","license_file":null}' "$name" "$name" "$licence" >> "$out"
    else
      printf '{"id":"%s 1.0.0","name":"%s","version":"1.0.0","license":null,"license_file":"LICENCE.txt"}' "$name" "$name" >> "$out"
    fi
  done
  printf ']}' >> "$out"; echo "$out"
}
licensed() { "$licences" --metadata "$(graph_of "$@")"; }

expect_accepted "BLD-017 the packages the build may use carry licences the project accepts" "$licences"
expect_accepted "BLD-017 the accepted licences, and expressions of them, pass" licensed \
  "a=MIT" "b=Apache-2.0" "c=MIT OR Apache-2.0" "d=Apache-2.0 AND ISC" "e=(MIT OR Apache-2.0) AND Unicode-3.0" \
  "f=MIT/Apache-2.0" "g=BSD-2-Clause" "h=BSD-3-Clause" "i=Zlib" "j=OFL-1.1" "k=Apache-2.0 WITH LLVM-exception"
expect_accepted "BLD-017 OR passes when one side is accepted" licensed "a=MIT OR GPL-3.0-only"
expect_refused "BLD-017 a licence the project does not accept is named" "b 1.0.0: GPL-3.0-only" licensed "a=MIT" "b=GPL-3.0-only"
expect_refused "BLD-017 AND fails when one side is not accepted" "b 1.0.0: MIT AND GPL-3.0-only" licensed "a=MIT" "b=MIT AND GPL-3.0-only"
expect_refused "BLD-017 OR fails when neither side is accepted" "b 1.0.0: GPL-3.0-only OR LGPL-2.1-only" licensed "b=GPL-3.0-only OR LGPL-2.1-only"
expect_accepted "BLD-017 the root certificates' data licence is taken for that package" licensed "webpki-root-certs=CDLA-Permissive-2.0"
expect_refused "BLD-017 that data licence is not taken for any other package" "other-data 1.0.0: CDLA-Permissive-2.0" licensed "other-data=CDLA-Permissive-2.0"
expect_refused "BLD-017 a package with only a licence file is named for a person to read" "b 1.0.0: no licence named; read its licence file" licensed "a=MIT" "b="
out="$(licensed "a=GPL-3.0-only" "b=MIT" "c=SSPL-1.0" 2>&1)"
if [ "$(echo "$out" | grep -cE '^[ac] 1\.0\.0: ')" = 2 ]; then ok "BLD-017 every package not accepted is named, not only the first"; else no "BLD-017 every package not accepted is named, not only the first ($out)"; fi
expect_refused "BLD-017 a graph that cannot be read fails, and says so" "cannot read" "$licences" --metadata "$tmp/none.json"

# ---------------------------------------------------------------- the tests' fonts (M7, task 8c)
# Cut once from Noto Sans and Noto Sans CJK SC (OFL-1.1) by scripts/make-test-fonts, renamed as the OFL asks of a
# modified font, with their licence, their notice and their digests beside them.

fonts="$root/crates/ledger-services/tests/fixtures/fonts"
family_of() { # each face's family name (name ID 16, else 1), one to a line, read without any font library
  python3 - "$1" <<'PY'
import struct, sys
data = open(sys.argv[1], "rb").read()
starts = [0]
if data[:4] == b"ttcf":  # a collection: the offsets of its faces' table directories
    count = struct.unpack(">I", data[8:12])[0]
    starts = list(struct.unpack(f">{count}I", data[12:12 + 4 * count]))
for start in starts:
    count = struct.unpack(">H", data[start + 4:start + 6])[0]
    for i in range(count):
        tag, _, offset, _ = struct.unpack(">4sIII", data[start + 12 + 16 * i:start + 28 + 16 * i])
        if tag == b"name":
            base = offset
            _, n, strings = struct.unpack(">HHH", data[base:base + 6])
            names = {}
            for j in range(n):
                platform, encoding, _, nid, length, at = struct.unpack(">HHHHHH", data[base + 6 + 12 * j:base + 18 + 12 * j])
                if platform == 3 and nid in (1, 16):
                    names[nid] = data[base + strings + at:base + strings + at + length].decode("utf-16-be")
            print(names.get(16) or names.get(1) or "")
PY
}
if [ -f "$fonts/SHA256SUMS" ] && (cd "$fonts" && sha256sum --quiet -c SHA256SUMS) >/dev/null 2>&1; then
  ok "the tests' fonts are the ones make-test-fonts wrote (their digests)"
else no "the tests' fonts are the ones make-test-fonts wrote (their digests)"; fi
small=1; for f in "$fonts"/*.ttf "$fonts"/*.otf "$fonts"/*.ttc; do [ -e "$f" ] || continue; [ "$(stat -c %s "$f")" -lt 51200 ] || small=0; done
if [ "$(ls "$fonts"/*.ttf "$fonts"/*.otf 2>/dev/null | wc -l)" = 2 ] && [ "$(ls "$fonts"/*.ttc 2>/dev/null | wc -l)" = 1 ] &&
   [ $small = 1 ] && [ -s "$fonts/OFL.txt" ] && [ -s "$fonts/NOTICE" ]; then
  ok "two test fonts and a collection, each under 50 KB, with the OFL and their copyright notices beside them"
else no "two test fonts and a collection, each under 50 KB, with the OFL and their copyright notices beside them"; fi
renamed=1; faces=0
for f in "$fonts"/*.ttf "$fonts"/*.otf "$fonts"/*.ttc; do [ -e "$f" ] || { renamed=0; continue; }
  while read -r family; do faces=$((faces + 1)); case "$family" in "Ledger Test "*) ;; *) renamed=0;; esac; done < <(family_of "$f")
done
if [ $renamed = 1 ] && [ $faces = 4 ]; then ok "each face of each test font is renamed (Ledger Test ...), as the OFL asks of a modified font"
else no "each face of each test font is renamed (Ledger Test ...), as the OFL asks of a modified font ($faces faces)"; fi
if [ "$(family_of "$fonts/LedgerTestCJK.ttc" 2>/dev/null | tr '\n' ,)" = "Ledger Test CJK JP,Ledger Test CJK SC," ]; then
  ok "the test collection holds a Japanese face first, then a Simplified Chinese one, as Noto's does"
else no "the test collection holds a Japanese face first, then a Simplified Chinese one, as Noto's does"; fi

# ---------------------------------------------------------------- the development database

# ---------------------------------------------------------------- a free port for the tools' own services
# (1 December 2026: a random port from 20000 to 39999 overlapped the range from which the machine takes the ports of its
# own outgoing connections, and the database tests below failed now and then on "address already in use")

fp="$root/scripts/free-port"
below="$(cut -f1 /proc/sys/net/ipv4/ip_local_port_range)"
ports="$(for _ in $(seq 200); do "$fp" || echo none; done 2>&1)"
if [ "$(echo "$ports" | grep -cxE '[0-9]+')" = 200 ] && echo "$ports" | awk -v below="$below" '$1 < 20000 || $1 >= below {bad=1} END {exit bad}'; then
  ok "free-port: a port from 20000, below the range of outgoing connections ($below), every time"
else
  no "free-port: a port from 20000, below the range of outgoing connections ($below), every time ($(echo "$ports" | sort -n | sed -n '1p;$p' | tr '\n' ' '))"
fi
coproc LISTENER { python3 -c 'import socket, time
s = socket.socket(); s.bind(("127.0.0.1", 0)); s.listen(); print(s.getsockname()[1], flush=True); time.sleep(60)'; }
read -r taken <&"${LISTENER[0]}"
expect_refused "free-port: a port that is listening is never given" "no free port" "$fp" --from "$taken" --to "$taken"
kill "$LISTENER_PID" 2>/dev/null; wait "$LISTENER_PID" 2>/dev/null
expect_refused "free-port: an empty range is named" "is empty" "$fp" --from 30001 --to 30000

# stop-test-services (M5, task 1): it stops the test services a killed run left behind, and nothing else. A test
# service has LEDGER_STOP_WITH_STDIN=1 in its environment, runs the repository's ledgerd, and is an orphan (parent 1).
st="$root/scripts/stop-test-services"
reap="$tmp/reap"; mkdir -p "$reap/target/debug"; cp "$(command -v sleep)" "$reap/target/debug/ledgerd"
fake="$reap/target/debug/ledgerd"
( LEDGER_STOP_WITH_STDIN=1 "$fake" 300 >/dev/null 2>&1 & echo $! > "$reap/orphan" )
( "$fake" 301 >/dev/null 2>&1 & echo $! > "$reap/unmarked" )
LEDGER_STOP_WITH_STDIN=1 "$fake" 302 >/dev/null 2>&1 & parented=$!
sleep 0.3
alive() { kill -0 "$1" 2>/dev/null; }
reaped="$("$st" --binary "$fake" 2>&1)"; reap_code=$?
if [ $reap_code -eq 0 ] && ! alive "$(cat "$reap/orphan")"; then ok "stop-test-services: an orphaned test service is stopped"; else no "stop-test-services: an orphaned test service is stopped ($reaped)"; fi
if alive "$(cat "$reap/unmarked")"; then ok "stop-test-services: a service without the mark is left alone"; else no "stop-test-services: a service without the mark is left alone"; fi
if alive "$parented"; then ok "stop-test-services: a test service whose test is still running is left alone"; else no "stop-test-services: a test service whose test is still running is left alone"; fi
if echo "$reaped" | grep -q "stopped 1 "; then ok "stop-test-services: it says how many it stopped"; else no "stop-test-services: it says how many it stopped ($reaped)"; fi
kill "$(cat "$reap/orphan")" "$(cat "$reap/unmarked")" "$parented" 2>/dev/null; wait "$parented" 2>/dev/null
# an orphan whose binary was rebuilt since it started (the system then names its program "... (deleted)")
( LEDGER_STOP_WITH_STDIN=1 "$fake" 303 >/dev/null 2>&1 & echo $! > "$reap/rebuilt" )
sleep 0.3; rm -f "$fake"; cp "$(command -v sleep)" "$fake"
"$st" --binary "$fake" >/dev/null 2>&1
if ! alive "$(cat "$reap/rebuilt")"; then ok "stop-test-services: an orphan whose binary was rebuilt since is stopped too"; else no "stop-test-services: an orphan whose binary was rebuilt since is stopped too"; kill "$(cat "$reap/rebuilt")" 2>/dev/null; fi

db="$root/scripts/dev-db"
if ! docker info >/dev/null 2>&1; then
  no "the development database tests need Docker, and Docker does not answer"
else
  export LEDGER_DEV_DIR="$tmp/dev" LEDGER_DEV_DB_NAME="ledger-dev-db-test-$$"
  export LEDGER_DEV_DB_PORT="$("$fp")"
  envfile="$LEDGER_DEV_DIR/db.env"
  cleanup() { docker rm -f -v "$LEDGER_DEV_DB_NAME" >/dev/null 2>&1; rm -rf "$tmp"; }
  trap cleanup EXIT

  expect_refused "dev-db: status says so when nothing runs" "not running" "$db" status
  up_out="$("$db" up 2>&1)"; up_code=$?
  if [ $up_code -eq 0 ]; then ok "dev-db: up starts the database"; else no "dev-db: up starts the database ($(echo "$up_out" | tail -1))"; fi
  if [ -f "$envfile" ] && [ "$(stat -c %a "$envfile")" = 600 ]; then ok "dev-db: the settings file is readable by its owner only"; else no "dev-db: the settings file is readable by its owner only"; fi
  value() { grep -E "^$1=" "$envfile" 2>/dev/null | head -1 | cut -d= -f2-; }
  missing=""
  for name in LEDGER_DB_HOST LEDGER_DB_PORT LEDGER_DB_ADMIN_USER LEDGER_DB_ADMIN_PASSWORD LEDGER_DB_OWNER_USER LEDGER_DB_OWNER_PASSWORD LEDGER_DB_APP_USER LEDGER_DB_APP_PASSWORD; do
    [ -n "$(value $name)" ] || missing="$missing $name"
  done
  if [ -z "$missing" ]; then ok "dev-db: the settings file names the host, the port and the three roles"; else no "dev-db: the settings file lacks$missing"; fi
  leaked=0
  for name in LEDGER_DB_ADMIN_PASSWORD LEDGER_DB_OWNER_PASSWORD LEDGER_DB_APP_PASSWORD; do
    secret="$(value $name)"; [ ${#secret} -ge 20 ] || leaked=1
    if [ -n "$secret" ] && echo "$up_out" | grep -qF -- "$secret"; then leaked=1; fi
  done
  if [ $leaked -eq 0 ]; then ok "dev-db: each password is long, and none is shown"; else no "dev-db: each password is long, and none is shown"; fi
  if [ "$(value LEDGER_DB_OWNER_PASSWORD)" != "$(value LEDGER_DB_APP_PASSWORD)" ] && [ "$(value LEDGER_DB_ADMIN_PASSWORD)" != "$(value LEDGER_DB_APP_PASSWORD)" ]; then ok "dev-db: each role has its own password"; else no "dev-db: each role has its own password"; fi
  ports="$(docker port "$LEDGER_DEV_DB_NAME" 2>/dev/null)"
  if [ -n "$ports" ] && ! echo "$ports" | grep -vq '127\.0\.0\.1:'; then ok "dev-db: it listens on this machine only"; else no "dev-db: it listens on this machine only ($ports)"; fi
  # From this machine, the database asks every role for a password before anything else. The probe opens a
  # connection as the role and reads the server's first answer: 10 means "prove who you are", 0 means "come in".
  first_answer() {
    python3 -I "$root/scripts/tests/first_answer.py" "$LEDGER_DEV_DB_PORT" "$1" 2>&1
  }
  if [ "$(first_answer ledger_app)" = 10 ] && [ "$(first_answer ledger_owner)" = 10 ] && [ "$(first_answer postgres)" = 10 ]; then ok "dev-db: from this machine, every role is asked for its password"; else no "dev-db: from this machine, every role is asked for its password ($(first_answer ledger_app))"; fi
  # Each role signs in with its own password, and is who it should be. The client runs inside the container but
  # connects to the container's outer address: the image trusts its own loopback address without a password, so
  # a test through that address would prove nothing.
  address="$(docker exec "$LEDGER_DEV_DB_NAME" hostname -i 2>/dev/null | awk '{print $1}')"
  ask() { # role name prefix, SQL
    docker exec -e PGPASSWORD="$(value "LEDGER_DB_$1_PASSWORD")" "$LEDGER_DEV_DB_NAME" \
      psql -h "$address" -U "$(value "LEDGER_DB_$1_USER")" -d postgres -At -c "$2" 2>&1
  }
  if [ "$(ask OWNER 'select current_user')" = ledger_owner ] && [ "$(ask APP 'select current_user')" = ledger_app ]; then ok "dev-db: the owner and the service role sign in with their passwords"; else no "dev-db: the owner and the service role sign in with their passwords"; fi
  if [ "$(ask APP "select rolsuper::text || rolcreatedb::text || rolcreaterole::text from pg_roles where rolname = 'ledger_app'")" = falsefalsefalse ]; then ok "dev-db: the service role has no special rights"; else no "dev-db: the service role has no special rights"; fi
  if [ "$(ask ADMIN "select pg_get_userbyid(datdba) from pg_database where datname = 'ledger'")" = ledger_owner ]; then ok "dev-db: the ledger's own database is there, and its owner's"; else no "dev-db: the ledger's own database is there, and its owner's"; fi
  if [ "$(ask ADMIN 'show server_version_num' | cut -c1-2)" = 18 ]; then ok "dev-db: the database is PostgreSQL 18"; else no "dev-db: the database is PostgreSQL 18"; fi
  if [ "$(ask ADMIN 'show max_connections')" -ge 400 ] 2>/dev/null; then ok "dev-db: it takes enough connections for tests that run side by side"; else no "dev-db: it takes enough connections for tests that run side by side ($(ask ADMIN 'show max_connections'))"; fi
  # PostgreSQL keeps statistics of every database in shared memory; a run of deliberate breaks makes hundreds of test
  # databases, and the container's default 64 MB filled up (M2, task 4)
  shm_kb="$(docker exec "$LEDGER_DEV_DB_NAME" df -k --output=size /dev/shm 2>/dev/null | tail -1 | tr -d ' ')"
  if [ "${shm_kb:-0}" -ge 1048576 ] 2>/dev/null; then ok "dev-db: its shared memory holds many test databases"; else no "dev-db: its shared memory holds many test databases (${shm_kb:-?} kB)"; fi
  guess="$(printf 'not-%s' the-right-one)"
  wrong="$(docker exec -e PGPASSWORD="$guess" "$LEDGER_DEV_DB_NAME" psql -h "$address" -U ledger_app -d postgres -At -c 'select 1' 2>&1)"
  if echo "$wrong" | grep -q 'authentication failed'; then ok "dev-db: a wrong password is refused"; else no "dev-db: a wrong password is refused ($wrong)"; fi
  before="$(sha256sum < "$envfile" 2>/dev/null)"
  again="$("$db" up 2>&1)"
  if [ "$(sha256sum < "$envfile")" = "$before" ] && echo "$again" | grep -q "already running"; then ok "dev-db: up a second time changes nothing"; else no "dev-db: up a second time changes nothing ($again)"; fi
  expect_accepted "dev-db: status says it runs" "$db" status
  expect_accepted "dev-db: down stops it" "$db" down
  expect_refused "dev-db: after down nothing runs" "not running" "$db" status
  if [ -s "$envfile" ] && [ "$(sha256sum < "$envfile")" = "$before" ]; then ok "dev-db: down keeps the settings, so the next up uses the same passwords"; else no "dev-db: down keeps the settings, so the next up uses the same passwords"; fi
  expect_refused "dev-db: an unknown word is refused with the usage" "usage: scripts/dev-db" "$db" sideways

  # BLD-021 (M8): a stranger copies the README's lines. They ran on no machine but ours: the settings were never read,
  # and nothing made the database. The lines are taken from the README as printed; the port is a free one, and `cargo`
  # does nothing here, since the check has built the programs already.
  first="$tmp/first"; mkdir -p "$first/bin"; ln -s "$root/scripts" "$first/scripts"; ln -s "$root/target" "$first/target"
  printf '#!/bin/sh\nexit 0\n' > "$first/bin/cargo"; chmod +x "$first/bin/cargo"
  at="$("$fp")"
  { echo "shopt -s expand_aliases"
    awk '/^## Trying it/ { on = 1 } on && /^```/ { if (block) exit; block = 1; next } on && block' "$root/README.md" | sed "s/7460/$at/g"
    echo 'kill %1'; } > "$first/steps"
  wrong='"ok":false\|^ledgerd: [^s]\|not found\|No such file'
  # a stranger's environment has nothing of Ledger's: only the test's own name and port of the database, and the number of
  # parallel jobs that somebody with a small machine gives the build. Under its old name that number stopped the service.
  steps="$(cd "$first" && for v in $(compgen -e | grep '^LEDGER_' | grep -v '^LEDGER_DEV_DB_'); do unset "$v"; done
    LEDGER_BUILD_JOBS=2 PATH="$first/bin:$PATH" timeout 120 bash steps 2>&1)"
  "$db" down >/dev/null 2>&1
  if [ "$(wc -l < "$first/steps")" -gt 8 ] && ! echo "$steps" | grep -q "$wrong" \
     && echo "$steps" | tail -5 | grep '"account":"CASH"' | grep -q '"amount_minor":4000[^0-9]'; then
    ok "BLD-021 the README's first steps run as they are printed"
  else no "BLD-021 the README's first steps run as they are printed ($(echo "$steps" | grep "$wrong" | head -1 | cut -c1-200))"; fi
fi
if git -C "$root" check-ignore -q .dev/db.env; then ok "dev-db: git ignores the settings file"; else no "dev-db: git ignores the settings file"; fi

# ---------------------------------------------------------------- a fresh clone: no script needs a .dev that nothing made

# a clone with nothing beside what git has; its Docker answers, and starts nothing
fresh="$tmp/fresh"; mkdir -p "$fresh/bin" "$fresh/clone"
( cd "$root" && git ls-files -z scripts | xargs -0 tar cf - ) | tar xf - -C "$fresh/clone"
git -C "$fresh/clone" init -q
printf '#!/bin/sh\n[ "$1" != run ]\n' > "$fresh/bin/docker"; chmod +x "$fresh/bin/docker"
echo "a backup" > "$fresh/shop.dump"; ( cd "$fresh" && sha256sum shop.dump > shop.dump.sha256 )
said="$( cd "$fresh/clone" && PATH="$fresh/bin:$PATH" scripts/restore "$fresh/shop.dump" fresh-one 2>&1 )"
if echo "$said" | grep -q "the server did not start" && [ "$(stat -c %a "$fresh/clone/.dev" 2>/dev/null)" = 700 ] &&
   [ "$(stat -c %a "$fresh/clone/.dev/fresh-one.env" 2>/dev/null)" = 600 ]; then
  ok "restore: from a fresh clone it makes .dev, its owner's only, and goes on to the server"
else no "restore: from a fresh clone it makes .dev, its owner's only, and goes on to the server ($said)"; fi
# a backup is its owner's only from its first byte, whatever the caller's umask and whatever stood there before
printf 'LEDGER_DB_OWNER_USER=o\nLEDGER_DB_OWNER_PASSWORD=p\n' > "$fresh/clone/.dev/db.env"
printf '#!/bin/sh\necho dumped; stat -c %%a "$PARTIAL" >> "$SEEN"; exit "$ENDS"\n' > "$fresh/bin/docker"
backup_as() { # how pg_dump ends
  ( umask 022; cd "$fresh/clone" && PATH="$fresh/bin:$PATH" PARTIAL="$fresh/b.dump.partial" SEEN="$fresh/seen" ENDS="$1" scripts/backup "$fresh/b.dump" >/dev/null 2>&1 )
}
( umask 022; echo old > "$fresh/b.dump"; echo old > "$fresh/b.dump.sha256"; echo old > "$fresh/b.dump.partial" ); : > "$fresh/seen"
if backup_as 0 && [ "$(cat "$fresh/seen")" = 600 ] && [ "$(stat -c %a "$fresh/b.dump" "$fresh/b.dump.sha256" | sort -u)" = 600 ] && grep -q dumped "$fresh/b.dump"; then
  ok "backup: the file, its SHA-256 and the part being written are their owner's only"
else no "backup: the file, its SHA-256 and the part being written are their owner's only ($(cat "$fresh/seen"), $(stat -c %a "$fresh/b.dump" "$fresh/b.dump.sha256" | tr '\n' ' '))"; fi
: > "$fresh/seen"
if ! backup_as 1 && [ "$(cat "$fresh/seen")" = 600 ] && [ ! -e "$fresh/b.dump.partial" ]; then ok "backup: stopped half-way it leaves no part behind, and nobody else could read it"
else no "backup: stopped half-way it leaves no part behind, and nobody else could read it"; fi
# every script that writes a file into .dev makes the folder
lacking="$(grep -lE '(>|settings=).*"?\$(root|dir)/?(\.dev/)?' "$root"/scripts/* 2>/dev/null | while read -r one; do
  grep -qE '(> "\$root/\.dev/|settings="\$root/\.dev/\$name)' "$one" && ! grep -q 'mkdir -p "\$root/.dev"' "$one" && basename "$one"; done)"
if [ -z "$lacking" ]; then ok "every script that writes into .dev makes the folder"; else no "every script that writes into .dev makes the folder ($lacking)"; fi

# ---------------------------------------------------------------- BLD-012: every break still has its text

anchors="$root/scripts/check-break-anchors"
# a break script as the milestones write them: variables for files, and breaks over two or three lines
breakfix="$tmp/breaks"; mkdir -p "$breakfix/src"
printf 'fn one() {\n    let total = a + b;\n}\nfn two() {\n    let total = a + b;\n}\nconst GROUP: &str = "access";\n' > "$breakfix/src/lib.rs"
cat > "$breakfix/live-mutations.sh" <<EOF
G=$breakfix/src/lib.rs
H=$breakfix/src
breaks "the group is another" \$G \\
  'const GROUP: &str = "access";' 'const GROUP: &str = "master-data";'
breaks "a function is gone" \$H/lib.rs \\
  'fn one() {' \\
  'fn none() {'
EOF
cat > "$breakfix/gone-mutations.sh" <<EOF
G=$breakfix/src/lib.rs
breaks "a line that was changed since" \$G \\
  'let sum = a + b;' 'let sum = a - b;'
EOF
cat > "$breakfix/twice-mutations.sh" <<EOF
G=$breakfix/src/lib.rs
breaks "a line that is there twice" \$G \\
  'let total = a + b;' 'let total = a - b;'
EOF
cat > "$breakfix/old-mutations.sh" <<EOF
src=$breakfix/src/lib.rs
breaks() { # description, the line as it is, the line broken
  local what="\$1" from="\$2" to="\$3" failed
}
breaks "the older form, whose file is the script's src" \\
  'fn two() {' 'fn twice() {'
EOF
expect_accepted "BLD-012 every break of every script finds its text once, in the repository as it is" "$anchors"
expect_accepted "BLD-012 the older form of a break, without a file, reads the script's src" "$anchors" "$breakfix/old-mutations.sh"
expect_accepted "BLD-012 files named by variables, a folder and a break over three lines are read" "$anchors" "$breakfix/live-mutations.sh"
expect_refused "BLD-012 a break whose text is gone is named" "a line that was changed since.*not found" "$anchors" "$breakfix/gone-mutations.sh"
expect_refused "BLD-012 a break whose text is on two lines is named" "a line that is there twice.*2 lines" "$anchors" "$breakfix/twice-mutations.sh"
out="$("$anchors" "$breakfix/gone-mutations.sh" "$breakfix/twice-mutations.sh" 2>&1)"
if [ "$(echo "$out" | grep -cE 'not found|2 lines')" = 2 ]; then ok "BLD-012 every stale break is named, not only the first"; else no "BLD-012 every stale break is named, not only the first ($out)"; fi

# a break may change two places of its file (`breaks WHAT FILE TEXT BROKEN TEXT2 BROKEN2`): its script refuses to run it
# when either text is not there exactly once, so the check reads both (M8, task 5c found two whose second place had gone)
cat > "$breakfix/twoplaces-mutations.sh" <<EOF
breaks() { # description, file, the text as it is, the text broken, a second text and its break
  local what="\$1" src="\$2" from="\$3" to="\$4" from2="\${5-}" to2="\${6-}" out failed
}
G=$breakfix/src/lib.rs
breaks "two places, both there" \$G \\
  'fn one() {' 'fn none() {' \\
  'const GROUP: &str = "access";' 'const GROUP: &str = "none";'
EOF
cat > "$breakfix/secondgone-mutations.sh" <<EOF
breaks() { # description, file, the text as it is, the text broken, a second text and its break
  local what="\$1" src="\$2" from="\$3" to="\$4" from2="\${5-}" to2="\${6-}" out failed
}
G=$breakfix/src/lib.rs
breaks "a second place that was changed since" \$G \\
  'fn one() {' 'fn none() {' \\
  'let sum = a + b;' 'let sum = a - b;'
EOF
expect_accepted "BLD-012 a break of two places is accepted when both are there once" "$anchors" "$breakfix/twoplaces-mutations.sh"
expect_refused "BLD-012 a break whose second place is gone is named" "a second place that was changed since.*not found" "$anchors" "$breakfix/secondgone-mutations.sh"

# a script whose breaks end with the tests to run (`breaks WHAT FILE TEXT BROKEN TESTS`): the tests are not a text
cat > "$breakfix/withtests-mutations.sh" <<EOF
breaks() { # description, file, the text as it is, the text broken, the tests
  local what="\$1" src="\$2" from="\$3" to="\$4" tests="\$5" out failed
}
G=$breakfix/src/lib.rs
breaks "a break followed by its tests" \$G \\
  'fn one() {' 'fn none() {' \\
  '-p ledger-gate --test nightly'
EOF
expect_accepted "BLD-012 the tests a break names after its texts are not read as a text" "$anchors" "$breakfix/withtests-mutations.sh"

# ---------------------------------------------------------------- BLD-013: a break on a migration changes what runs
# a break on a function that a later migration replaces changes nothing the database runs (M5, task 1c)
livefix="$tmp/live"; mkdir -p "$livefix/migrations"
printf 'create function kernel.f(x int) returns int\nlanguage plpgsql\nas $$\nbegin\n  return x + 1;\nend;\n$$;\n\ncreate table kernel.t (n int check (n > 0));\n' \
  > "$livefix/migrations/0001_first.sql"
printf 'create or replace function kernel.f(x int) returns int\nlanguage plpgsql\nas $$\nbegin\n  return x + 2;\nend;\n$$;\n' \
  > "$livefix/migrations/0002_second.sql"
cat > "$livefix/replaced-mutations.sh" <<EOF
M=$livefix/migrations/0001_first.sql
breaks "f adds one" \$M \\
  'return x + 1;' 'return x - 1;'
EOF
cat > "$livefix/inforce-mutations.sh" <<EOF
M=$livefix/migrations/0002_second.sql
breaks "f adds two" \$M \\
  'return x + 2;' 'return x - 2;'
EOF
cat > "$livefix/table-mutations.sh" <<EOF
M=$livefix/migrations/0001_first.sql
breaks "a count above zero" \$M \\
  'check (n > 0)' 'check (true)'
EOF
expect_refused "BLD-013 a break on a function a later migration replaces is named, with both files" \
  "f adds one.*kernel\.f in .*0001_first\.sql is replaced by .*0002_second\.sql" "$anchors" "$livefix/replaced-mutations.sh"
expect_accepted "BLD-013 a break on the definition in force is accepted" "$anchors" "$livefix/inforce-mutations.sh"
expect_accepted "BLD-013 a break on a line outside any function is accepted" "$anchors" "$livefix/table-mutations.sh"

# ---------------------------------------------------------------- BLD-016: a break on a view changes what runs
# a break on a view that a later migration replaces changes nothing the database runs (M7, task 5c found seven)
viewfix="$tmp/views"; mkdir -p "$viewfix/migrations"
printf 'create view reporting.v with (security_barrier) as\n  select n,\n         n + 1 as more\n    from kernel.t\n   where n > 0;\n\ncreate table kernel.u (m int check (m > 0));\n\ncreate view reporting.w as\n  select m from kernel.u;\n' \
  > "$viewfix/migrations/0001_first.sql"
printf 'create or replace view reporting.v with (security_barrier) as\n  select n,\n         n + 1 as more,\n         n + 2 as most\n    from kernel.t\n   where n > 0;\n' \
  > "$viewfix/migrations/0002_second.sql"
cat > "$viewfix/replaced-mutations.sh" <<EOF
M=$viewfix/migrations/0001_first.sql
breaks "v keeps only what is above zero" \$M \\
  '   where n > 0;' '   where true;'
EOF
cat > "$viewfix/inforce-mutations.sh" <<EOF
M=$viewfix/migrations/0002_second.sql
breaks "v keeps only what is above zero" \$M \\
  '   where n > 0;' '   where true;'
EOF
cat > "$viewfix/other-mutations.sh" <<EOF
M=$viewfix/migrations/0001_first.sql
breaks "a count above zero, after the view" \$M \\
  'check (m > 0)' 'check (true)'
breaks "a view no later migration replaces" \$M \\
  '  select m from kernel.u;' '  select -m from kernel.u;'
EOF
expect_refused "BLD-016 a break on a view a later migration replaces is named, with both files" \
  "v keeps only what is above zero.*reporting\.v in .*0001_first\.sql is replaced by .*0002_second\.sql" "$anchors" "$viewfix/replaced-mutations.sh"
expect_accepted "BLD-016 a break on the view in force is accepted" "$anchors" "$viewfix/inforce-mutations.sh"
expect_accepted "BLD-016 a break after a view's end, and one on a view never replaced, are accepted" "$anchors" "$viewfix/other-mutations.sh"

# ---------------------------------------------------------------- BLD-023: a break on a trigger, an index, a constraint
# one that a later migration drops changes nothing that runs. The trigger on the events was made anew, and the break of the first
# one went unnoticed until its series ran (M8)
madefix="$tmp/made"; mkdir -p "$madefix/migrations"
cat > "$madefix/migrations/0001_first.sql" <<'EOF'
create table kernel.t (
  n int check (n > 0),
  m int check (m > 0),
  constraint both_small check (n + m < 100)
);
create trigger t_kept before update or delete on kernel.t
  for each statement execute function kernel.no();
create trigger t_stays before truncate on kernel.t for each statement execute function kernel.no();
create trigger t_kept before update or delete on kernel.u for each statement execute function kernel.no();
create unique index t_once on kernel.t (n);
create index t_by_m on kernel.t (m);
EOF
cat > "$madefix/migrations/0002_second.sql" <<'EOF'
drop trigger t_kept on kernel.t;
create trigger t_kept before delete on kernel.t for each statement execute function kernel.no();
drop index kernel.t_once;
alter table kernel.t drop constraint t_n_check, drop constraint both_small;
-- drop trigger t_stays on kernel.t; drop index t_by_m; only spoken of
alter table kernel.t disable trigger t_stays;
alter table kernel.t enable trigger t_stays;
EOF
one_break() { # script, migration, description, the text as it is, the text broken
  printf 'breaks "%s" %s \\\n  "%s" "%s"\n' "$3" "$madefix/migrations/$2" "$4" "$5" > "$madefix/$1-mutations.sh"
}
one_break trigger 0001_first.sql "the rows may be updated" "t_kept before update or delete on kernel.t" "t_kept before delete on kernel.t"
one_break index 0001_first.sql "n may come twice" "create unique index t_once" "create index t_once"
one_break column 0001_first.sql "n may be zero" "n int check (n > 0)" "n int"
one_break constraint 0001_first.sql "both may be large" "check (n + m < 100)" "check (true)"
for made in "trigger|the rows may be updated|trigger t_kept on kernel.t" "index|n may come twice|index t_once" \
  "column|n may be zero|constraint t_n_check of kernel.t" "constraint|both may be large|constraint both_small of kernel.t"; do
  IFS='|' read -r script what thing <<<"$made"
  expect_refused "BLD-023 a break on what a later migration drops is named, with both files ($script)" \
    "$what.*$thing in .*0001_first\.sql is dropped by .*0002_second\.sql" "$anchors" "$madefix/$script-mutations.sh"
done
one_break anew 0002_second.sql "the rows may go" "create trigger t_kept before delete on" "create trigger t_kept before truncate on"
one_break other-table 0001_first.sql "the rows of u may be updated" "before update or delete on kernel.u" "before delete on kernel.u"
one_break switched 0001_first.sql "the table may be emptied" "create trigger t_stays before truncate" "create trigger t_stays before update"
one_break other-column 0001_first.sql "m may be zero" "m int check (m > 0)" "m int"
one_break spoken-of 0001_first.sql "m has no index" "create index t_by_m" "create index t_by_n"
for script in anew other-table switched other-column spoken-of; do
  expect_accepted "BLD-023 a break on what is in force is accepted ($script)" "$anchors" "$madefix/$script-mutations.sh"
done

# ---------------------------------------------------------------- BLD-024: a break on code that only the tests have
# the line had moved to another crate, and a helper of the unit tests kept its words: the break changed only that (M8)
testfix="$tmp/behind"; mkdir -p "$testfix"
cat > "$testfix/lib.rs" <<'EOF'
fn before() -> u8 {
    1
}

#[cfg(test)]
use crate::only_for_tests;

fn between() -> u8 {
    2
}

impl T {
    #[cfg(test)]
    fn helper() -> u8 {
        3
    }

    fn method() -> u8 {
        4
    }
}

#[cfg(test)]
#[allow(clippy::all)]
mod tests {
    fn day() -> u8 {
        5
    }
}

fn after() -> u8 {
    6
}
EOF
rust_break() { printf 'breaks "%s" %s \\\n  "%s" "%s"\n' "$1" "$testfix/lib.rs" "$2" "$3" > "$testfix/$1-mutations.sh"; }
rust_break import "use crate::only_for_tests;" "use crate::other;"
rust_break helper "        3" "        0"
rust_break module "        5" "        0"
for script in import helper module; do
  expect_refused "BLD-024 a break behind #[cfg(test)] is named ($script)" \
    "$script.*lib\.rs stands behind #\[cfg\(test\)\]" "$anchors" "$testfix/$script-mutations.sh"
done
rust_break before "    1" "    0"
rust_break between "    2" "    0"
rust_break method "        4" "        0"
rust_break after "    6" "    0"
for script in before between method after; do
  expect_accepted "BLD-024 a break on the program is accepted ($script)" "$anchors" "$testfix/$script-mutations.sh"
done

# ---------------------------------------------------------------- BLD-020: a failed build is no caught break
# broken code that does not build proves nothing: one break of M7 had counted as caught for it (M8)
unbuilt="$tmp/unbuilt"; mkdir -p "$unbuilt"
cat > "$unbuilt/whole-mutations.sh" <<'EOF'
run_tests() {
  if ! scripts/capped cargo build -q -p tql >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p tql --no-fail-fast 2>&1
}
run_install() {
  if ! scripts/capped cargo build --release --quiet -p ledgerd -p tql >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/tests/install_test.sh 2>&1 | grep -E '^FAIL '
}
breaks() { # description, file, the text as it is, the text broken
  local what="$1" src="$2" from="$3" to="$4" out failed
  out="$(run_tests)"
  if grep -qE '^(NOBUILD|error: could not compile)' <<<"$out"; then echo "NOT RUN  $what (the broken code does not build)"; missed=$((missed+1)); return; fi
  failed="$(printf '%s\n' "$out" | grep -E '^test .* FAILED$')"
}
if run_tests | grep -qE '^(test .* FAILED$|NOBUILD|error: could not compile)'; then echo "NOT RESTORED"; exit 3; fi
EOF
without() { grep -vF -- "$2" "$unbuilt/whole-mutations.sh" > "$unbuilt/$1-mutations.sh"; }
instead() { FROM="$2" TO="$3" perl -0pe 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$unbuilt/whole-mutations.sh" > "$unbuilt/$1-mutations.sh"; }
without no-rule 'NOT RUN  $what (the broken code does not build)'
instead not-counted 'missed=$((missed+1)); return; fi' 'return; fi'
instead as-a-test 'then echo "NOBUILD"; return; fi' 'then echo "FAIL the build"; return; fi'
instead unlooked 'if ! scripts/capped cargo build -q -p tql >/dev/null 2>&1; then echo "NOBUILD"; return; fi' 'scripts/capped cargo build -q -p tql >/dev/null 2>&1'
without install 'cargo build --release'
instead last-look "'^(test .* FAILED\$|NOBUILD|error: could not compile)'" "'^test .* FAILED\$'"
expect_accepted "BLD-020 a break script with the whole rule is accepted" "$anchors" "$unbuilt/whole-mutations.sh"
# BLD-029: a script built all test programs of a crate for each break and ran two (M8)
one='scripts/capped cargo test -p tql --no-fail-fast 2>&1'
instead every-test 'scripts/capped cargo build -q -p tql >' 'scripts/capped cargo build -q --tests -p ledgerd >'
instead whole-crate "$one" 'scripts/capped cargo test -p ledger-gate -p tql --no-fail-fast 2>&1'
instead words-only "$one" 'scripts/capped cargo test -p ledger-gate --no-fail-fast -- a_word 2>&1'
instead named "$one" 'scripts/capped cargo test -p ledger-gate --test items --lib --no-fail-fast 2>&1'
# ways to say all of them without a word of it: found by a second reader of the first version
instead by-default "$one" 'scripts/capped cargo test ${TESTS:--p ledger-gate -p ledgerd} --no-fail-fast 2>&1'
instead no-crate "$one" 'scripts/capped cargo test --no-fail-fast 2>&1'
instead all-crates "$one" 'scripts/capped cargo test --all --no-fail-fast 2>&1'
instead a-star "$one" "scripts/capped cargo test -p ledger-gate --test '*' --no-fail-fast 2>&1"
instead with-equals "$one" 'scripts/capped cargo test --package=ledger-gate --no-fail-fast 2>&1'
instead default-named "$one" 'scripts/capped cargo test ${TESTS:--p ledger-gate --test items} --no-fail-fast 2>&1'
for wide in every-test whole-crate words-only by-default no-crate all-crates a-star with-equals; do
  expect_refused "BLD-029 a break script that builds more than it runs is named ($wide)" "$wide-mutations.sh: it builds more test programs than it runs" "$anchors" "$unbuilt/$wide-mutations.sh"
done
for exact in named default-named; do
  expect_accepted "BLD-029 a break script that names its test programs is accepted ($exact)" "$anchors" "$unbuilt/$exact-mutations.sh"
done
expect_refused "BLD-020 a break script without the rule is named" "no-rule-mutations.sh: a break that does not build is not counted as not run" "$anchors" "$unbuilt/no-rule-mutations.sh"
expect_refused "BLD-020 one that says it and does not count it is named" "not-counted-mutations.sh: a break that does not build is not counted" "$anchors" "$unbuilt/not-counted-mutations.sh"
expect_refused "BLD-020 one that writes a failed build as a failed test is named" "as-a-test-mutations.sh: a failed build is written as a failed test" "$anchors" "$unbuilt/as-a-test-mutations.sh"
expect_refused "BLD-020 a build nobody looks at is named" "unlooked-mutations.sh: nobody looks whether this builds: .*-p tql" "$anchors" "$unbuilt/unlooked-mutations.sh"
expect_refused "BLD-020 an install whose release nobody looks at is named" "install-mutations.sh: run_install shows a break by an install" "$anchors" "$unbuilt/install-mutations.sh"
expect_refused "BLD-020 a last look that takes code that does not build for restored is named" "last-look-mutations.sh: code that does not build would pass as restored" "$anchors" "$unbuilt/last-look-mutations.sh"
printf 'breaks() {\n  local what="$1" src="$2" from="$3" to="$4" failed\n  failed="$(scripts/tests/tools_test.sh)"\n}\n' > "$unbuilt/builds-nothing-mutations.sh"
expect_accepted "BLD-020 a break script that builds nothing needs no such rule" "$anchors" "$unbuilt/builds-nothing-mutations.sh"

# ---------------------------------------------------------------- BLD-022: a day still to come in a test
expect_accepted "BLD-022 the check for days still to come passes its own cases" "$root/scripts/tests/test_dates_test.sh"

# ---------------------------------------------------------------- BLD-026: what the guard tests leave behind
mkdir "$tmp/whole" "$tmp/stopped"
TMPDIR="$tmp/whole" "$root/scripts/tests/guard_test.sh" >/dev/null 2>&1
left="$(ls -A "$tmp/whole" | wc -l)"
if [ "$left" = 0 ]; then ok "BLD-026 the guard tests leave nothing in the temporary folder"; else no "BLD-026 the guard tests leave nothing in the temporary folder ($left are left)"; fi
TMPDIR="$tmp/stopped" "$root/scripts/tests/guard_test.sh" >/dev/null 2>&1 & guard=$!
for _ in $(seq 1 100); do [ -n "$(ls -A "$tmp/stopped")" ] && break; sleep 0.1; done
sleep 1; made="$(ls -A "$tmp/stopped" | wc -l)"; kill -TERM $guard 2>/dev/null; wait $guard 2>/dev/null; left="$(ls -A "$tmp/stopped" | wc -l)"
if [ "$made" -gt 0 ] && [ "$left" = 0 ]; then ok "BLD-026 nor when they are stopped half-way"; else no "BLD-026 nor when they are stopped half-way ($made were there, $left are left)"; fi

# ---------------------------------------------------------------- BLD-027: breaks run again by the tests of last time
expect_accepted "BLD-027 the run of breaks caught before passes its own cases" "$root/scripts/tests/break_again_test.sh"
expect_accepted "BLD-030 the look at the packs passes its own cases" "$root/scripts/tests/packs_test.sh"
expect_accepted "BLD-031 the look at the packs that breaks change passes its own cases" "$root/scripts/tests/read_packs_test.sh"
expect_accepted "BLD-032 the look at the SQL that breaks write passes its own cases" env LEDGER_DEV_DB_NAME="$developers" "$root/scripts/tests/broken_sql_test.sh"

echo "tool tests: $pass passed, $fail failed"
[ $fail -eq 0 ]
