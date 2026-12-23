#!/usr/bin/env bash
# Tests of the operator's commands on an install (M7, task 11a; design m7-shared-services.md, "Task 11a in detail";
# cases OPC-001 to 005, test-cases/phase-1-first-shop.md, section 11), on this machine, against a throwaway install
# of the test's own name, port and folders, removed at the end.
#   scripts/tests/ledgerd_test.sh
# Needs Docker (DOCKER_HOST as in .dev/local.env) and the Rust toolchain: the install builds the binaries. Run by
# hand, as install_test.sh is, with its evidence.
set -u
root="$(cd "$(dirname "$0")/../.." && pwd)"; cd "$root"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
pass=0; fail=0
ok() { echo "ok   $1"; pass=$((pass + 1)); }
no() { echo "FAIL $1"; fail=$((fail + 1)); }
check() { local name="$1"; shift; if "$@" >/dev/null 2>&1; then ok "$name"; else no "$name"; fi; }

name="t11a$$"
port="$(scripts/free-port)"
work="$(mktemp -d)"
export LEDGER_HOME="$work/installs"
bin="$work/bin"
folder="$LEDGER_HOME/$name"
service="ledger-$name"; db="ledger-$name-db"; network="ledger-$name"; volume="ledger-$name-db"
packs="$root/packs/reference"

# Docker as the script sees it: every call's arguments logged, then the real Docker
real_docker="$(command -v docker)"
mkdir -p "$work/shim"
printf '#!/bin/sh\nprintf "%%s\\n" "$*" >> "%s"\nexec "%s" "$@"\n' "$work/docker.log" "$real_docker" > "$work/shim/docker"
chmod +x "$work/shim/docker"
operator() { PATH="$work/shim:$PATH" scripts/ledgerd "$@"; }   # the script under test, its Docker logged
last_run() { grep -E '^run ' "$work/docker.log" | tail -1; }

cleanup() {
  docker rm -f -v "$service" "$db" >/dev/null 2>&1
  docker network rm "$network" >/dev/null 2>&1
  docker volume rm "$volume" >/dev/null 2>&1
  rm -rf "$work"
}
trap cleanup EXIT
tql_here() { ( set -a; . "$folder/tql.env"; set +a; "$bin/tql" "$@" ); }
events() { docker exec "$db" psql -U postgres -d ledger -tAc 'select count(*) from kernel.event' 2>/dev/null; }
mine() { docker ps -a --filter "network=$network" -q | wc -l; }   # containers on the install's network
said() { cat "$work/out" "$work/err" 2>/dev/null; }

# the install
if scripts/install --business "Operator Test Shoes" --time-zone Asia/Singapore --name "$name" --port "$port" \
  --bin "$bin" > "$work/install.out" 2>&1; then ok "the install ends well"
