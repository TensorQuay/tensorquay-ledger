#!/usr/bin/env bash
# The rehearsal of HAND-CHECK.md (M5, task 11). Section 2 is the sheet's own lines, word for word (each command line
# of the sheet is checked to appear here by `grep -Fxq`, below). Only section 1 differs: the service runs in the
# background here, not in a second terminal, and the tidy-up runs when the script ends.
# No credential is ever printed: the owner's is in a file only its owner can read.
#
#   . .dev/local.env && scripts/dev-db up && scripts/capped cargo build
#   scripts/verify M5 HAND-CHECK-rehearsal green -- verification/M5/HAND-CHECK-rehearsal.sh
set -u
cd "$(dirname "$0")/../.."
shopt -s expand_aliases
step() { printf '\n### %s\n' "$*"; }

# Every command line of section 2 of the sheet must be here, word for word. Command blocks are fenced with ``` alone;
# the answers are fenced with ```text and are not commands.
[ -f verification/M5/HAND-CHECK.md ] || { echo "the sheet verification/M5/HAND-CHECK.md is not there"; exit 1; }
missing=0; checked=0
while IFS= read -r line; do
  checked=$((checked + 1))
  grep -Fxq -- "$line" "$0" || { echo "the sheet's line is not rehearsed: $line"; missing=$((missing + 1)); }
done < <(awk '/^## 2\./{on=1} /^## 3\./{on=0} !on{next} /^```text$/{text=1; next} /^```$/{if (text) text=0; else block=!block; next} block && !text' \
           verification/M5/HAND-CHECK.md | grep -v '^#' | grep -v '^$')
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
LEDGER_LISTEN=127.0.0.1:7460 target/debug/ledgerd serve > >(head -1) 2>/dev/null &
SERVICE=$!
tidy() {
  step "3. Tidy up"
  kill -TERM "$SERVICE" 2>/dev/null; wait "$SERVICE" 2>/dev/null
  docker exec ledger-dev-db psql -U postgres -qc "drop database ledger with (force)"
  rm -f .dev/owner.credential
  echo "the service stopped; the database and the owner's credential file are gone"
}
trap tidy EXIT
for _ in $(seq 50); do (exec 3<>/dev/tcp/127.0.0.1/7460) 2>/dev/null && break; sleep 0.1; done
step "You are the owner"
export LEDGER_URL=http://127.0.0.1:7460 LEDGER_CREDENTIAL_FILE=.dev/owner.credential
alias tql=target/debug/tql

step "1. A field of your own, checked."
tql field add --record-type item --name season --data-type choice --allowed-values SS26,AW26 --default SS26 --key f1 | jq -c '{ok}'
tql describe item add | jq -c '[.result.inputs[].name]'
tql item add --code BAG --name "Tote bag" --variant sku=BAG-1 --season XX99 --key i1 | jq -c '{ok, message: .error.message}'; echo "exit ${PIPESTATUS[0]}"
tql item add --code BAG --name "Tote bag" --variant sku=BAG-1 --key i2 | jq -c '{ok}'
tql record get --type item --code BAG | jq -c '.result.record.fields'

step "2. A rule, said back in words."
tql rule check --applies-to group:journal --currency SGD --condition "amount > 300.00 && lines.count() <= 20" | jq -c '.result | {words, satisfy}'

step "3. A rule that changes on a date."
tql account add --code CASH --name Cash --kind money --currency SGD --allow-negative true --key a1 | jq -c '{ok}'
tql account add --code SALES --name Sales --kind money --currency SGD --allow-negative true --key a2 | jq -c '{ok}'
tql rule set --code journal.limit.nov --applies-to group:journal --effect approval --condition "amount > 500.00" --currency SGD --valid-to 2026-11-30 --key r1 | jq -c '{ok}'
tql rule set --code journal.limit.dec --applies-to group:journal --effect approval --condition "amount > 300.00" --currency SGD --valid-from 2026-12-01 --key r2 | jq -c '{ok}'
tql journal post --kind money --effective-at 2026-11-30T12:00:00+08:00 --line account=CASH,currency=SGD,amount_minor=40000 --line account=SALES,currency=SGD,amount_minor=-40000 --key j1 | jq -c '{ok}'; echo "exit ${PIPESTATUS[0]}"
tql journal post --kind money --effective-at 2026-12-01T12:00:00+08:00 --line account=CASH,currency=SGD,amount_minor=40000 --line account=SALES,currency=SGD,amount_minor=-40000 --key j2 | jq -c '{ok, rule: .error.rule.id, message: .error.message}'; echo "exit ${PIPESTATUS[0]}"

step "4. A leave entitlement, explained, then adjusted after a promotion."
tql account add --code LEAVE-ANNUAL --name "Annual leave" --kind quantity --key l1 | jq -c '{ok}'
tql account add --code BND-ENTITLEMENT --name Entitlement --kind boundary --key l2 | jq -c '{ok}'
tql item add --code LEAVE --name Leave --kind day --variant sku=LEAVE-DAY --key l3 | jq -c '{ok}'
tql field add --record-type party --name grade --data-type choice --allowed-values G1,G2,G3 --key l4 | jq -c '{ok}'
tql field add --record-type party --name joined --data-type date --time-kind fact --key l5 | jq -c '{ok}'
tql party add --code P-MEI --kind person --name "Mei Lin" --roles employee --grade G2 --joined 2025-03-15 --effective-at 2026-01-01T00:00:00+08:00 --key l6 | jq -c '{ok}'
tql ratetable define --code leave_days --name "Days of annual leave by grade" --keys grade:text --values days:number --key l7 | jq -c '{ok}'
tql raterow set --table leave_days --keys grade:G2 --values days:14 --valid-from 2026-01-01 --key l8 | jq -c '{ok}'
tql raterow set --table leave_days --keys grade:G3 --values days:16 --valid-from 2026-01-01 --key l9 | jq -c '{ok}'
tql calculation define --code leave_entitlement --formula "min(lookup(leave_days, record.grade).days + years_between(record.joined, period.start), 18)" --record-type party --fields grade,joined --tables leave_days --period year --output-scale 1 --on-input-change adjust --valid-from 2026-01-01 --key l10 | jq -c '{ok}'
tql calculation post --calculation leave_entitlement --for P-MEI --as-of 2027-01-01 --to LEAVE-ANNUAL --from BND-ENTITLEMENT --sku LEAVE-DAY --key l11 | jq -c '.result | {value}'
tql explain --account LEAVE-ANNUAL --party P-MEI --sku LEAVE-DAY | jq -c '.result.chain[] | {value, version, words, read: .inputs.parts[0].record}'
tql party update --code P-MEI --grade G3 --effective-at 2027-07-01T00:00:00+08:00 --key l12 | jq -c '{ok}'
tql calculation recheck --dry-run | jq -c '.result.values[] | {posted, now, difference, done}'
tql calculation recheck --key l13 | jq -c '.result.values[] | {posted, now, difference, done}'
tql explain --account LEAVE-ANNUAL --party P-MEI --sku LEAVE-DAY | jq -c '.result | {total, chain: [.chain[] | {value, cause: .cause.command}]}'
tql calculation recheck --key l14 | jq -c '.result.values[] | {difference, done}'
