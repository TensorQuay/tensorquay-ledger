#!/usr/bin/env bash
# The tests of M2's ninth task, tested: each line below breaks the kernel in one way, and only the random driver (KER-017)
# runs: 2000 commands through tql and the real service, compared with the answer key after each in one
# way, on purpose, and the tests of the gate and of the service are run. Every break must make at least one
# test fail. The file is restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   . .dev/local.env && scripts/dev-db up && verification/M2/T9-property-mutations.sh
# or only the breaks whose description matches a pattern (grep -E), the others said to be NOT ASKED:
#   ONLY="resol|part post|twice" verification/M2/T9-property-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
# restated where a cost got its own day (M8)
L0103=migrations/0103_cost_on_its_day.sql
# restated where what an undoing leaves is put right (M8)
L0104=migrations/0104_undone_goods.sql
files="$L0104 $L0103 migrations/0008_documents.sql migrations/0009_history.sql migrations/0010_redact_merge.sql migrations/0012_dimensions.sql migrations/0035_hot_path.sql migrations/0044_dated_postings.sql migrations/0055_documents.sql migrations/0059_valuation.sql migrations/0065_invoices.sql migrations/0071_reach_journal.sql migrations/0076_stock_open.sql"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# The migrations are built into the kernel crate: touch it so that a broken migration is really the one tested.
run_tests() {
  touch crates/ledger-kernel/src/lib.rs
  if ! scripts/capped cargo build -q -p tql -p ledger-sim >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledgerd --test property --no-fail-fast 2>&1
}

missed=0; caught=0; asked=0; all=0
if [ -n "${ONLY-}" ]; then echo "only the breaks that match: $ONLY"; else echo "every break is run: no ONLY is given"; fi
breaks() { # description, file, the text as it is, the text broken
  local what="$1" src="$2" from="$3" to="$4" out failed
  all=$((all+1))
  if [ -n "${ONLY-}" ] && ! printf '%s\n' "$what" | grep -qE -- "$ONLY"; then echo "NOT ASKED $what"; return; fi
  asked=$((asked+1))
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

W=migrations/0010_redact_merge.sql
# M5 task 1c: a break that names $Lnnnn is re-pointed to the definition in force (a later migration replaced the first)
L0012=migrations/0012_dimensions.sql
L0035=migrations/0035_hot_path.sql
# the definitions of kernel.resolve_hold and kernel.reverse_event in force: M7's task 5d replaced them, with a day for the entry
L0044=migrations/0044_dated_postings.sql
# M8 task 2a: kernel.write_entry, post_entry and create_document are replaced by 0055; their breaks point there
L0055=migrations/0055_documents.sql
# M8 task 2b: kernel.write_entry, post_entry, append_event, reverse_event and reconcile are replaced by 0059
L0059=migrations/0059_valuation.sql
# kernel.write_entry is replaced in 0076 (M8, stock without a cost)
L0076=migrations/0076_stock_open.sql
# M8 task 5b: reverse_event's reversal step is kernel.reverse_entries in 0065, and reverse_event is replaced there
L0065=migrations/0065_invoices.sql
# after 8b-4: replaced again in 0071, the journal's commands in reach
L0071=migrations/0071_reach_journal.sql
breaks "a posted entry may take what a hold reserved" $L0103 \
  'short := old_q + bal.dq - old_pq < 0 or old_m + bal.dm - old_pm < 0;' 'short := old_q + bal.dq < 0 or old_m + bal.dm < 0;'
breaks "a hold may reserve beyond what is available" $L0103 \
  'short := old_q - old_pq - bal.out_q < 0 or old_m - old_pm - bal.out_m < 0;' 'short := false;'
breaks "an entry need not balance for each item" $L0103 \
  'group by l.variant_id, l.sku having pg_catalog.sum(l.quantity) <> 0' 'group by l.variant_id, l.sku having false'
H=migrations/0008_documents.sql
breaks "resolving a hold releases nothing" $L0071 \
  'set quantity_pending_out = k.quantity_pending_out - r.out_q,' 'set quantity_pending_out = k.quantity_pending_out,'
breaks "a part post posts the whole hold" $L0071 \
  'else (pg_catalog.sign(l.quantity) * coalesce(part_q, pg_catalog.abs(l.quantity)))::text end,' 'else l.quantity::text end,'
breaks "a hold may be resolved twice" $L0071 \
  'where r.business_id = b and r.resolves_entry_id = h.id;' 'where false;'
R=migrations/0009_history.sql
breaks "a reversal repeats the lines" $L0104 \
  "'quantity', (-l.quantity)::text, 'amount_minor', -l.amount_minor," "'quantity', l.quantity::text, 'amount_minor', l.amount_minor,"
breaks "a journal may be reversed twice" $L0104 \
  '  select v.idempotency_key into done' '  select null into done'

if run_tests | grep -qE '^(test .* \.\.\. FAILED$|NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks caught: $caught; missed: $missed"
echo "ran $asked of $all breaks"
[ "$asked" -gt 0 ] || { echo "no break matches: nothing is proved"; exit 2; }
[ "$missed" -eq 0 ] || exit 2
exit 1
