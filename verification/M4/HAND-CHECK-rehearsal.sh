#!/usr/bin/env bash
# The rehearsal of HAND-CHECK.md (M4, task 10). Section 2 and the shop are the sheet's own lines, word for word (each
# command line of the sheet is checked to appear here by `grep -Fxq`, below). Only section 1 differs: the service
# runs in the background here, not in a second terminal, and the tidy-up runs when the script ends.
# No credential is ever printed: the owner's is in a file only its owner can read, the others in shell variables.
#
#   . .dev/local.env && scripts/dev-db up && scripts/capped cargo build
#   scripts/verify M4 HAND-CHECK-rehearsal green -- verification/M4/HAND-CHECK-rehearsal.sh
set -u
cd "$(dirname "$0")/../.."
shopt -s expand_aliases
step() { printf '\n### %s\n' "$*"; }

# Every command line of section 2 of the sheet (the shop and the five checks) must be here, word for word. Command
# blocks are fenced with ``` alone; the answers are fenced with ```text and are not commands.
[ -f verification/M4/HAND-CHECK.md ] || { echo "the sheet verification/M4/HAND-CHECK.md is not there"; exit 1; }
missing=0; checked=0
while IFS= read -r line; do
  checked=$((checked + 1))
  grep -Fxq -- "$line" "$0" || { echo "the sheet's line is not rehearsed: $line"; missing=$((missing + 1)); }
done < <(awk '/^## 2\./{on=1} /^## 3\./{on=0} !on{next} /^```text$/{text=1; next} /^```$/{if (text) text=0; else block=!block; next} block && !text' \
           verification/M4/HAND-CHECK.md | grep -v '^#' | grep -v '^$')
[ $missing -eq 0 ] && [ $checked -gt 20 ] || { echo "$missing of $checked line(s) of the sheet are not rehearsed"; exit 1; }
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
LEDGER_LISTEN=127.0.0.1:7460 target/debug/ledgerd serve > >(head -1) 2>/dev/null &
SERVICE=$!
tidy() {
  step "3. Tidy up"
  kill -TERM "$SERVICE" 2>/dev/null; wait "$SERVICE" 2>/dev/null
  docker exec ledger-dev-db psql -U postgres -qc "drop database ledger with (force)"
  rm -f .dev/owner.credential .dev/day.tql
  echo "the service stopped; the database, the owner's credential file and the day's file are gone"
}
trap tidy EXIT
for _ in $(seq 50); do (exec 3<>/dev/tcp/127.0.0.1/7460) 2>/dev/null && break; sleep 0.1; done
step "You are the owner"
export LEDGER_URL=http://127.0.0.1:7460 LEDGER_CREDENTIAL_FILE=.dev/owner.credential
alias tql=target/debug/tql

