#!/usr/bin/env bash
# The rehearsal of HAND-CHECK.md (M7, task 11). Section 2 is the sheet's own lines, word for word (each command line
# of the sheet is checked to appear here by `grep -Fxq`, below). What differs: the owner's part of check 5, which the
# sheet asks of a person with a browser and an authenticator app, is done by a headless Chrome
# (hand-check/owner-browser.js) that trusts only the install's certificate, checked first against tls-root.crt; and
# the tidy-up runs when the script ends. No credential, key or code is ever printed.
#
# Needs Docker, the Rust toolchain, Chrome, node, jq and openssl; no install named handcheck. About ten minutes.
#   scripts/verify M7 HAND-CHECK-rehearsal green -- verification/M7/HAND-CHECK-rehearsal.sh
set -u
cd "$(dirname "$0")/../.."
[ -f .dev/local.env ] && . .dev/local.env
export PATH="$HOME/.local/bin:$PATH"
step() { printf '\n### %s\n' "$*"; }

# Every command line of section 2 of the sheet must be here, word for word.
[ -f verification/M7/HAND-CHECK.md ] || { echo "the sheet verification/M7/HAND-CHECK.md is not there"; exit 1; }
missing=0; checked=0
while IFS= read -r line; do
  checked=$((checked + 1))
  grep -Fxq -- "$line" "$0" || { echo "the sheet's line is not rehearsed: $line"; missing=$((missing + 1)); }
done < <(awk '/^## 2\./{on=1} /^## 3\./{on=0} !on{next} /^```/{block=!block; next} block' verification/M7/HAND-CHECK.md \
           | grep -v '^$')
[ $missing -eq 0 ] && [ $checked -gt 60 ] || { echo "$missing of $checked line(s) of the sheet are not rehearsed"; exit 1; }
echo "every command line of the sheet's section 2 is in this rehearsal: $checked lines"

if [ -e "$HOME/.ledger/handcheck" ] || docker inspect ledger-handcheck >/dev/null 2>&1; then
  echo "an install named handcheck is already there: not touched; remove it first" && exit 1
fi
W="$(mktemp -d)"                      # the browser's profile and screenshots, removed at the end
tidy() {
  step "3. Tidy up"
  unset LEDGER_CREDENTIAL_FILE
  rm -f cash.pdf cash.csv entries.csv parties.csv sale.pdf sale2.pdf
  scripts/install --remove handcheck --delete-the-record     # the three containers, the record and the folder
  rm -rf -- "$W"
  echo "the install, its record and folder, the files of the check and the browser's folder are gone"
}
trap tidy EXIT

step "1. Ready"
scripts/install --business "Bugis Shoes" --time-zone Asia/Singapore --name handcheck --port 7461 --https localhost
set -a; . ~/.ledger/handcheck/tql.env; set +a      # tql's address and the owner's credential file, into this shell
tql status
H=verification/M7/hand-check                      # the sample answers and files: made-up names and numbers
D=$(TZ=Asia/Singapore date +%F)                   # today, in the business's time zone

step "2.1 A new shop is ready on its first day"
tql setup --answers $H/setup.toml --dry-run       # the steps, listed; nothing made
tql setup --answers $H/setup.toml                 # the company, the shop BUGIS, the accounts, S$200.00 opening cash
B=$(tql import upload $H/items.csv --kind items | jq -r .result.batch)
tql import map --batch $B --proposed && tql import preview --batch $B && tql import apply --batch $B
B=$(tql import upload $H/opening-stock.csv --kind opening_balances | jq -r .result.batch)
tql import map --batch $B --proposed --fixed effective_at:2026-12-13T00:00:00+08:00
tql import preview --batch $B && tql import apply --batch $B
tql balance list --account LOC-BUGIS              # SHOE-38-BLK 5, SHOE-39-BLK 3
tql journal post --kind quantity --line account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=-1 \
  --line account=BND-CUSTOMERS,sku=SHOE-38-BLK,quantity=1 --key sale-1-pair
tql journal post --kind money --line account=CASH,amount_minor=5900,currency=SGD \
  --line account=SALES,amount_minor=-5900,currency=SGD --key sale-1-cash
tql balance list --account LOC-BUGIS              # SHOE-38-BLK 4

step "2.2 A messy spreadsheet comes in safely"
M=$(tql import upload $H/parties-messy.csv --kind parties | jq -r .result.batch)   # 40 rows, 6 columns
tql import map --batch $M --proposed --fixed roles:customer   # its own headers map alone; "Grade" stays out
tql import preview --batch $M --dry-run                        # would be done: 40
tql import cancel --batch $M                                   # it holds the same codes as the next file
tql party add --code C-9001 --kind person --name "Held Already" --roles customer --key held-C-9001
tql party add --code C-9002 --kind person --name "Held Already" --roles customer --key held-C-9002
B=$(tql import upload $H/parties-dups.csv --kind parties | jq -r .result.batch)
tql import map --batch $B --proposed --fixed roles:customer
tql import preview --batch $B --dry-run           # the counts below; nothing marked
tql import preview --batch $B                     # would be done 35; duplicates of rows 3; duplicates of records 2
tql import apply --batch $B                       # applied 35, skipped 5
B2=$(tql import upload $H/parties-dups.csv --kind parties | jq -r .result.batch)
tql import map --batch $B2 --proposed --fixed roles:customer
tql import preview --batch $B2 && tql import apply --batch $B2   # done before: 35; skipped: 5; no new event
tql record get --type party --code C-9001         # still "Held Already", version 1
tql record get --type party --code C-0004         # "Kallang Cycles", version 1: nothing rewritten

