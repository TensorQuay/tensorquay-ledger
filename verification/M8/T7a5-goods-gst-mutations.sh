#!/usr/bin/env bash
# The tax of goods received (milestone M8, task 7a, SGP-006), tested: each line below breaks a promise of it on purpose: whether the tax is
# claimed or part of the cost, its rounding and its day, the paper a tax return reads, and who is told. Every break must make at least one
# of the tests named in run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/T7a5-goods-gst-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="rounded" verification/M8/T7a5-goods-gst-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
K=migrations/0109_tax_of_goods_received.sql
L=crates/ledger-mod-stock/src/lib.rs
G=crates/ledger-gate/src/tax_returns.rs
files="$K $L $G"
for f in $files; do
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p ledgerd >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test gst_return --test costs_in_answers --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  { scripts/capped cargo test -p ledgerd --test gst_return --no-fail-fast 2>&1
    scripts/capped cargo test -p ledgerd --test costs_in_answers --no-fail-fast -- the_tax_of_goods nobody_without_the_class 2>&1; } \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}

missed=0; caught=0
once() { # the text is in the file exactly once (it may span lines)
  [ "$(FROM="$2" perl -0ne 'print scalar(() = /\Q$ENV{FROM}\E/g)' "$1")" = 1 ]
}
# description, file, the text as it is, the text broken; and for a break in two places, the second text as it is and
# broken
breaks() {
  local what="$1" src="$2" from="$3" to="$4" from2="${5-}" to2="${6-}" out failed
  # ONLY=<words>: run only the breaks whose description holds them
  if [ -n "${ONLY-}" ] && [[ "$what" != *"$ONLY"* ]]; then return; fi
  if ! once "$src" "$from" || { [ -n "$from2" ] && ! once "$src" "$from2"; }; then
    echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return
  fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  [ -n "$from2" ] && FROM="$from2" TO="$to2" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  if git diff --quiet -- "$src"; then echo "NOT RUN  $what (the break changed nothing)"; missed=$((missed+1)); return; fi
  out="$(run_tests)"
  restore
  # a break that does not build proves nothing
  if grep -qE '^(NOBUILD|error: could not compile)' <<<"$out"; then echo "NOT RUN  $what (the broken code does not build)"; missed=$((missed+1)); return; fi
  failed="$(printf '%s\n' "$out" | grep -E '^FAIL ' | sed -E 's/^FAIL +//' | sort -u)"
  if [ -n "$failed" ]; then
    caught=$((caught+1)); echo "CAUGHT   $what: $(printf '%s\n' "$failed" | wc -l) test(s) fail"; printf '%s\n' "$failed" | sed 's/^/           /'
  else
    missed=$((missed+1)); echo "MISSED   $what: no test fails"
  fi
}

breaks 'who isn'\''t registered claims the tax' $K \
  'claims[i] := t.claimable and registered is distinct from '\''false'\'';' \
  'claims[i] := t.claimable;'
breaks 'a blocked code is claimed' $K \
  'claims[i] := t.claimable and registered is distinct from '\''false'\'';' \
  'claims[i] := registered is distinct from '\''false'\'';'
breaks 'tax not claimed is left out of the cost' $K \
  'amount := nets[n] + case when claims[n] then 0 else taxes[n] end;' \
  'amount := nets[n];'
breaks 'tax claimed is in the cost as well' $K \
  'amount := nets[n] + case when claims[n] then 0 else taxes[n] end;' \
  'amount := nets[n] + taxes[n];'
breaks 'each line rounded by itself' $K \
  '          taxes[places[i]] := shares[i];' \
  '          shares[i] := pg_catalog.round(worth[i] * rates[places[1]] / 100)::bigint; taxes[places[i]] := shares[i];'
breaks 'the tax is taken out of the cost, not put on it' $K \
  'rates[places[1]] / 100)::bigint, worth);' \
  'rates[places[1]] / (100 + rates[places[1]]))::bigint, worth);'
breaks 'the rate of today' $K \
  'rates[i] := kernel.tax_rate_on(code, day);' \
  'rates[i] := kernel.tax_rate_on(code, pg_catalog.now()::date);'