step "The shop"
tql account add --code LOC-BUGIS --name "Bugis floor" --kind quantity --key s1 | jq -c '{ok}'
tql account add --code BND-SUPPLIERS --name Suppliers --kind boundary --key s2 | jq -c '{ok}'
tql account add --code BND-CUSTOMERS --name Customers --kind boundary --key s3 | jq -c '{ok}'
tql item add --code SHOE --name "Black shoe" --variant sku=SHOE-38-BLK --key s4 | jq -c '{ok}'
tql journal post --kind quantity --key s5 --line account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=10 --line account=BND-SUPPLIERS,sku=SHOE-38-BLK,quantity=-10 | jq -c '{ok}'
tql actor add --code mgr --kind person --key s6 | jq -c '{ok}'
tql actor add --code agent-b --kind agent --for mgr --key s7 | jq -c '{ok}'
tql role grant --actor mgr --role manager --units ROOT --key s8 | jq -c '{ok}'
tql role grant --actor agent-b --role back-office-agent --units ROOT --key s9 | jq -c '{ok}'
tql permission set --role back-office-agent --resource group:approval --scope unit --key s10 | jq -c '{ok}'
tql rule set --code sale.big --applies-to group:journal --effect approval --fact quantity --over 2 --roles manager --key s11 | jq -c '{ok}'
MGR=$(tql credential issue --actor mgr --key c1 | jq -r .result.credential)
AGENT=$(tql credential issue --actor agent-b --key c2 | jq -r .result.credential)
n=0; for c in "$MGR" "$AGENT"; do [ ${#c} -eq 102 ] && n=$((n + 1)); done; echo "credentials issued and kept in variables: $n of 2"

step "1. A preview, then a commit on a state that has changed."
TOKEN=$(tql journal post --kind quantity --dry-run --line account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=-2 --line account=BND-CUSTOMERS,sku=SHOE-38-BLK,quantity=2 | jq -r .state_token)
LEDGER_CREDENTIAL=$MGR tql journal post --kind quantity --key mgr-1 --line account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=-1 --line account=BND-CUSTOMERS,sku=SHOE-38-BLK,quantity=1 | jq -c '{ok}'
tql journal post --kind quantity --key own-1 --state-token "$TOKEN" --line account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=-2 --line account=BND-CUSTOMERS,sku=SHOE-38-BLK,quantity=2 | jq -c '{ok, rule: .error.rule.id, message: .error.message}'; echo "exit ${PIPESTATUS[0]}"
tql journal post --kind quantity --key own-2 --line account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=-2 --line account=BND-CUSTOMERS,sku=SHOE-38-BLK,quantity=2 | jq -c '{ok}'; echo "exit ${PIPESTATUS[0]}"

step "2. A held journal, approved."
LEDGER_CREDENTIAL=$MGR tql journal post --kind quantity --key mgr-2 --line account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=-3 --line account=BND-CUSTOMERS,sku=SHOE-38-BLK,quantity=3 --output table; echo "exit $?"
tql balance list --account LOC-BUGIS --output table
tql approval approve --request APR-000001 --key ok-1 --output table; echo "exit $?"
tql balance list --account LOC-BUGIS --output table
docker exec ledger-dev-db psql -U postgres -d ledger -c "select e.seq, e.command, a.code as actor, x.code as approved_by from kernel.event e join foundation.actor a on a.business_id = e.business_id and a.id = e.actor_id left join foundation.actor x on x.business_id = e.business_id and x.id = e.approved_by order by e.seq desc limit 1"

step "3. An agent never decides."
LEDGER_CREDENTIAL=$MGR tql journal post --kind quantity --key mgr-3 --line account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=-3 --line account=BND-CUSTOMERS,sku=SHOE-38-BLK,quantity=3 | jq -c '{request: .error.facts.request}'
LEDGER_CREDENTIAL=$AGENT tql approval approve --request APR-000002 --key agent-1 --output table; echo "exit $?"
tql approval reject --request APR-000002 --reason "Not before the stock count" --key no-1 | jq -c '{ok}'
tql approval get --request APR-000002 --output table

step "4. Ask the service what a command needs."
tql describe journal post --output table
tql status --output table

step "5. A file of commands, one report."
cat > .dev/day.tql <<'EOF'
# A morning at Bugis: a sale, a delivery, a sale of more than there is, and the stock.
journal post --kind quantity --line account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=-1 --line account=BND-CUSTOMERS,sku=SHOE-38-BLK,quantity=1
journal post --kind quantity --line account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=4 --line account=BND-SUPPLIERS,sku=SHOE-38-BLK,quantity=-4
journal post --kind quantity --line account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=-50 --line account=BND-CUSTOMERS,sku=SHOE-38-BLK,quantity=50
balance list --account LOC-BUGIS
EOF
tql apply -f .dev/day.tql --output table; echo "exit $?"
tql apply -f .dev/day.tql --output table; echo "exit $?"
tql apply -f .dev/day.tql --stop-on-error --output table; echo "exit $?"
