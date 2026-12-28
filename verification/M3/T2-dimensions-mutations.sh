#!/usr/bin/env bash
# The tests of M3's second task, tested: each line below breaks dimensions in one way, on purpose, and
# the tests of dimensions are run. Every break must make at least one test fail, and keep the migration valid, so
# that it fails the test it is for (M2, task 2). The file is restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   . .dev/local.env && scripts/dev-db up && verification/M3/T2-dimensions-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
# restated where a cost got its own day (M8)
L0103=migrations/0103_cost_on_its_day.sql
files="$L0103 migrations/0012_dimensions.sql migrations/0035_hot_path.sql migrations/0055_documents.sql migrations/0059_valuation.sql migrations/0076_stock_open.sql"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# The migrations are built into the kernel crate: touch it so that a broken migration is really the one tested.
run_tests() {
  touch crates/ledger-kernel/src/lib.rs
  scripts/capped cargo test -p ledger-gate --test dimensions --no-fail-fast 2>&1
}

missed=0; caught=0
breaks() { # description, file, the text as it is, the text broken
  local what="$1" src="$2" from="$3" to="$4" out failed
  # ONLY=<pattern>: run only the breaks whose description matches it
  if [ -n "${ONLY-}" ] && ! printf '%s\n' "$what" | grep -qE -- "$ONLY"; then return; fi
  if [ "$(grep -cF -- "$from" "$src")" != 1 ]; then echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return; fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  out="$(run_tests)"
  restore
  # a break that does not build proves nothing
  if grep -qE '^(NOBUILD|error: could not compile)' <<<"$out"; then echo "NOT RUN  $what (the broken code does not build)"; missed=$((missed+1)); return; fi
  failed="$(printf '%s\n' "$out" | grep -E '^test .* \.\.\. FAILED$' | sed -E 's/^test (.*) \.\.\. FAILED$/\1/' | sort -u)"
  if [ -n "$failed" ]; then
    caught=$((caught+1)); echo "CAUGHT   $what: $(printf '%s\n' "$failed" | wc -l) test(s) fail"; printf '%s\n' "$failed" | sed 's/^/           /'
  else
    missed=$((missed+1)); echo "MISSED   $what: no test fails"
  fi
}

# A break must be written on one line: the check that it is there exactly once reads each line as its own pattern.

M=migrations/0012_dimensions.sql
L0035=migrations/0035_hot_path.sql
# M8 task 2b: kernel.write_entry, post_entry, append_event, reverse_event and reconcile are replaced by 0059
L0059=migrations/0059_valuation.sql
# kernel.write_entry is replaced in 0076 (M8, stock without a cost)
L0076=migrations/0076_stock_open.sql
breaks "a retired dimension takes new lines" $M \
  "      if dim.status = 'retired' then" '      if false then'
breaks "a dimension of documents tags entry lines" $M \
  "      if dim.applies_to = 'documents' then" '      if false then'
breaks "the kernel takes two values of one dimension" $M \
  "      if pg_catalog.jsonb_typeof(pair.value) <> 'string' then" '      if false then'
breaks "a closed value takes new lines" $M \
  "      if val.status = 'closed' then" '      if false then'
breaks "a value's days are ignored" $M \
  '      if (val.valid_from is not null and day < val.valid_from) or (val.valid_to is not null and day > val.valid_to) then' '      if false then'
breaks "the day is Greenwich's, not the business's" $M \
  '  select (effective at time zone x.time_zone)::date into day from foundation.business x where x.id = b;' "  select (effective at time zone 'UTC')::date into day from foundation.business x where x.id = b;"
# M8 task 2a: kernel.write_entry, post_entry and create_document are replaced by 0055; their breaks point there
L0055=migrations/0055_documents.sql
breaks "the dims of a new document are not checked" $L0103 \
  '    perform kernel.check_dims(effective);' '    perform 1;'
breaks "the dims are not kept" $L0103 \
  '         l.currency, l.party_id, l.dims, l.values_variant_id, l.values_quantity' "         l.currency, l.party_id, '{}'::jsonb, l.values_variant_id, l.values_quantity"
breaks "a reversal and a hold's post lose the dims" $M \
  '  if e.source_id is not null then' '  if false then'
breaks "a value's code may be used twice" $M \
  '  if exists (select 1 from foundation.dimension_value y where y.business_id = b and y.dimension_code = dim.code and y.code = code) then' '  if false then'
breaks "retiring does nothing" $M \
  "  update foundation.dimension x set status = 'retired' where x.business_id = b and x.code = d ->> 'dimension';" "  update foundation.dimension x set status = x.status where x.business_id = b and x.code = d ->> 'dimension';"
breaks "closing a value does nothing" $M \
  "  update foundation.dimension_value y set status = 'closed'" '  update foundation.dimension_value y set status = y.status'

if run_tests | grep -qE '^(test .* \.\.\. FAILED$|NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks caught: $caught; missed: $missed"
[ "$missed" -eq 0 ] || exit 2
exit 1
