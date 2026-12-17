#!/usr/bin/env bash
# The rehearsal of HAND-CHECK.md (M3, task 9). Section 2 and the shop are the sheet's own lines, copied by a script and
# checked against it (every command line of the sheet must appear here, word for word). Only section 1 differs: the
# service runs in the background here, not in a second terminal, and the tidy-up runs when the script ends.
# No credential is ever printed: the owner's is in a file only its owner can read, the others in shell variables.
#
#   . .dev/local.env && scripts/dev-db up && scripts/capped cargo build
#   scripts/verify M3 HAND-CHECK-rehearsal green -- verification/M3/HAND-CHECK-rehearsal.sh
set -u
cd "$(dirname "$0")/../.."
shopt -s expand_aliases
step() { printf '\n### %s\n' "$*"; }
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
LEDGER_LISTEN=127.0.0.1:7460 target/debug/ledgerd serve > >(head -1) 2>/dev/null &
SERVICE=$!
tidy() {
  step "3. Tidy up"
  kill -TERM "$SERVICE" 2>/dev/null; wait "$SERVICE" 2>/dev/null
  docker exec ledger-dev-db psql -U postgres -qc "drop database ledger with (force)"
  rm .dev/owner.credential
  echo "the service stopped; the database and the owner's credential file are gone"
}
trap tidy EXIT
for _ in $(seq 50); do (exec 3<>/dev/tcp/127.0.0.1/7460) 2>/dev/null && break; sleep 0.1; done
step "You are the owner"
export LEDGER_URL=http://127.0.0.1:7460 LEDGER_CREDENTIAL_FILE=.dev/owner.credential
alias tql=target/debug/tql
step "The shop"
tql unit add --code RETAIL --name Retail --key s1 | jq -c '{ok}'
tql unit add --code SHOP-BUGIS --name Bugis --under RETAIL --key s2 | jq -c '{ok}'
tql unit add --code WHOLESALE --name Wholesale --key s3 | jq -c '{ok}'
tql account add --code LOC-BUGIS --name "Bugis floor" --kind quantity --unit SHOP-BUGIS --key s4 | jq -c '{ok}'
tql account add --code LOC-WH --name Warehouse --kind quantity --unit WHOLESALE --key s5 | jq -c '{ok}'
tql account add --code BND-SUPPLIERS --name Suppliers --kind boundary --key s6 | jq -c '{ok}'
tql account add --code BND-CUSTOMERS --name Customers --kind boundary --key s7 | jq -c '{ok}'
tql item add --code SHOE --name "Black shoe" --variant sku=SHOE-38-BLK --key s8 | jq -c '{ok}'
tql journal post --kind quantity --key s9 --line account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=5 --line account=BND-SUPPLIERS,sku=SHOE-38-BLK,quantity=-5 | jq -c '{ok, document: .result.document}'
tql journal post --kind quantity --key s10 --line account=LOC-WH,sku=SHOE-38-BLK,quantity=5 --line account=BND-SUPPLIERS,sku=SHOE-38-BLK,quantity=-5 | jq -c '{ok, document: .result.document}'
tql party add --code P-ALICE --kind person --name "Alice Tan" --phone "+65 8000 0001" --roles customer --key s11 | jq -c '{ok}'
tql actor add --code mgr --kind person --key s12 | jq -c '{ok}'
tql actor add --code staff --kind person --key s13 | jq -c '{ok}'
tql actor add --code acct --kind person --key s14 | jq -c '{ok}'
tql actor add --code agent-a --kind agent --for staff --key s15 | jq -c '{ok}'
tql role grant --actor mgr --role manager --units RETAIL --key s16 | jq -c '{ok}'
tql role grant --actor staff --role staff --units SHOP-BUGIS --key s17 | jq -c '{ok}'
tql role grant --actor acct --role accountant --key s18 | jq -c '{ok}'
tql role grant --actor agent-a --role assistant-agent --units SHOP-BUGIS --key s19 | jq -c '{ok}'
MGR=$(tql credential issue --actor mgr --key c1 | jq -r .result.credential)
STAFF=$(tql credential issue --actor staff --key c2 | jq -r .result.credential)
ACCT=$(tql credential issue --actor acct --key c3 | jq -r .result.credential)
AGENT=$(tql credential issue --actor agent-a --key c4 | jq -r .result.credential)
n=0; for c in "$MGR" "$STAFF" "$ACCT" "$AGENT"; do [ ${#c} -eq 102 ] && n=$((n + 1)); done; echo "credentials issued and kept in variables: $n of 4"
step "1. Every request signs in."
env -u LEDGER_CREDENTIAL_FILE target/debug/tql balance list | jq -c '{ok, error: .error.message}'; echo "exit ${PIPESTATUS[0]}"
LEDGER_CREDENTIAL=not-a-credential tql balance list | jq -c '{ok, error: .error.message}'; echo "exit ${PIPESTATUS[0]}"
tql actor me | jq -c '.result | {actor, kind, roles: [.grants[].role]}'
step "2. Staff may add a customer, but not post a journal."
LEDGER_CREDENTIAL=$STAFF tql party add --code P-BOB --kind person --name "Bob Lim" --roles customer --key staff-1 | jq -c '{ok}'; echo "exit ${PIPESTATUS[0]}"
tql state hash | jq -c '.result | {seq}'
LEDGER_CREDENTIAL=$STAFF tql journal post --kind quantity --key staff-2 --line account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=-1 --line account=BND-CUSTOMERS,sku=SHOE-38-BLK,quantity=1 | jq -c '{ok, code: .error.code, rule: .error.rule.id}'; echo "exit ${PIPESTATUS[0]}"
tql state hash | jq -c '.result | {seq}'
step "3. An agent never has more than its person."
LEDGER_CREDENTIAL=$AGENT tql journal post --kind quantity --key agent-1 --line account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=-1 --line account=BND-CUSTOMERS,sku=SHOE-38-BLK,quantity=1 | jq -c '{ok, rule: .error.rule.id}'; echo "exit ${PIPESTATUS[0]}"
LEDGER_CREDENTIAL=$AGENT tql party add --code P-CARA --kind person --name "Cara Ng" --roles customer --key agent-2 | jq -c '{ok}'; echo "exit ${PIPESTATUS[0]}"
docker exec ledger-dev-db psql -U postgres -d ledger -c "select e.seq, e.command, a.code as actor, p.code as on_behalf_of from kernel.event e join foundation.actor a on a.business_id = e.business_id and a.id = e.actor_id left join foundation.actor p on p.business_id = e.business_id and p.id = e.on_behalf_of order by e.seq desc limit 2"
step "4. A grant reaches its unit and everything under it, as the tree is now."
LEDGER_CREDENTIAL=$MGR tql document get --number J-000001 | jq -c '.result | {found}'
LEDGER_CREDENTIAL=$MGR tql document get --number J-000002 | jq -c '.result | {found}'
LEDGER_CREDENTIAL=$MGR tql balance list | jq -c '[.result.balances[].account] | unique'
tql unit move --unit SHOP-BUGIS --under WHOLESALE --key move-1 | jq -c '{ok}'
LEDGER_CREDENTIAL=$MGR tql document get --number J-000001 | jq -c '.result | {found}'
tql unit move --unit SHOP-BUGIS --under RETAIL --key move-2 | jq -c '{ok}'
step "5. Personal data only to those who may see it, and every such read logged."
LEDGER_CREDENTIAL=$ACCT tql record get --type party --code P-ALICE | jq -c '.result.record | {code, name, phone}'
LEDGER_CREDENTIAL=$MGR tql record get --type party --code P-ALICE | jq -c '.result.record | {code, name, phone}'
docker exec ledger-dev-db psql -U postgres -d ledger -c "select l.seq, a.code as actor, l.what, l.subject, l.field_classes from control.access_log l left join foundation.actor a on a.business_id = l.business_id and a.id = l.actor_id order by l.seq"
step "And one more, if there is time: a limit."
tql account add --code CASH --name Cash --kind money --currency SGD --allow-negative true --key m1 | jq -c '{ok}'
tql account add --code SALES --name Sales --kind money --currency SGD --allow-negative true --key m2 | jq -c '{ok}'
tql permission set --role manager --resource group:journal --scope unit --limits "amount_minor:200000;currency:SGD;per_day:10" --key m3 | jq -c '{ok}'
LEDGER_CREDENTIAL=$MGR tql journal post --kind money --unit SHOP-BUGIS --key big-1 --line account=CASH,amount_minor=200001,currency=SGD --line account=SALES,amount_minor=-200001,currency=SGD | jq -c '{ok, rule: .error.rule.id, message: .error.message}'; echo "exit ${PIPESTATUS[0]}"
LEDGER_CREDENTIAL=$MGR tql journal post --kind money --unit SHOP-BUGIS --key big-2 --line account=CASH,amount_minor=200000,currency=SGD --line account=SALES,amount_minor=-200000,currency=SGD | jq -c '{ok}'; echo "exit ${PIPESTATUS[0]}"
