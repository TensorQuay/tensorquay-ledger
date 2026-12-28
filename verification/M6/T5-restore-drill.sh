#!/usr/bin/env bash
# OPS-001, the backup and restore drill (milestone M6, task 5; design m6-foundation-exit.md, section 10.2 and "Task 5 in
# detail"). A business runs a week of the shop; it is backed up and restored into a NEW PostgreSQL container with an
# empty data folder (the clean machine's stand-in, on this machine); there the chain verifies, the balances equal their
# entries, every balance and document equals what was backed up, and a new command follows the last event.
#
# Run from the root of the repository with the development database up and the programs built
# (scripts/capped cargo build -p ledgerd -p tql -p ledger-sim). It exits 0 when every check holds.
set -eu
root="$(git rev-parse --show-toplevel)"; cd "$root"
. .dev/local.env
set -a; . .dev/db.env; set +a
work="$(mktemp -d)"; drill=ledger-restore-drill; db=ledger_drill
# the development database of this folder, as scripts/dev-db names it: several folders may have one each; scripts/backup is told the same
dev="${LEDGER_DEV_DB_NAME:-ledger-dev-db}"; export LEDGER_DEV_DB_CONTAINER="$dev"
serve_pid=""
cleanup() {
  [ -n "$serve_pid" ] && kill "$serve_pid" 2>/dev/null || true
  scripts/restore --remove "$drill" >/dev/null 2>&1 || true
  scripts/restore --remove "$drill-damaged" >/dev/null 2>&1 || true
  docker exec -i "$dev" psql -U postgres -qAt -c "drop database if exists $db with (force)" >/dev/null 2>&1 || true
  rm -rf "$work"
}
trap cleanup EXIT
fail() { echo "FAIL $*"; exit 1; }
# a digest of every balance and every document by its natural key, from a database server and a database
digest() { # container, password variable's value, user
  docker exec -i -e PGPASSWORD="$2" "$1" psql -h 127.0.0.1 -U "$3" -d "$db" -qAt <<'SQL'
select md5(string_agg(x, '|' order by x)) from (
  select 'B ' || a.code || ' ' || coalesce(v.sku, '-') || ' ' || coalesce(b.currency, '-') || ' ' || coalesce(p.code, '-')
         || ' ' || b.quantity_posted || ' ' || b.amount_posted_minor || ' ' || b.quantity_pending_out
         || ' ' || b.amount_pending_out_minor as x
    from kernel.balance b join kernel.account a on a.business_id = b.business_id and a.id = b.account_id
    left join kernel.item_variant v on v.business_id = b.business_id and v.id = b.variant_id
    left join kernel.party p on p.business_id = b.business_id and p.id = b.party_id
  union all
  select 'D ' || d.doc_type || ' ' || d.number || ' ' || d.status from kernel.document d) all_rows
SQL
}
last_event() { # container, password, user
  docker exec -i -e PGPASSWORD="$2" "$1" psql -h 127.0.0.1 -U "$3" -d "$db" -qAt \
    -c "select seq || ' ' || encode(hash, 'hex') from kernel.event order by seq desc limit 1"
}
serve() { # the settings are in the environment; sets serve_pid and address (not in a subshell, so they stay set)
  LEDGER_LISTEN=127.0.0.1:0 target/debug/ledgerd serve > "$work/serve.out" 2>"$work/serve.err" &
  serve_pid=$!
  for _ in $(seq 1 100); do grep -q "listening on" "$work/serve.out" 2>/dev/null && break; sleep 0.1; done
  address="$(sed -n 's/^listening on //p' "$work/serve.out")"
  [ -n "$address" ] || fail "the service did not start: $(cat "$work/serve.err")"
}

echo "== a week of the shop, on the development database"
docker exec -i "$dev" psql -U postgres -qAt -c "drop database if exists $db with (force)" >/dev/null
docker exec -i "$dev" psql -U postgres -qAt -c "create database $db owner $LEDGER_DB_OWNER_USER" >/dev/null
export LEDGER_DB_NAME=$db
target/debug/ledgerd migrate | sed -E 's/ \(.*\)//'
target/debug/ledgerd init --business "Bugis Shoes" --time-zone Asia/Singapore --credential-file "$work/owner.credential" | head -1
serve
LEDGER_URL="http://$address" LEDGER_CREDENTIAL_FILE="$work/owner.credential" \
  target/debug/ledger-sim replay --program target/debug/tql --profile shop-tiny --seed 7 --days 7 > "$work/replay.txt" 2>&1 || true
