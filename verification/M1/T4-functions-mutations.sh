#!/usr/bin/env bash
# The tests of M1's fourth task, tested: each line below breaks the kernel functions in one way, on purpose, and
# the tests of ledger-kernel are run. Every break must make at least one
# test fail. The file is restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   . .dev/local.env && scripts/dev-db up && verification/M1/T4-functions-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
# M8, the chain whole: these functions are replaced in 0082
L0082=migrations/0082_the_chain_whole.sql
# restated where a cost got its own day (M8)
L0103=migrations/0103_cost_on_its_day.sql
files="$L0103 migrations/0003_kernel_functions.sql migrations/0011_org_units.sql migrations/0023_hash_alg.sql migrations/0012_dimensions.sql migrations/0035_hot_path.sql migrations/0055_documents.sql migrations/0059_valuation.sql migrations/0076_stock_open.sql $L0082"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
run_tests() { touch crates/ledger-kernel/src/lib.rs; scripts/capped cargo test -p ledger-kernel --test functions --no-fail-fast 2>&1; }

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

F=migrations/0003_kernel_functions.sql
# M5 task 1c: a break that names $Lnnnn is re-pointed to the definition in force (a later migration replaced the first)
L0012=migrations/0012_dimensions.sql
L0011=migrations/0011_org_units.sql
L0023=migrations/0023_hash_alg.sql
L0035=migrations/0035_hot_path.sql
# M8 task 2a: kernel.write_entry, post_entry and create_document are replaced by 0055; their breaks point there
L0055=migrations/0055_documents.sql
# M8 task 2b: kernel.write_entry, post_entry, append_event, reverse_event and reconcile are replaced by 0059
L0059=migrations/0059_valuation.sql
# kernel.write_entry is replaced in 0076 (M8, stock without a cost)
L0076=migrations/0076_stock_open.sql
breaks "an entry need not balance for an item" $L0103 \
  'group by l.variant_id, l.sku having pg_catalog.sum(l.quantity) <> 0' 'group by l.variant_id, l.sku having false'
breaks "an entry need not balance in a currency" $L0103 \
  'group by l.currency having pg_catalog.sum(l.amount_minor) <> 0' 'group by l.currency having false'
breaks "an account may go below zero whatever it allows" $L0103 \
  "if not bal.allow_negative and short then" "if false then"
breaks "a balance moves by the opposite of its lines" $L0103 \
  "set quantity_posted = k.quantity_posted + case when is_pending then 0 else bal.dq end," "set quantity_posted = k.quantity_posted - case when is_pending then 0 else bal.dq end,"
breaks "a refusal leaves without its facts" $F \
  "detail = pg_catalog.jsonb_build_object('rule', rule, 'facts', facts)::text;" "detail = pg_catalog.jsonb_build_object('rule', rule)::text;"
breaks "a transaction may write two events" $L0082 \
  '  if pg_catalog.current_setting('\''ledger.event_written'\'', true) = '\''yes'\'' then' \
  '  if false then'
breaks "a used key may be used again" $L0082 \
  'if exists (select 1 from kernel.event e where e.business_id = b and e.idempotency_key = key) then' \
  'if false then'
breaks "an event does not carry the hash of the one before" $L0082 \
  '  r.prev_hash := last.hash;' \
  '  r.prev_hash := null;'
breaks "a code may be used twice" $L0011 \
  "if exists (select 1 from kernel.account a where a.business_id = b and pg_catalog.upper(a.code) = pg_catalog.upper(code)) then" 'if false then'
# (Tried and dropped: removing the function's own check that a money account has a currency changes nothing, because
# the table's rule refuses the row and the function reports that as invalid input. Defence in depth, not a gap.)
breaks "a record the table refuses comes back as a raw database error" $L0011 \
  "perform kernel.invalid(pg_catalog.format('account %s is not well formed', code));" 'raise;'
breaks "an unknown account is not named" $L0103 \
  "perform kernel.invalid(pg_catalog.format('line %s: the account %s does not exist', n, coalesce(line ->> 'account', '(none)')));" "perform kernel.invalid('a line is wrong');"
breaks "the service role may not call the functions" $F \
  'grant execute on function kernel.post_entry(jsonb) to ledger_app;' '-- (no grant)'

if run_tests | grep -qE '^(test .* \.\.\. FAILED$|NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks caught: $caught; missed: $missed"
[ "$missed" -eq 0 ] || exit 2
exit 1
