#!/usr/bin/env bash
# The tests of M2's third task, tested: each line below breaks who owes (the migration or the gate) in one
# way, on purpose, and the tests of the gate and of the service are run. Every break must make at least one
# test fail. The file is restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   . .dev/local.env && scripts/dev-db up && verification/M2/T3-owes-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
# restated where a cost got its own day (M8)
L0103=migrations/0103_cost_on_its_day.sql
files="$L0103 migrations/0006_who_owes.sql crates/ledger-gate/src/lib.rs migrations/0012_dimensions.sql migrations/0035_hot_path.sql migrations/0055_documents.sql migrations/0059_valuation.sql migrations/0076_stock_open.sql"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# The migrations are built into the kernel crate: touch it so that a broken migration is really the one tested.
run_tests() {
  touch crates/ledger-kernel/src/lib.rs
  # TESTS=<arguments>: a part of them, for a few breaks (what a part catches, all of them catch)
  scripts/capped cargo test ${TESTS:--p ledger-gate --test owes} --no-fail-fast 2>&1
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

M=migrations/0006_who_owes.sql
# M5 task 1c: a break that names $Lnnnn is re-pointed to the definition in force (a later migration replaced the first)
L0012=migrations/0012_dimensions.sql
L0035=migrations/0035_hot_path.sql
# M8 task 2a: kernel.write_entry, post_entry and create_document are replaced by 0055; their breaks point there
L0055=migrations/0055_documents.sql
# M8 task 2b: kernel.write_entry, post_entry, append_event, reverse_event and reconcile are replaced by 0059
L0059=migrations/0059_valuation.sql
# kernel.write_entry is replaced in 0076 (M8, stock without a cost)
L0076=migrations/0076_stock_open.sql
breaks "a party that does not exist is let through" $L0103 \
  "perform kernel.invalid(pg_catalog.format('line %s: the party %s does not exist', n, line ->> 'party'));" 'perform 1;'
breaks "a balance is updated for every party at once" $L0103 \
  "and coalesce(k.party_id, '00000000-0000-0000-0000-000000000000'::uuid) = coalesce(bal.party_id, '00000000-0000-0000-0000-000000000000'::uuid);" ';'
breaks "the line forgets its party" $L0103 \
  '         l.currency, l.party_id, l.dims, l.values_variant_id, l.values_quantity' '         l.currency, null::uuid, l.dims, l.values_variant_id, l.values_quantity'
breaks "a refusal does not say for whom" $L0103 \
  "'asked', asked_q::numeric(28, 4)::text, 'party', bal.party_code))," "'asked', asked_q::numeric(28, 4)::text)),"
breaks "a new balance is opened for no party" $L0103 \
  'values (b, bal.account_id, bal.variant_id, bal.currency, bal.party_id, 0, 0, ev);' 'values (b, bal.account_id, bal.variant_id, bal.currency, null, 0, 0, ev);'
G=crates/ledger-gate/src/lib.rs
breaks "balance.list ignores the party asked for" $G \
  'and ($3::text is null or upper(p.code) = upper($3)) \' 'and ($3::text is null or true) \'
breaks "a balance does not show its party" $G \
  'balance["party"] = json!(party);' 'let _ = party;'
# (Not broken: the party in state.hash. The hash also covers the last event, which already differs whenever the
# parties do, so no test can see it from outside; it is kept for the shape of the record.)

if run_tests | grep -qE '^(test .* \.\.\. FAILED$|NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks caught: $caught; missed: $missed"
[ "$missed" -eq 0 ] || exit 2
exit 1
