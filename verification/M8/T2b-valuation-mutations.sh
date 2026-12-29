#!/usr/bin/env bash
# The tests of M8's task 2b tested: each line below breaks, on purpose, valuation in the kernel (design
# m8-shop-track.md, section 16.2, "Breaks"). Each break is tested by ledger-kernel's valuation tests, with the
# documents and function tests. Every break must make at least one of them fail. The file is restored after each.
#
# Run from the root of the repository, with the development database up, every file it changes known to git and
# nothing unstaged in it:
#   CARGO_BUILD_JOBS=8 verification/M8/T2b-valuation-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
M=migrations/0059_valuation.sql
# kernel.write_entry is replaced in 0076 (M8, stock without a cost)
L0076=migrations/0076_stock_open.sql
# M8 task 5b: reverse_event's reversal step is kernel.reverse_entries in 0065
L0065=migrations/0065_invoices.sql
# M8, the chain whole: these functions are replaced in 0082
L0082=migrations/0082_the_chain_whole.sql
# restated where a cost got its own day (M8)
L0103=migrations/0103_cost_on_its_day.sql
# restated where what an undoing leaves is put right (M8)
L0104=migrations/0104_undone_goods.sql
MANY=migrations/0113_many_articles.sql
files="$L0104 $L0103 $M $L0065 $L0076 $L0082 $MANY"
for f in $files; do
  # restore is `git checkout`: a file git does not know would keep its break (found in task 1a)
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
failed_of() { sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'; }
run_kernel() {
  # the migrations are embedded in the crate: its build script rebuilds it when one changes
  if ! scripts/capped cargo test -q -p ledger-kernel --test documents --test functions --test valuation --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-kernel --test valuation --test documents --test functions --no-fail-fast 2>&1 | failed_of
}

missed=0; caught=0
breaks() { # description, file, the text as it is (one line), the text broken; run by $runner
  local what="$1" src="$2" from="$3" to="$4" out failed
  # ONLY=<pattern>: run only the breaks whose description matches it
  if [ -n "${ONLY-}" ] && ! printf '%s\n' "$what" | grep -qE -- "$ONLY"; then return; fi
  if [ "$(grep -cF -- "$from" "$src")" != 1 ]; then echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return; fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  if git diff --quiet -- "$src"; then echo "NOT RUN  $what (the break changed nothing)"; missed=$((missed+1)); return; fi
  out="$(run_$runner)"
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

runner=kernel
breaks "a sale costs the last receipt's cost, not the average" $M \
  '      average := pg_catalog.round(k.amount::numeric / k.on_hand)::bigint;' \
  '      average := coalesce(k.last_receipt, pg_catalog.round(k.amount::numeric / k.on_hand)::bigint);'
breaks "the last units leave the remainder behind" $M \
  '        line_amount := k.amount + pg_catalog.round(average * beyond)::bigint;' \
  '        line_amount := pg_catalog.round(average * units)::bigint;'
breaks "an account not flagged takes a valued line" $L0103 \
  '        if not acc.valued_by_variant then' \
  '        if false then'
breaks "a flagged account takes a line with no variant" $L0103 \
  '      elsif acc.valued_by_variant then' \
  '      elsif false then'
breaks "lock_valuations locks in the order given" $M \
  '     order by v.id' \
  '     order by pg_catalog.array_position(array(select pg_catalog.jsonb_array_elements_text(skus)), v.sku)'
breaks "units cross the boundary without the lock" $L0103 \
  '          perform kernel.refuse('"'"'valuation.not-locked'"'"', pg_catalog.jsonb_build_object('"'"'sku'"'"', crossing.sku),' \
  '          perform pg_catalog.concat('"'"'valuation.not-locked'"'"', pg_catalog.jsonb_build_object('"'"'sku'"'"', crossing.sku),'
breaks "the units need not agree" $L0082 \
  '      if k.valued_units <> k.crossed_units then' \
  '      if false then'
breaks "a reversal leaves the valuation as it was" $M \
  '    k.amount := k.amount + amount;' \
  '    k.amount := k.amount;'
breaks "a reversal reverses only the event's first entry" $L0104 \
  '    first_written := coalesce(first_written, written);' \
  '    first_written := coalesce(first_written, written); exit;'
breaks "the nightly rebuild leaves the valuations out" $MANY \
  '     where x.business_id = b and x.amount_minor <> coalesce(v.m, 0))' \
  '     where false)'
breaks "the event's result leaves out the cost" $L0082 \
  '                 coalesce(event -> '\''result'\'', '\''{}'\''::jsonb) || pg_catalog.jsonb_build_object('\''valuation'\'', valued));' \
  '                 coalesce(event -> '\''result'\'', '\''{}'\''::jsonb));'
breaks "a restock sets the last receipt's cost" $M \
  '    if how = '"'"'receipt'"'"' then' \
  '    if true then'
breaks "a receipt does not cover units sold below zero" $M \
  '    if k.on_hand < 0 then' \
  '    if false then'
breaks "the cost account's line is not added" $L0103 \
  '    if (priced ->> '"'"'cost_minor'"'"')::bigint <> 0 then' \
  '    if false then'
breaks "a line's cost account is ignored" $L0103 \
  "        if line -> 'values' ? 'cost_account' then" \
  '        if false then'
breaks "a journal may value a variant" $M \
  '     and exists (select 1 from pg_catalog.jsonb_array_elements(entry -> '"'"'lines'"'"') x where x ? '"'"'values'"'"') then' \
  '     and false then'
breaks "lock_valuations granted to ledger_app" $M \
  '-- ---------------------------------------------------------------- kernel.value_line' \
  'grant execute on function kernel.lock_valuations(jsonb) to ledger_app;'

echo "caught $caught, missed $missed"
[ "$missed" = 0 ] && exit 1 || exit 2
