#!/usr/bin/env bash
# M6 task 2, through ledgerd: a fresh business, both nightly kinds by hand; then an event changed by the administrator
# and the verification run again: not ok, and a task for a person.
set -eu
. .dev/local.env; set -a; . .dev/db.env; set +a
psql() { docker exec -i ledger-dev-db psql -U postgres -qAt "$@"; }
psql -c "drop database if exists ledger_t2 with (force)"; psql -c "create database ledger_t2 owner ledger_owner"
export LEDGER_DB_NAME=ledger_t2
target/debug/ledgerd migrate | sed -E 's/\(.*\)//'
cred="$(mktemp)"; rm -f "$cred"
target/debug/ledgerd init --business "Bugis Shoes" --time-zone Asia/Singapore --credential-file "$cred" | head -1
rm -f "$cred"
echo "== ledgerd job run reconcile"; target/debug/ledgerd job run reconcile | sed -E 's/"id":"[^"]*",//'
echo "== ledgerd job run verify"; target/debug/ledgerd job run verify | sed -E 's/"id":"[^"]*",//; s/("latest_hash":")([0-9a-f]{12})[0-9a-f]*/\1\2…/'
echo "== the administrator changes event 2, every trigger off"
psql -d ledger_t2 -c "set session_replication_role = replica; update kernel.event set inputs = '{\"changed\": true}' where seq = 2;"
echo "== ledgerd job run verify"; target/debug/ledgerd job run verify | sed -E 's/"id":"[^"]*",//' || true
echo "== the task it opened"; psql -d ledger_t2 -c "select kind, sentence from control.task"
echo "== the runs"; psql -d ledger_t2 -c "select kind, status, outcome->>'count', outcome->>'ok' from control.job_run order by started_at"
psql -c "drop database ledger_t2 with (force)"
