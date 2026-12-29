#!/usr/bin/env bash
# Goods that came, or were lost, on an earlier day (milestone M8), tested: each line below breaks, on purpose, a promise of it. They stand
# on their day, in goods and in money; never in the future; by staff they wait; and what was sold since is said and keeps its cost.
# Every break must make at least one of the tests named in run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/earlier-delivery-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="sold" verification/M8/earlier-delivery-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
K=migrations/0102_goods_of_an_earlier_day.sql
M=crates/ledger-mod-stock/migrations/0012_earlier_day.sql
ONCE=crates/ledger-mod-stock/migrations/0018_a_price_asked_once.sql
L=crates/ledger-mod-stock/src/lib.rs
P=packs/domain/stock-1.5.toml
B=crates/ledger-sim/src/world/shop_busy.rs
# restated where a cost got its own day (M8)
NOW=crates/ledger-mod-stock/migrations/0013_cost_on_its_day.sql
# restated where what an undoing leaves is put right (M8)
L0104=migrations/0104_undone_goods.sql
# and what is received where goods got their tax
L0109=migrations/0109_tax_of_goods_received.sql
files="$L0109 $L0104 $NOW $K $M $L $P $B $ONCE"
for f in $files; do
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed (the module's migrations are built into it)
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p ledgerd -p tql -p ledger-sim >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-sim --lib --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test earlier_delivery --test dated_commands --test busy_world --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  { scripts/capped cargo test -p ledger-sim --lib --no-fail-fast shop_busy
    scripts/capped cargo test -p ledgerd --test earlier_delivery --test dated_commands --test busy_world --no-fail-fast; } 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}
missed=0; caught=0; matched=0
once() { # the text is in the file exactly once (it may span lines)
  [ "$(FROM="$2" perl -0ne 'print scalar(() = /\Q$ENV{FROM}\E/g)' "$1")" = 1 ]
}
# description, file, the text as it is, the text broken; and for a break in two places, the second text as it is and
# broken
breaks() {
  local what="$1" src="$2" from="$3" to="$4" from2="${5-}" to2="${6-}" out failed
  # ONLY=<words>: run only the breaks whose description holds them
  if [ -n "${ONLY-}" ] && [[ "$what" != *"$ONLY"* ]]; then return; fi
  matched=$((matched+1))
  if ! once "$src" "$from" || { [ -n "$from2" ] && ! once "$src" "$from2"; }; then
    echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return
  fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  [ -n "$from2" ] && FROM="$from2" TO="$to2" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  if git diff --quiet -- "$src"; then echo "NOT RUN  $what (the break changed nothing)"; missed=$((missed+1)); return; fi
  out="$(run_tests)"
  restore
  if grep -qE '^(NOBUILD|error: could not compile)' <<<"$out"; then echo "NOT RUN  $what (the broken code does not build)"; missed=$((missed+1)); return; fi
  failed="$(printf '%s\n' "$out" | grep -E '^FAIL ' | sed -E 's/^FAIL +//' | sort -u)"
  if [ -n "$failed" ]; then
    caught=$((caught+1)); echo "CAUGHT   $what: $(printf '%s\n' "$failed" | wc -l) test(s) fail"; printf '%s\n' "$failed" | sed 's/^/           /'
  else
    missed=$((missed+1)); echo "MISSED   $what: no test fails"
  fi
}

breaks 'the paper stands on today' $L0109 \
  ''\''unit'\'', loc.org_unit_id, '\''effective_at'\'', effective,' \
  ''\''unit'\'', loc.org_unit_id,'
breaks 'the goods stand on today' $L0109 \
  ''\''kind'\'', '\''quantity'\'', '\''effective_at'\'', effective,' \
  ''\''kind'\'', '\''quantity'\'','
breaks 'the money stands on today' $L0109 \
  ''\''kind'\'', '\''money'\'', '\''effective_at'\'', effective,' \
  ''\''kind'\'', '\''money'\'','
breaks 'goods of tomorrow are received' $L0109 \
  '  if effective > pg_catalog.clock_timestamp() then' \
  '  if effective is null then'
breaks 'a loss on the way before it was sent' $L0109 \
  '    if effective < of_doc.effective_at then' \
  '    if effective is null then'
breaks 'a loss forgets its day' $M \
  ''\''location'\'', m ->> '\''location'\'', '\''accounts'\'', mod_stock.accounts(), '\''effective_at'\'', m ->> '\''effective_at'\'',' \
  ''\''location'\'', m ->> '\''location'\'', '\''accounts'\'', mod_stock.accounts(),'
breaks 'a loss on the way forgets its day' $M \
  'mod_stock.accounts(), '\''effective_at'\'', m ->> '\''effective_at'\'', '\''of'\'', d.number,' \
  'mod_stock.accounts(), '\''of'\'', d.number,'
breaks 'a yes to the day is a yes to the cost' $ONCE \
  'coalesce((w.approved_by <> $2 or w.nobody_else) and w.about_cost, false) as another' \
  'coalesce(w.approved_by <> $2 or w.nobody_else, false) as another'
breaks 'a sale of before that came back hides what was sold since' $NOW \
  '              where k.business_id = b and k.from_document_id = d.id and k.kind = '\''refund_of'\'' and o.effective_at > came))' \
  '              where k.business_id = b and k.from_document_id = d.id and k.kind = '\''refund_of'\''))'
breaks 'what came back counts as sold' $NOW \
  'case when d.doc_type = '\''refund'\'' then -l.quantity else l.quantity end' \
  'case when d.doc_type = '\''refund'\'' then 0 else l.quantity end'
breaks 'what was sold before that day counts' $NOW \
  'd.effective_at > came and' \
  'd.effective_at is not null and'
breaks 'the cost of what was sold since is told to everybody' $L \
  '                "sold_since.cost_minor",' \
  ''
breaks 'nothing is said of a day whose cost changed' $NOW \
  '  if earlier and coalesce(settled, 0) <> 0 then' \
  '  if earlier and settled is null then'
breaks 'what is settled is said to keep its cost' $NOW \
  'case when coalesce(settled, 0) <> 0 then '\'', but' \
  'case when settled is null then '\'', but'
breaks 'a delivery that waited stands on the day of the yes' $L \
  'OPEN | "stock.receive" | "stock.adjust"' \
  'OPEN | "stock.adjust"'
breaks 'staff enter an earlier day unasked' $P \
  'condition = "date < today" # a back-dated delivery' \
  'condition = "date > today" # a back-dated delivery'
breaks 'the busy shop'\''s deliveries have no day' $B \
  '"lines": lines, "effective_at": self.zone.text(at)})' \
  '"lines": lines})'

[ "$matched" -gt 0 ] || { echo "no break holds ONLY=$ONLY" >&2; exit 64; }
if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