else no "the install ends well: $(tail -3 "$work/install.out")"; fi
image="$(docker inspect -f '{{.Config.Image}}' "$service" 2>/dev/null)"
for f in "$folder"/secrets/* "$folder/owner.credential"; do [ -f "$f" ] && { cat "$f"; echo; }; done |
  grep -v '^$' > "$work/secrets"
check "the install's secrets are known to the test" bash -c "[ \$(grep -c . $work/secrets) -ge 3 ]"
before="$(mine)"

# OPC-001: a pack in, up and out on an install
e0="$(events)"
operator --name "$name" pack install "$packs/ref-domain-1.0.toml" --dry-run > "$work/out" 2> "$work/err"
code=$?
[ "$code" = 0 ] && [ "$(events)" = "$e0" ] && ok "OPC-001 the dry run: exit 0, nothing written" \
  || no "OPC-001 the dry run: exit 0, nothing written (exit $code; $(said | tail -2))"
check "OPC-001 the run is locked: read-only, no capabilities, no new privileges, never pulled, removed after" \
  bash -c "r=\"\$(grep -E '^run ' $work/docker.log | tail -1)\"; for w in --rm --read-only '--cap-drop ALL' no-new-privileges '--pull never' '--network $network'; do case \"\$r\" in *\"\$w\"*) ;; *) exit 1 ;; esac; done"
check "OPC-001 the run is the service's own image" bash -c "[ -n '$image' ] && grep -E '^run ' $work/docker.log | tail -1 | grep -qF -- ' $image '"
check "OPC-001 the pack file alone, read-only, at /run/pack" \
  bash -c "grep -E '^run ' $work/docker.log | tail -1 | grep -qF -- '$packs/ref-domain-1.0.toml:/run/pack/ref-domain-1.0.toml:ro'"
check "OPC-001 the owner's password as a read-only file" \
  bash -c "grep -E '^run ' $work/docker.log | tail -1 | grep -qF -- '$folder/secrets/owner:/run/secrets/owner:ro'"
operator --name "$name" pack install "$packs/ref-domain-1.0.toml" > "$work/out" 2> "$work/err"; code=$?
[ "$code" = 0 ] && [ "$(events)" -gt "$e0" ] && ok "OPC-001 the install: exit 0, its events written" \
  || no "OPC-001 the install: exit 0, its events written (exit $code; $(said | tail -2))"
check "OPC-001 the running service names the pack at once" bash -c "$(declare -f tql_here); folder=$folder bin=$bin tql_here status --json | grep -q ref-domain"
operator --name "$name" pack list > "$work/out" 2> "$work/err"; code=$?
[ "$code" = 0 ] && grep -q 'ref-domain' "$work/out" && ok "OPC-001 the list names it" \
  || no "OPC-001 the list names it (exit $code)"
operator --name "$name" pack upgrade "$packs/ref-domain-1.1.toml" > "$work/out" 2> "$work/err"; code=$?
[ "$code" = 0 ] && ok "OPC-001 the upgrade to 1.1: exit 0" || no "OPC-001 the upgrade to 1.1: exit 0 (exit $code; $(said | tail -2))"

# OPC-002: a loosening pack refused on an install
operator --name "$name" pack install "$packs/ref-country-1.0.toml" > "$work/out" 2> "$work/err"; code=$?
[ "$code" = 0 ] && ok "OPC-002 the country pack installs" || no "OPC-002 the country pack installs (exit $code; $(said | tail -2))"
e0="$(events)"
operator --name "$name" pack install "$packs/ref-trade-loose-1.0.toml" > "$work/out" 2> "$work/err"; code=$?
[ "$code" = 4 ] && said | grep -q 'ref.country.journal.limit' && [ "$(events)" = "$e0" ] \
  && ok "OPC-002 the loosening pack: exit 4, naming the rule, nothing written" \
  || no "OPC-002 the loosening pack: exit 4, naming the rule, nothing written (exit $code; $(said | tail -2))"
# OPC-001's removal: a trade pack of its own rule, in and out (ref-domain stays: the country pack requires it)
operator --name "$name" pack install "$packs/ref-trade-1.0.toml" > "$work/out" 2> "$work/err"; code=$?
[ "$code" = 0 ] && ok "OPC-001 a trade pack of its own rule installs" || no "OPC-001 a trade pack of its own rule installs (exit $code; $(said | tail -2))"
operator --name "$name" pack remove ref-trade > "$work/out" 2> "$work/err"; code=$?
[ "$code" = 0 ] && ok "OPC-001 the removal: exit 0" || no "OPC-001 the removal: exit 0 (exit $code; $(said | tail -2))"

# OPC-003: the nightly checks on an install
for kind in verify reconcile; do
  operator --name "$name" job run "$kind" > "$work/out" 2> "$work/err"; code=$?
  [ "$code" = 0 ] && ok "OPC-003 job run $kind: exit 0" || no "OPC-003 job run $kind: exit 0 (exit $code; $(said | tail -2))"
done
check "OPC-003 a job is given the service's password, not the owner's" \
  bash -c "r=\"\$(grep -E '^run ' $work/docker.log | tail -1)\"; case \"\$r\" in *'$folder/secrets/app:/run/secrets/app:ro'*) ;; *) exit 1 ;; esac; case \"\$r\" in *secrets/owner*) exit 1 ;; esac"

# OPC-004: a lost owner's credential
cp "$folder/owner.credential" "$work/old.credential"
operator --name "$name" credential reset-owner > "$work/out" 2> "$work/err"; code=$?
[ "$code" = 0 ] && ok "OPC-004 reset-owner: exit 0" || no "OPC-004 reset-owner: exit 0 (exit $code; $(said | tail -2))"
check "OPC-004 a new credential in owner.credential, mode 600" \
  bash -c "! cmp -s $work/old.credential $folder/owner.credential && [ -s $folder/owner.credential ] && [ \"\$(stat -c %a $folder/owner.credential)\" = 600 ]"
check "OPC-004 the new credential works" bash -c "$(declare -f tql_here); folder=$folder bin=$bin tql_here status"
check "OPC-004 the old credential is refused" bash -c "( set -a; . $folder/tql.env; set +a; LEDGER_CREDENTIAL_FILE=$work/old.credential $bin/tql status ) && exit 1 || exit 0"
check "OPC-004 the new credential is not in the output" bash -c "! grep -qF -f $folder/owner.credential $work/out $work/err"

# every call of the script: no secret in its output or in what it gave Docker, and nothing left behind
check "no secret in any Docker argument" bash -c "! grep -qF -f $work/secrets $work/docker.log && ! grep -qF -f $folder/owner.credential $work/docker.log"
check "no password given as an environment value" bash -c "! grep -E '^run ' $work/docker.log | grep -qE 'PASSWORD=[^/]'"
check "no container of the script left behind" bash -c "[ \"\$(docker ps -a --filter network=$network -q | wc -l)\" = $before ]"

# OPC-005: what the script refuses
refused() {   # want, what, the script's arguments
  local want="$1" what="$2"; shift 2
  operator "$@" > "$work/out" 2> "$work/err"; local code=$?
  [ "$code" = "$want" ] && ok "OPC-005 $what: exit $want" || no "OPC-005 $what: exit $want (exit $code; $(said | tail -1))"
}
refused 64 "a name that is not an install's name" --name "a/b" pack list
refused 78 "a name with no install" --name "none$$" pack list
refused 64 "serve" --name "$name" serve
refused 64 "migrate" --name "$name" migrate
refused 64 "init" --name "$name" init
runs="$(grep -c '^run ' "$work/docker.log")"
refused 4 "a pack file that is not there" --name "$name" pack install "$work/no-such-pack.toml"
# refused by the script itself, before Docker: else Docker makes a folder of that name and ledgerd refuses that, also
# with 4 (found by the break run)
check "OPC-005 a pack file that is not there: the script's words, no Docker run, nothing made in its place" \
  bash -c "grep -q 'there is no pack file' $work/err && [ \"\$(grep -c '^run ' $work/docker.log)\" = $runs ] && [ ! -e $work/no-such-pack.toml ]"
runs="$(grep -c '^run ' "$work/docker.log")"
refused 64 "the caller's own --credential-file" --name "$name" credential reset-owner --credential-file "$work/x"
# by the script itself, before Docker: else ledgerd refuses the second file, also with 64 (found by the break run)
check "OPC-005 the caller's own --credential-file: the script's words, no Docker run" \
  bash -c "grep -q 'give it no file' $work/err && [ \"\$(grep -c '^run ' $work/docker.log)\" = $runs ]"
refused 64 "no command" --name "$name"
check "OPC-005 no container of the script left behind" bash -c "[ \"\$(docker ps -a --filter network=$network -q | wc -l)\" = $before ]"

scripts/install --remove "$name" --delete-the-record > "$work/remove.out" 2>&1
echo "ledgerd (operator): $pass passed, $fail failed"
[ "$fail" -eq 0 ]
