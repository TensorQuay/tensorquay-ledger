#!/usr/bin/env bash
# The rehearsal of HAND-CHECK.md (M6, task 10). Section 2 is the sheet's own lines, word for word (each command line
# of the sheet is checked to appear here by `grep -Fxq`, below). What differs: the service runs in the background here,
# not in a second terminal; the sheet's Ctrl-C mid-run is a SIGINT sent here while the file is being sent; and the
# tidy-up runs when the script ends. No credential is ever printed: the owner's is in a file only its owner can read.
#
#   . .dev/local.env && scripts/dev-db up && scripts/capped cargo build
#   scripts/verify M6 HAND-CHECK-rehearsal green -- verification/M6/HAND-CHECK-rehearsal.sh
set -u
cd "$(dirname "$0")/../.."
shopt -s expand_aliases
step() { printf '\n### %s\n' "$*"; }

# Every command line of section 2 of the sheet must be here, word for word. Command blocks are fenced with ``` alone;
# the answers are fenced with ```text and are not commands.
[ -f verification/M6/HAND-CHECK.md ] || { echo "the sheet verification/M6/HAND-CHECK.md is not there"; exit 1; }
missing=0; checked=0
while IFS= read -r line; do
  checked=$((checked + 1))
  grep -Fxq -- "$line" "$0" || { echo "the sheet's line is not rehearsed: $line"; missing=$((missing + 1)); }
done < <(awk '/^## 2\./{on=1} /^## 3\./{on=0} !on{next} /^```text$/{text=1; next} /^```$/{if (text) text=0; else block=!block; next} block && !text' \
           verification/M6/HAND-CHECK.md | grep -v '^#' | grep -v '^$')
[ $missing -eq 0 ] && [ $checked -gt 15 ] || { echo "$missing of $checked line(s) of the sheet are not rehearsed"; exit 1; }
echo "every command line of the sheet's section 2 is in this rehearsal: $checked lines"

if docker exec ledger-dev-db psql -U postgres -Atc "select 1 from pg_database where datname = 'ledger'" | grep -q 1; then
  echo "a database 'ledger' is already there: not touched; drop it first" && exit 1
fi
[ -e .dev/owner.credential ] && { echo ".dev/owner.credential is already there: not touched" && exit 1; }

step "1. Ready"
set -a; . .dev/db.env; set +a          # the database settings, into this shell only; nothing is printed
docker exec ledger-dev-db psql -U postgres -qc "create database ledger owner ledger_owner"
target/debug/ledgerd migrate
target/debug/ledgerd init --business "Bugis Shoes" --time-zone Asia/Singapore --credential-file .dev/owner.credential
stat -c 'the owner credential file: mode %a' .dev/owner.credential
serve() {
  LEDGER_LISTEN=127.0.0.1:7460 target/debug/ledgerd serve > >(head -1) 2>/dev/null &
  SERVICE=$!
  for _ in $(seq 50); do (exec 3<>/dev/tcp/127.0.0.1/7460) 2>/dev/null && break; sleep 0.1; done
}
tidy() {
  step "3. Tidy up"
  kill -TERM "$SERVICE" 2>/dev/null; wait "$SERVICE" 2>/dev/null
  scripts/restore --remove ledger-hand-check >/dev/null 2>&1
  docker exec ledger-dev-db psql -U postgres -qc "drop database ledger with (force)"
  rm -f .dev/owner.credential .dev/two-weeks.tql .dev/hand-check.dump .dev/hand-check.dump.sha256
  echo "the service stopped; the database, the restored server and the files of the check are gone"
}
trap tidy EXIT
serve
step "You are the owner"
export LEDGER_URL=http://127.0.0.1:7460 LEDGER_CREDENTIAL_FILE=.dev/owner.credential
alias tql=target/debug/tql

step "1. A crash loses nothing and doubles nothing."
target/debug/ledger-sim tql-file --profile shop-tiny --days 14 > .dev/two-weeks.tql
( sleep 0.8; kill -INT "$SERVICE" ) &          # the sheet's Ctrl-C in the second terminal, while the file is sent
tql apply -f .dev/two-weeks.tql | jq -c '.result.counts'
wait "$SERVICE" 2>/dev/null; echo "the service stopped mid-run; started again:"
serve
tql apply -f .dev/two-weeks.tql | jq -c '.result.counts'
tql audit verify | jq -c '.result | {ok, events}'
target/debug/ledgerd job run reconcile | jq -c '{status, outcome}'

step "2. Last night's backup comes back whole."
scripts/backup .dev/hand-check.dump
scripts/restore .dev/hand-check.dump ledger-hand-check
(set -a; . .dev/ledger-hand-check.env; set +a; target/debug/ledgerd job run verify | jq -c '{status, ok: .outcome.ok, events: .outcome.events}')
(set -a; . .dev/ledger-hand-check.env; set +a; target/debug/ledgerd job run reconcile | jq -c '{status, outcome}')
scripts/restore --remove ledger-hand-check

step "3. Changing the database behind Ledger's back is found."
docker exec ledger-dev-db psql -U postgres -d ledger -qc "set session_replication_role = replica; update kernel.balance set quantity_posted = quantity_posted + 1 where account_id = (select id from kernel.account where code = 'LOC-BUGIS') and variant_id = (select id from kernel.item_variant where sku = 'SHOE-38-BLK')"
target/debug/ledgerd job run reconcile | jq -c '{status, outcome}'
tql task list | jq -c '.result.tasks[] | {kind, sentence}'
docker exec ledger-dev-db psql -U postgres -d ledger -qc "set session_replication_role = replica; update kernel.event set inputs = inputs || '{\"note\": \"changed\"}' where seq = 20"
target/debug/ledgerd job run verify | jq -c '{status, ok: .outcome.ok, at: .outcome.at, problem: .outcome.problem}'
tql status get | jq -c '.result.last_verification | {ok, at_event, problem}'
tql task list | jq -c '.result.tasks[] | {kind, sentence}'

step "4. It is fast enough for a busy shop."
sed -n '/^## The figures/,/^## What limits/p' verification/M6/T8-budgets.md