breaks 'the day by another clock' $K \
  'select (effective at time zone x.time_zone)::date into day from' \
  'select (effective at time zone '\''UTC'\'')::date into day from'
breaks 'registered or not as of today' $K \
  'registered := kernel.sale_setting('\''tax.registered'\'', day);' \
  'registered := kernel.sale_setting('\''tax.registered'\'', pg_catalog.now()::date);'
breaks 'a code for sales is taken' $K \
  'if not found or t.applies_to not in ('\''purchase'\'', '\''both'\'') then' \
  'if not found then'
breaks 'the refusal offers the code of who isn'\''t registered' $K \
  'and x.code is distinct from outside)' \
  'and x.code is not null)'
breaks 'a registered shop buys as one that isn'\''t' $K \
  'if registered = '\''true'\'' and code = outside then' \
  'if registered = '\''nobody'\'' and code = outside then'
breaks 'the supplier is owed no tax' $K \
  '    total := total + claimed;' \
  '    total := total + claimed; mlines := mlines || pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object('\''account'\'', acc ->> '\''received'\'', '\''amount_minor'\'', claimed, '\''currency'\'', inv.currency), pg_catalog.jsonb_build_object('\''account'\'', inv.code, '\''amount_minor'\'', -claimed, '\''currency'\'', inv.currency));'
breaks 'the paper has no lines for the return' $K \
  '          '\''tax_code'\'', codes[n], '\''tax_rate'\'',' \
  '          '\''tax_code'\'', null, '\''tax_rate'\'','
breaks 'the paper'\''s line is without its tax' $K \
  ''\''total_minor'\'', nets[n] + taxes[n],' \
  ''\''total_minor'\'', nets[n] + taxes[n] * 0,'
breaks 'every receipt gets lines and a total' $K \
  'coded := coded or codes[n] is not null;' \
  'coded := true;'
breaks 'an article in small letters is not found' $K \
  ''\''sku'\'', (select x.sku from kernel.item_variant x where x.business_id = b and pg_catalog.upper(x.sku) = pg_catalog.upper(line ->> '\''sku'\'')),' \
  ''\''sku'\'', (select x.sku from kernel.item_variant x where x.business_id = b and x.sku = line ->> '\''sku'\''),'
breaks 'the answer says claimed of what isn'\''t' $K \
  ''\''tax_claimed'\'', case when codes[n] is not null then claims[n] end,' \
  ''\''tax_claimed'\'', case when codes[n] is not null then true end,'
breaks 'an undoing takes the tax out of what was paid' $K \
  'case when x.line ->> '\''tax_claimed'\'' = '\''false'\''' \
  'case when x.line ->> '\''tax_claimed'\'' = '\''nobody'\'''
breaks 'an undoing counts the claimed tax as paid for the goods' $K \
  'case when x.line ->> '\''tax_claimed'\'' = '\''false'\''' \
  'case when x.line ->> '\''tax_claimed'\'' is not null'
breaks 'an undoing takes one line'\''s tax for another'\''s' $K \
  'pg_catalog.row_number() over (order by x.at) as nth' \
  'pg_catalog.row_number() over (order by x.at desc) as nth'
breaks 'a person who supplies is named to everybody' $K \
  'case when p.kind = '\''organisation'\'' or foundation.holds_class('\''personal'\'') then v.name end' \
  'v.name'
breaks 'a supplier'\''s name is told to who may read persons only' $K \
  'case when p.kind = '\''organisation'\'' or foundation.holds_class('\''personal'\'') then v.name end' \
  'case when foundation.holds_class('\''personal'\'') then v.name end'
breaks 'nobody writes down that a person'\''s name was told' $G \
  '        if personal {' \
  '        if false && personal {'
breaks 'the tax is told to who may not read costs' $L \
  '"lines.tax_minor",' \
  '"settled_minor",'
breaks 'what is owed is told to who may not read costs' $L \
  '"owed_minor",' \
  '"settled_minor",'

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
