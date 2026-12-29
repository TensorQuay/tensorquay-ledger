#!/usr/bin/env bash
# What is left when something undone had been sold from (milestone M8), tested: each line below breaks, on purpose, a promise of it. Nothing
# on hand is worth nothing, goods are worth a cost that was paid, a cost undone is forgotten, and the night's check asks.
# Every break must make at least one of the tests named in run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/undone-goods-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="undone" verification/M8/undone-goods-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
K=migrations/0104_undone_goods.sql
# and what is received where goods got their tax
L0109=migrations/0109_tax_of_goods_received.sql
J=crates/ledger-gate/src/handlers/journal.rs
# M8: what a closed shop sold; it restates functions of the files above, and their breaks point there
L0112=migrations/0112_closed_shops_sales.sql
MANY=migrations/0113_many_articles.sql
files="$L0109 $K $J $L0112 $MANY"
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
     || ! scripts/capped cargo test -q -p ledgerd --test earlier_delivery --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-gate --lib --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  { scripts/capped cargo test -p ledger-gate --lib --no-fail-fast an_undoing_tells
    scripts/capped cargo test -p ledgerd --test earlier_delivery --no-fail-fast; } 2>&1 \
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

breaks 'nothing is put right' $K \
  '    perform kernel.put_right(entries, day);' \
  '    perform 1;'
breaks 'goods left are worth whatever is left' $K \
  '    elsif held_at < paid.least_paid * pg_catalog.abs(k.on_hand) - paid.rounding' \
  '    elsif held_at < paid.least_paid * pg_catalog.abs(k.on_hand) - 1000000000'
breaks 'a cost undone is remembered' $K \
  'set amount_minor = fits, last_receipt_cost_minor = paid.last_paid, below_zero_cost_minor' \
  'set amount_minor = fits, below_zero_cost_minor'
breaks 'what is short stands at the cost just undone' $K \
  'short_at := pg_catalog.round(fits::numeric / k.on_hand)::bigint;' \
  'short_at := k.last_receipt;'
breaks 'goods given back bring a cost undone' $L0112 \
  '  if restock and goods > 0 then' \
  '  if false then'
breaks 'a delivery looks at sizes that are not short' $K \
  '    continue when came is not null and k.on_hand >= 0;' \
  '    continue when false;'
breaks 'what is short still keeps a cost undone' $L0109 \
  '  if kind = '\''receipt'\'' and exists (select 1 from pg_temp.valuation_book k where k.on_hand < 0) then' \
  '  if false then'
breaks 'a delivery undone is still a cost paid' $L0109 \
  '       and not exists (select 1 from kernel.entry r where r.business_id = e.business_id and r.reverses_entry_id = e.id)' \
  '       and true'
breaks 'undone as of its day, the difference stands before the sales' $K \
  'select greatest(day, pg_catalog.max(e.effective_at)) into known_at' \
  'select day into known_at'
breaks 'a delivery'\''s lines all cost what its first did' $L0109 \
  '               where n.nth = c.nth),' \
  '               where n.nth = 1),'
breaks 'a cent of rounding is told' $K \
  '       and not (g.on_hand < 0 and' \
  '       and not (false and'
breaks 'a cent of rounding is left behind' $K \
  '      fits := pg_catalog.round(short_at * k.on_hand)::bigint;' \
  '      fits := fits;'
breaks 'the cost of goods is written, its balance not' $K \
  'g.amount_posted_minor + excluded.amount_posted_minor, version' \
  'g.amount_posted_minor, version'
breaks 'an undoing'\''s own entry can be undone' $K \
  '     and not (e.document_id is null and exists (select 1 from kernel.entry r where r.business_id = b and r.event_id = first_event' \
  '     and not (false and exists (select 1 from kernel.entry r where r.business_id = b and r.event_id = first_event'
breaks 'a settling is taken back before it was there' $K \
  '(effective #>> '\''{}'\'')::timestamptz < o.effective_at' \
  'false'
breaks 'the answer says nothing of it' $K \
  '  if righted is not null then' \
  '  if righted is null and false then'
breaks 'the night doesn'\''t ask what is short' $MANY \
  '        or (t.units < 0 and pg_catalog.abs(' \
  '        or (false and pg_catalog.abs('
breaks 'the cost put right is told to everybody' $J \
  '        .costing(&["put_right.cost_minor"])' \
  '        .costing(&[])'

[ "$matched" -gt 0 ] || { echo "no break holds ONLY=$ONLY" >&2; exit 64; }
if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