step "2.3 A pack goes in, up and out cleanly"
P=packs/reference
scripts/ledgerd --name handcheck pack install $P/ref-domain-1.0.toml --dry-run   # the plan, 11 steps; nothing written
scripts/ledgerd --name handcheck pack install $P/ref-domain-1.0.toml             # 11 made, each an event
scripts/ledgerd --name handcheck pack install $P/ref-domain-1.0.toml             # "already installed: nothing to do"
scripts/ledgerd --name handcheck pack upgrade $P/ref-domain-1.1.toml --dry-run   # only the difference: 3 steps
scripts/ledgerd --name handcheck pack upgrade $P/ref-domain-1.1.toml             # 3 made
scripts/ledgerd --name handcheck pack install $P/ref-country-1.0.toml            # 1 made: a journal over S$5,000 needs approval
scripts/ledgerd --name handcheck pack install $P/ref-trade-loose-1.0.toml        # REFUSED, exit 4; nothing written
scripts/ledgerd --name handcheck pack install $P/ref-trade-1.0.toml              # 1 made: its own rule, tighter
scripts/ledgerd --name handcheck pack remove ref-trade                           # its rule retired; the rest kept
scripts/ledgerd --name handcheck pack list                                       # country 1.0 and domain 1.1
tql status                                                                        # the same packs, with no restart

step "2.4 Reports and files a person can hand over"
tql report query --measures amount_total,line_count --group-by account --period $(TZ=Asia/Singapore date +%Y-%m)
tql report save --code cash-by-month --measures amount_in --group-by month --where "account = CASH"
tql report run --code cash-by-month
tql report render cash-by-month --format pdf --file cash.pdf
tql report render cash-by-month --format csv --file cash.csv
tql export entries --from $D --to $D --file entries.csv
tql export records party --file parties.csv
tql entry list --from $D --to $D
tql document render J-000005 --file sale.pdf
tql document render J-000005 --file sale2.pdf
sha512sum sale.pdf sale2.pdf

step "2.5 The agent works through its tools only"
tql actor add --code mei --kind person --key p1
tql role grant --actor mei --role manager --units ROOT --key p2
tql actor add --code mei-agent --kind agent --for mei --key a1
tql role grant --actor mei-agent --role back-office-agent --units ROOT --key a2
(umask 077; tql credential issue --actor mei-agent --label "Hand check" --key a3 \
  | jq -r .result.credential > ~/.ledger/handcheck/mei-agent.credential)
export LEDGER_CREDENTIAL_FILE=~/.ledger/handcheck/mei-agent.credential           # from here on, as the agent
tql actor me                                      # mei-agent, for mei: back-office-agent on ROOT
tql business describe                             # what there is, what it may do, what it may not read
tql describe journal post                         # the inputs, with examples
tql journal post --kind money --line account=CASH,amount_minor=600000,currency=SGD \
  --line account=SALES,amount_minor=-600000,currency=SGD --key big-1 --dry-run   # exit 3: it would be held
tql journal post --kind money --line account=CASH,amount_minor=600000,currency=SGD \
  --line account=SALES,amount_minor=-600000,currency=SGD --key big-1             # exit 3: APR-000001 and its link
tql approval approve --request APR-000001         # exit 5: an agent cannot approve

step "2.5 The owner, in a browser"
docker exec ledger-handcheck-tls cat /data/caddy/certificates/local/localhost/localhost.crt > "$W/leaf.crt"
docker exec ledger-handcheck-tls cat /data/caddy/pki/authorities/local/intermediate.crt > "$W/intermediate.crt"
openssl verify -CAfile ~/.ledger/handcheck/tls-root.crt -untrusted "$W/intermediate.crt" "$W/leaf.crt" | sed 's|.*/||'
spki="$(openssl x509 -in "$W/leaf.crt" -pubkey -noout | openssl pkey -pubin -outform der | openssl dgst -sha256 -binary | base64)"
node verification/M7/hand-check/owner-browser.js "$W" ~/.ledger/handcheck/owner-enrol.url https://localhost:7443 APR-000001 "$spki"
browser=$?

set -a; . ~/.ledger/handcheck/tql.env; set +a     # the owner again
tql approval get --request APR-000001             # committed: proposed_by mei-agent, on_behalf_of mei, decided_by owner
tql entry list --from $D --to $D                  # the journal posted: CASH 600000, SALES -600000

step "2.5 MCP: the same tools, the same rules"
(umask 077; printf 'Authorization: Bearer %s\n' "$(cat ~/.ledger/handcheck/mei-agent.credential)" > .dev/mcp.header)
curl -s -H @.dev/mcp.header -H 'content-type: application/json' -H 'accept: application/json, text/event-stream' \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/list"}' http://127.0.0.1:7461/mcp | jq '.result.tools | length'
curl -s -H @.dev/mcp.header -H 'content-type: application/json' -H 'accept: application/json, text/event-stream' \
  -d '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"approval_approve","arguments":{"request":"APR-000001"}}}' \
  http://127.0.0.1:7461/mcp | jq '.result.isError'
rm .dev/mcp.header

step "The rehearsal's own checks"
ok=1
[ "$browser" = 0 ] || { echo "NOT AS THE SHEET SAYS: the owner did not approve in the browser"; ok=0; }
status="$(tql approval get --request APR-000001 | jq -r .result.status)"
[ "$status" = committed ] || { echo "NOT AS THE SHEET SAYS: APR-000001 is $status"; ok=0; }
cash="$(tql balance list --account CASH | jq -r '.result.balances[] | select(.currency == "SGD") | .amount_minor')"
echo "CASH: $cash (25900 from check 1, and the approved 600000)"
[ "$cash" = 625900 ] || { echo "NOT AS THE SHEET SAYS: CASH is $cash"; ok=0; }
[ $ok = 1 ] || exit 1
echo "the rehearsal went as the sheet says"