grep -E "^replay:" "$work/replay.txt"
grep -q "replay: PASSED" "$work/replay.txt" || fail "the week did not run"
kill "$serve_pid"; wait "$serve_pid" 2>/dev/null || true; serve_pid=""
before="$(digest "$dev" "$LEDGER_DB_OWNER_PASSWORD" "$LEDGER_DB_OWNER_USER")"
last="$(last_event "$dev" "$LEDGER_DB_OWNER_PASSWORD" "$LEDGER_DB_OWNER_USER")"
echo "before: digest $before; last event ${last%% *}"

echo "== back up"
scripts/backup "$work/drill.dump"
[ -s "$work/drill.dump" ] && [ -s "$work/drill.dump.sha256" ] || fail "no backup file"

echo "== a damaged backup is refused"
cp "$work/drill.dump" "$work/damaged.dump"; cp "$work/drill.dump.sha256" "$work/damaged.dump.sha256"
sed -i 's/drill.dump/damaged.dump/' "$work/damaged.dump.sha256"
printf 'x' | dd of="$work/damaged.dump" bs=1 seek=4096 count=1 conv=notrunc 2>/dev/null
if scripts/restore "$work/damaged.dump" "$drill-damaged" > "$work/damaged.out" 2>&1; then
  scripts/restore --remove "$drill-damaged" >/dev/null 2>&1; fail "a damaged backup was restored"
fi
grep -h "does not match" "$work/damaged.out" || fail "the refusal does not say why: $(cat "$work/damaged.out")"

echo "== restore into a new database server"
settings="$(scripts/restore "$work/drill.dump" "$drill" | sed -n 's/^restore: the settings are in //p')"
[ -n "$settings" ] && [ -f "$settings" ] || fail "no settings for the restored server"
set -a; . "$settings"; set +a
export LEDGER_DB_NAME=$db
after="$(digest "$drill" "$LEDGER_DB_OWNER_PASSWORD" "$LEDGER_DB_OWNER_USER")"
echo "after:  digest $after"
[ "$before" = "$after" ] || fail "the balances and documents differ"
restored_last="$(last_event "$drill" "$LEDGER_DB_OWNER_PASSWORD" "$LEDGER_DB_OWNER_USER")"
[ "$restored_last" = "$last" ] || fail "the last event differs: $restored_last"

echo "== the restored chain and balances"
verify="$(target/debug/ledgerd job run verify)"; echo "$verify" | sed -E 's/"id":"[^"]*",//; s/("latest_hash":")([0-9a-f]{12})[0-9a-f]*/\1\2…/'
echo "$verify" | grep -q '"ok":true' || fail "the restored chain does not verify"
echo "$verify" | grep -q "\"events\":${last%% *}[,}]" || fail "the verification did not cover every event"
reconcile="$(target/debug/ledgerd job run reconcile)"; echo "$reconcile" | sed -E 's/"id":"[^"]*",//'
echo "$reconcile" | grep -q '"count":0' || fail "the restored balances differ from their entries"

echo "== a new command on the restored database"
serve
LEDGER_URL="http://$address" LEDGER_CREDENTIAL_FILE="$work/owner.credential" target/debug/tql party add \
  --code P-AFTER --kind person --name "After the restore" --roles customer --key after-restore | grep -q '"ok":true' \
  || fail "the restored service does not take a command"
newest="$(last_event "$drill" "$LEDGER_DB_OWNER_PASSWORD" "$LEDGER_DB_OWNER_USER")"
echo "the new command's event: ${newest%% *} (the backup's last ${last%% *}, then the checkpoint)"
[ "${newest%% *}" = "$(( ${last%% *} + 2 ))" ] || fail "the new event does not follow the last"
again="$(target/debug/ledgerd job run verify)"
echo "$again" | grep -q '"ok":true' || fail "the chain does not verify after the new command"
echo "restore drill: PASSED"
