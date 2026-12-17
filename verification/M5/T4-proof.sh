#!/usr/bin/env bash
# The proof end to end of M5's task 4, through `tql` and the real service: a field added to items, a record with it,
# renamed, retired, restored; `tql describe` and `tql`'s own flags show each change at once.
#   . .dev/local.env && scripts/dev-db up && scripts/capped cargo build
#   verification/M5/T4-proof.sh
# No credential is printed: it is in a file only its owner can read.
set -u
cd "$(dirname "$0")/../.."
BIN=target/debug
DB=ledger_t4_proof
WORK="$(mktemp -d)"
chmod 700 "$WORK"
step() { printf '\n### %s\n' "$*"; }
fail() { echo "FAILED: $*"; exit 1; }
# a command and what it answered; its exit code must be the one expected
expect() {
  local want="$1"; shift
  printf '$ tql %s\n' "$*"
  "$BIN/tql" "$@" > "$WORK/out" 2>&1
  local got=$?
  sed 's/^/  /' "$WORK/out"
  [ "$got" = "$want" ] || fail "tql $*: exit $got, not $want"
  echo "  (exit $got, as expected)"
}

if docker exec ledger-dev-db psql -U postgres -Atc "select 1 from pg_database where datname = '$DB'" | grep -q 1; then
  fail "a database '$DB' is already there: not touched; drop it first"
fi
set -a; . .dev/db.env; set +a            # the database settings, into this shell only; nothing is printed
export LEDGER_DB_NAME=$DB
PORT="$(scripts/free-port)"
export LEDGER_URL="http://127.0.0.1:$PORT"
SERVICE=""
tidy() {
  [ -n "$SERVICE" ] && kill -TERM "$SERVICE" 2>/dev/null && wait "$SERVICE" 2>/dev/null
  docker exec ledger-dev-db psql -U postgres -qc "drop database if exists $DB with (force)"
  rm -rf "$WORK"
  echo "tidied: the service stopped; the database and the credential file are gone"
}
trap tidy EXIT

step "A business, and the service"
docker exec ledger-dev-db psql -U postgres -qc "create database $DB owner ledger_owner"
"$BIN/ledgerd" migrate | tail -1
"$BIN/ledgerd" init --business "Bugis Shoes" --time-zone Asia/Singapore --credential-file "$WORK/owner.credential" > /dev/null
export LEDGER_CREDENTIAL_FILE="$WORK/owner.credential"
LEDGER_LISTEN="127.0.0.1:$PORT" "$BIN/ledgerd" serve > /dev/null 2>&1 &
SERVICE=$!
for _ in $(seq 100); do (exec 3<>"/dev/tcp/127.0.0.1/$PORT") 2>/dev/null && break; sleep 0.1; done

step "DIC-001: a field is added, and describe shows it at once"
expect 0 describe item.add
grep -q season "$WORK/out" && fail "season is described before it is added"
expect 0 field add --record-type item --name season --data-type choice --allowed-values SS26,AW26 --default SS26 --key t4-1
expect 0 describe item.add
grep -q season "$WORK/out" || fail "describe does not show season"
expect 0 field list --record-type item

step "DIC-006: a value outside the allowed ones; the default"
expect 4 item add --code SHOE --name "Black shoe" --variant sku=SHOE-38 --season XX99 --key t4-2
expect 0 item add --code SHOE --name "Black shoe" --variant sku=SHOE-38 --key t4-3
expect 0 record get --type item --code SHOE --output json
grep -q '"season": *"SS26"' "$WORK/out" || fail "the default SS26 was not applied"
expect 0 item update --code SHOE --season AW26 --key t4-4

step "DIC-002 and DIC-009: renamed; the old name points to the new one"
expect 0 field rename --record-type item --name season --new-name collection --key t4-5
expect 0 record get --type item --code SHOE --output json
grep -q '"collection": *"AW26"' "$WORK/out" || fail "the value is not read under the new name"
expect 0 describe item.update
grep -q collection "$WORK/out" || fail "describe does not show the new name"
expect 4 item update --json '{"code": "SHOE", "season": "SS26"}' --key t4-6
grep -q 'now called collection' "$WORK/out" || fail "the old name does not point to the new one"

step "DIC-002: retired, then restored"
expect 0 field retire --record-type item --name collection --key t4-7
expect 0 record get --type item --code SHOE --output json
grep -q '"retired_fields"' "$WORK/out" || fail "the retired value is not named as retired"
expect 4 item update --json '{"code": "SHOE", "collection": "SS26"}' --key t4-8
expect 0 field restore --record-type item --name collection --key t4-9
expect 0 item update --code SHOE --collection SS26 --key t4-10

step "DIC-003: a core field stays"
expect 2 field retire --record-type item --name name --key t4-11

step "The events of the fields"
expect 0 event list --output json
echo
echo "PROOF PASSED"
