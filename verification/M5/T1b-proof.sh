#!/usr/bin/env bash
# The proof end to end of M5's task 1b (decision 0009): the shop world's first 14 days run by the release before the
# switch, the upgrade, and its last 14 days run by this release. Then:
#   - `tql audit verify` passes over every event of the 28 days, and the latest hash is a SHA-512;
#   - the balances at the end equal the answer key's last day end;
#   - the owner's credential from day 1 (SHA-256) and one issued after the upgrade (SHA-512) both sign in.
#
# The release before is built from the commit given, into a folder of its own:
#   git worktree add ../ledger-wt-old <commit>; cp -r .dev ../ledger-wt-old/
#   (cd ../ledger-wt-old && CARGO_TARGET_DIR=<old> scripts/capped cargo build -p ledgerd -p tql)
#   . .dev/local.env && scripts/dev-db up && scripts/capped cargo build
#   verification/M5/T1b-proof.sh <old>/debug
# No credential is printed: each is in a file only its owner can read.
set -u
cd "$(dirname "$0")/../.."
OLD="${1:?the folder of the release before (ledgerd and tql)}"
NEW=target/debug
DB=ledger_t1b_proof
WORK="$(mktemp -d)"
chmod 700 "$WORK"
step() { printf '\n### %s\n' "$*"; }
fail() { echo "FAILED: $*"; exit 1; }

if docker exec ledger-dev-db psql -U postgres -Atc "select 1 from pg_database where datname = '$DB'" | grep -q 1; then
  fail "a database '$DB' is already there: not touched; drop it first"
fi
set -a; . .dev/db.env; set +a            # the database settings, into this shell only; nothing is printed
export LEDGER_DB_NAME=$DB
PORT="$(scripts/free-port)"
export LEDGER_URL="http://127.0.0.1:$PORT"
SERVICE=""
serve() { # the service of a release, in the background, until it answers
  LEDGER_LISTEN="127.0.0.1:$PORT" "$1/ledgerd" serve > /dev/null 2>&1 &
  SERVICE=$!
  for _ in $(seq 100); do (exec 3<>"/dev/tcp/127.0.0.1/$PORT") 2>/dev/null && return 0; sleep 0.1; done
  fail "the service of $1 did not answer"
}
stop() { [ -n "$SERVICE" ] && kill -TERM "$SERVICE" 2>/dev/null && wait "$SERVICE" 2>/dev/null; SERVICE=""; }
tidy() {
  stop
  docker exec ledger-dev-db psql -U postgres -qc "drop database if exists $DB with (force)"
  rm -rf "$WORK"
  echo "tidied: the service stopped; the database and the credential files are gone"
}
trap tidy EXIT

step "The world, split at the end of 14 December"
target/debug/ledger-sim tql-file --profile shop-tiny --days 28 > "$WORK/all.tql"
# a line without a date (the setup) goes first; a comment goes with the line after it
awk -v first="$WORK/first.tql" -v last="$WORK/last.tql" '
  /^#/ { held = held $0 "\n"; next }
  { day = ""; if (match($0, /--effective-at [0-9-]+/)) day = substr($0, RSTART + 15, 10)
    out = (day == "" || day <= "2026-12-14") ? first : last
    printf "%s%s\n", held, $0 > out; held = "" }' "$WORK/all.tql"
echo "lines: $(grep -vc '^#' "$WORK/all.tql") in all; $(grep -vc '^#' "$WORK/first.tql") before the upgrade, $(grep -vc '^#' "$WORK/last.tql") after"

step "Days 1 to 14: the release before"
docker exec ledger-dev-db psql -U postgres -qc "create database $DB owner ledger_owner"
"$OLD/ledgerd" migrate | tail -1
"$OLD/ledgerd" init --business "Bugis Shoes" --time-zone Asia/Singapore --credential-file "$WORK/owner.credential" > /dev/null
export LEDGER_CREDENTIAL_FILE="$WORK/owner.credential"
serve "$OLD"
"$OLD/tql" apply -f "$WORK/first.tql" > "$WORK/first.out" 2>&1; echo "apply, release before: exit $? (refusals the file expects are part of the world)"
tail -1 "$WORK/first.out"
stop

step "The upgrade"
"$NEW/ledgerd" migrate | tail -1
serve "$NEW"
"$NEW/tql" credential issue --actor owner --label after-the-upgrade --key t1b-after --output json > "$WORK/issued.json"
jq -r '.result.credential' "$WORK/issued.json" > "$WORK/after.credential"
chmod 600 "$WORK/after.credential"
grep -qE '^tqk1_[0-9a-f]{32}_[0-9a-f]{64}$' "$WORK/after.credential" || fail "no credential was issued after the upgrade"
echo "a credential was issued after the upgrade (its secret is in a file, not printed)"

step "Days 15 to 28: this release"
"$NEW/tql" apply -f "$WORK/last.tql" > "$WORK/last.out" 2>&1; echo "apply, this release: exit $?"
tail -1 "$WORK/last.out"

step "The chain over the 28 days"
"$NEW/tql" audit verify --output json > "$WORK/verify.json"
jq -c '.result | {ok, events, latest_hash_length: (.latest_hash | length)}' "$WORK/verify.json"
[ "$(jq -r '.result.ok' "$WORK/verify.json")" = true ] || fail "the chain does not verify"
[ "$(jq -r '.result.latest_hash | length' "$WORK/verify.json")" = 128 ] || fail "the latest hash is not a SHA-512"
docker exec ledger-dev-db psql -U postgres -d $DB -Atc \
  "select hash_alg, count(*), min(seq), max(seq) from kernel.event group by hash_alg order by min(seq)" | sed 's/^/labels: /'

step "The balances against the answer key's last day end"
target/debug/ledger-sim world --profile shop-tiny --days 28 --day-ends \
  | awk '/^== /{block=""; next} {block = block $0 "\n"} END{printf "%s", block}' | sort > "$WORK/key.tsv"
# as the answer key writes a balance: quantity in ten-thousandths, money in minor units; a zero is not listed
"$NEW/tql" balance list --output json | jq -r '.result.balances[]
  | (if .sku then ((.quantity | tonumber) * 10000 | round) else .amount_minor end) as $v
  | select($v != 0)
  | [.account, (if .sku then "quantity" else "money" end), (.sku // .currency), (.party // "-"), ($v | tostring)]
  | @tsv' | sort > "$WORK/ledger.tsv"
if diff "$WORK/key.tsv" "$WORK/ledger.tsv" > "$WORK/balances.diff"; then
  echo "the balances equal the answer key: $(wc -l < "$WORK/key.tsv") lines"
else
  head -20 "$WORK/balances.diff"; fail "the balances differ from the answer key"
fi

step "Both credentials sign in"
for which in owner after; do
  LEDGER_CREDENTIAL_FILE="$WORK/$which.credential" "$NEW/tql" status get --output json > "$WORK/$which.status" 2>&1 \
    && echo "$which: signs in" || fail "$which does not sign in"
done
docker exec ledger-dev-db psql -U postgres -d $DB -Atc \
  "select label, hash_alg, length(secret_digest) from foundation.credential order by created_at" | sed 's/^/credential: /'

echo
echo "PROOF PASSED"
