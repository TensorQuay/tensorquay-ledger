#!/usr/bin/env bash
# What lies on the shelf (milestone M8), tested: each line below breaks, on
# purpose, a promise of it. Every break must make at least one of the tests named in run_tests fail. The files are restored after
# each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/shelf-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="promised" verification/M8/shelf-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
M=crates/ledger-mod-stock/migrations/0014_shelf_by_class.sql
R=crates/ledger-mod-stock/src/shelf.rs
P=packs/domain/stock-1.5.toml
files="$M $R $P"
for f in $files; do
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed (the module's migrations are built into it)
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo test -q -p ledgerd --test shelf --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  scripts/capped cargo test -p ledgerd --test shelf --no-fail-fast 2>&1 \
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

breaks 'an article that isn'\''t there gives no answer' $M \
  'select p.id, v.id from places p join kernel.item_variant v on v.business_id = b and v.id = any (wanted)' \
  'select p.id, v.id from places p join kernel.item_variant v on v.business_id = b and false'
breaks 'a closed article answers with none' $M \
  "select p.id, v.id from places p join kernel.item_variant v on v.business_id = b and v.id = any (wanted) and v.status = 'open'" \
  "select p.id, v.id from places p join kernel.item_variant v on v.business_id = b and v.id = any (wanted)"
breaks 'what is promised counts as free' $M \
  "'free', (r.on_hand - r.promised)::text" \
  "'free', r.on_hand::text"
breaks 'what is on its way isn'\''t told' $M \
  "and d.status = 'in_transit'" \
  "and d.status = 'never'"
breaks 'another shop'\''s shelf is told' $M \
  "a.kind = 'quantity' and foundation.sees_unit(a.org_unit_id)" \
  "a.kind = 'quantity'"
breaks 'a place out of reach is told from one that isn'\''t there' $M \
  '       and foundation.sees_unit(a.org_unit_id);' \
  '       ;'
breaks 'a barcode finds nothing' $M \
  "or v.barcode = asked ->> 'sku')" \
  "or false)"
breaks 'the way to a shop is a shelf' $M \
  "       and mod_stock.kind_of(b, a.id) <> 'in-transit' and (place.id is null or a.id = place.id)" \
  "       and (place.id is null or a.id = place.id)"
breaks 'the other shop is told though nobody said so' $M \
  "coalesce(mod_stock.setting('stock.other_shops'), 'false') = 'true'" \
  "true"
breaks 'an agent is told of the other shop' $M \
  "x.business_id = b and x.kind = 'person'" \
  "x.business_id = b"
breaks 'the last one over there is just one of many' $M \
  "when o.free = 1 then 'last one' " \
  ""
breaks 'what is promised over there is offered' $M \
  "pg_catalog.sum(k.quantity_posted - k.quantity_pending_out)" \
  "pg_catalog.sum(k.quantity_posted)"
breaks 'the other shop is told for one place asked for' $M \
  "  if told and place.id is null" \
  "  if told"
breaks 'the hint is told to who can'\''t set it' $R \
  '                if may.is_ok() {' \
  '                if may.is_ok() || true {'
breaks 'a page begins again where it ended' $M \
  '> (after_place, after_sku)' \
  '>= (after_place, after_sku)'
breaks 'a page that is just full says there is more' $R \
  '                && rows.len() as i64 > most' \
  '                && rows.len() as i64 >= most'
breaks 'a barcode goes before the number' $M \
  "order by pg_catalog.upper(v.sku) = pg_catalog.upper(asked ->> 'sku') desc limit 1;" \
  "order by pg_catalog.upper(v.sku) = pg_catalog.upper(asked ->> 'sku') limit 1;"
breaks 'the last page says there is more' $R \
  'answer["more"] = json!(more);' \
  'answer["more"] = json!(more || most > 0);'
breaks 'the assistant doesn'\''t read the shelf' $P \
  'resource = "read:stock.list"' \
  'resource = "read:stock.low"'

breaks 'the other shop has a line for its stockroom' $M \
  'group by u.id, u.code, u.name, v.sku) o;' \
  'group by u.id, u.code, u.name, v.sku, a.id) o;'
breaks 'half a piece is the last one' $M \
  "when o.free = 1 then 'last one'" \
  "when o.free <= 1 then 'last one'"
breaks 'a service is asked for in the other shop' $M \
  "       and (i.kind = 'good' or exists (select 1 from kernel.valuation w where w.business_id = b and w.variant_id = v.id));" \
  "       and true;"
breaks 'the hint is of one page' $M \
  "        and after_place is null and pg_catalog.jsonb_array_length(answer -> 'rows') <= most" \
  '        and true'

[ "$matched" -gt 0 ] || { echo "no break holds ONLY=$ONLY" >&2; exit 64; }
if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
