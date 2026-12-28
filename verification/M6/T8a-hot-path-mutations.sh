#!/usr/bin/env bash
# The tests of M6's task 8a, tested: each line below breaks, on purpose, a promise of the hot path or of the chain
# verified in parts:
# - a journal answers with the balances it touched;
# - every lookup of a sale has an index it can use;
# - the nightly verification goes part by part and finds what one statement would.
# Then the hot path's and the parts' tests are run. Every break must make at least one of them fail. The files are
# restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M6/T8a-hot-path-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
M=migrations/0035_hot_path.sql
J=crates/ledger-gate/src/jobs.rs
# kernel.write_entry is replaced by 0055 (M8, task 2a): its breaks point at the definition in force
D=migrations/0055_documents.sql
# M8 task 2b: kernel.write_entry, post_entry, append_event, reverse_event and reconcile are replaced by 0059
L0059=migrations/0059_valuation.sql
# kernel.write_entry is replaced in 0076 (M8, stock without a cost)
L0076=migrations/0076_stock_open.sql
# M8, the chain whole: these functions are replaced in 0082
L0082=migrations/0082_the_chain_whole.sql
# restated where a cost got its own day (M8)
L0103=migrations/0103_cost_on_its_day.sql
files="$L0103 $M $J $D migrations/0059_valuation.sql $L0076 $L0082"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo test -q -p ledger-gate --test hot_path --test verify_parts --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-gate --test hot_path --test verify_parts --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}

missed=0; caught=0
breaks() { # description, file, the text as it is (one line), the text broken
  local what="$1" src="$2" from="$3" to="$4" out failed
  # ONLY=<pattern>: run only the breaks whose description matches it
  if [ -n "${ONLY-}" ] && ! printf '%s\n' "$what" | grep -qE -- "$ONLY"; then return; fi
  if [ "$(grep -cF -- "$from" "$src")" != 1 ]; then echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return; fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  if git diff --quiet -- "$src"; then echo "NOT RUN  $what (the break changed nothing)"; missed=$((missed+1)); return; fi
  out="$(run_tests)"
  restore
  # a break that does not build proves nothing
  if grep -qE '^(NOBUILD|error: could not compile)' <<<"$out"; then echo "NOT RUN  $what (the broken code does not build)"; missed=$((missed+1)); return; fi
  failed="$(printf '%s\n' "$out" | grep -E '^FAIL ' | sed -E 's/^FAIL //' | sort -u)"
  if [ -n "$failed" ]; then
    caught=$((caught+1)); echo "CAUGHT   $what: $(printf '%s\n' "$failed" | wc -l) test(s) fail"; printf '%s\n' "$failed" | sed 's/^/           /'
  else
    missed=$((missed+1)); echo "MISSED   $what: no test fails"
  fi
}

breaks "a journal answers with no balances" $L0103 \
  "    'balances', touched)" "    'balances', '[]'::jsonb)"
breaks "a journal answers with every balance of its accounts" $L0103 \
  "             and coalesce(k.variant_id, '00000000-0000-0000-0000-000000000000'::uuid) = coalesce(l.variant_id, '00000000-0000-0000-0000-000000000000'::uuid)" "             and true"
breaks "a sale's balance is found by reading its account's balances" $L0103 \
  "        and coalesce(k.variant_id, '00000000-0000-0000-0000-000000000000'::uuid) = coalesce(bal.variant_id, '00000000-0000-0000-0000-000000000000'::uuid)" "        and k.variant_id is not distinct from bal.variant_id"
breaks "the balances have no index of their whole key" $M \
  'create index balance_lookup on kernel.balance (business_id, account_id,' 'create index balance_lookup on kernel.balance (business_id, currency,'
breaks "the state token reads a variant by its SKU, which no index serves" $M \
  "               where x.business_id = b and pg_catalog.upper(x.sku) = pg_catalog.upper(e.value ->> 'sku')" "               where x.business_id = b and x.sku = e.value ->> 'sku'"
breaks "the entries written are found by calling for the event on every row" $M \
  '     where e.business_id = foundation.current_business() and e.event_id = (select kernel.current_event_id())' '     where e.business_id = foundation.current_business() and e.event_id = kernel.current_event_id()'
breaks "the document statuses have no index by event" $M \
  'create index document_status_event_key on kernel.document_status (business_id, event_id);' 'select 1;'
breaks "a part does not continue from the hash before it" $J \
  '            .bind(hash.as_deref())' '            .bind(None::<&[u8]>)'
breaks "the job stops after the first part" $J \
  '            if after >= last || part["done"] == true {' '            if true {'
breaks "a part does not see an event missing" $L0082 \
  '    if e.seq <> expected then' \
  '    if false then'

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
