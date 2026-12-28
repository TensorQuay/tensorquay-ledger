#!/usr/bin/env bash
# The tests of M2's sixth task, tested: each line below breaks history, its verification or reversal (the migration) in one
# way, on purpose, and the tests of the gate and of the service are run. Every break must make at least one
# test fail. The file is restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   . .dev/local.env && scripts/dev-db up && verification/M2/T6-history-mutations.sh
# or only the breaks whose description matches a pattern (grep -E), the others said to be NOT ASKED:
#   ONLY="reversed|second reversal|first event" verification/M2/T6-history-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
# M8, the chain whole: these functions are replaced in 0082
L0082=migrations/0082_the_chain_whole.sql
# M8, erased means erased: the triggers on the events are made anew in 0080
L0080=migrations/0080_erased_means_erased.sql
# restated where what an undoing leaves is put right (M8)
L0104=migrations/0104_undone_goods.sql
files="$L0104 migrations/0009_history.sql migrations/0023_hash_alg.sql migrations/0044_dated_postings.sql migrations/0055_documents.sql migrations/0059_valuation.sql migrations/0065_invoices.sql migrations/0071_reach_journal.sql $L0080 $L0082 migrations/0083_events_in_reach.sql"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# The migrations are built into the kernel crate: touch it so that a broken migration is really the one tested.
run_tests() {
  touch crates/ledger-kernel/src/lib.rs
  scripts/capped cargo test -p ledger-gate --test history --no-fail-fast 2>&1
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

M=migrations/0009_history.sql
# M5 task 1c: a break that names $Lnnnn is re-pointed to the definition in force (a later migration replaced the first)
L0023=migrations/0023_hash_alg.sql
# the definitions of kernel.resolve_hold and kernel.reverse_event in force: M7's task 5d replaced them, with a day for the entry
L0044=migrations/0044_dated_postings.sql
# M8 task 2b: kernel.write_entry, post_entry, append_event, reverse_event and reconcile are replaced by 0059
L0059=migrations/0059_valuation.sql
# M8 task 5b: reverse_event's reversal step is kernel.reverse_entries in 0065, and reverse_event is replaced there
L0065=migrations/0065_invoices.sql
# after 8b-4: replaced again in 0071, the journal's commands in reach
L0071=migrations/0071_reach_journal.sql
# replaced again in 0083, a linked document named only in reach
L0083=migrations/0083_events_in_reach.sql
breaks "the owner may remove events" $L0080 \
  'create trigger event_unchangeable before delete or truncate on kernel.event' 'create trigger event_unchangeable before truncate on kernel.event'
breaks "an attempt to change events that meets none of them is let through" $L0080 \
  'create trigger event_not_updated before update on kernel.event' 'create trigger event_not_updated before truncate on kernel.event'
breaks "entry lines may be changed or removed" $M \
  'create trigger entry_line_unchangeable before update or delete or truncate on kernel.entry_line' 'create trigger entry_line_unchangeable before truncate on kernel.entry_line'
breaks "verification does not recompute the hash" $L0082 \
  '  if kernel.event_hash(e, wrote) is distinct from e.hash then' \
  '  if false then'
breaks "verification does not see a gap" $L0082 \
  'if e.seq <> expected then' \
  'if false then'
breaks "verification does not check what an event points to" $L0082 \
  'if e.prev_hash is distinct from prev then' \
  'if false then'
breaks "a second reversal is not refused by its rule" $L0104 \
  '  select v.idempotency_key into done' '  select null into done'
breaks "a reversal repeats the lines instead of negating them" $L0104 \
  "'quantity', (-l.quantity)::text, 'amount_minor', -l.amount_minor," "'quantity', l.quantity::text, 'amount_minor', l.amount_minor,"
# M8 task 2a: kernel.write_entry, post_entry and create_document are replaced by 0055; their breaks point there
L0055=migrations/0055_documents.sql
breaks "the service role may write a reversing entry" $L0059 \
  "return kernel.write_entry(entry - 'reverses_entry_id' - 'document_id', null);" "return kernel.write_entry(entry - 'document_id', null);"
breaks "the reversed document stays posted" $L0083 \
  "    doc_number := kernel.move_document(doc::uuid, 'reversed', true);" '    doc_number := null;'
breaks "the reversal does not point to the first event" $L0104 \
  "perform pg_catalog.set_config('ledger.reverses_event_id', first_event::text, true);" 'perform 1;'
breaks "a hold may be reversed" $L0104 \
  "where e.business_id = b and e.event_id = first_event and e.phase = 'posted' and e.reverses_entry_id is null" 'where e.business_id = b and e.event_id = first_event and e.reverses_entry_id is null'

if run_tests | grep -qE '^(test .* \.\.\. FAILED$|NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks caught: $caught; missed: $missed"
echo "ran $asked of $all breaks"
[ "$asked" -gt 0 ] || { echo "no break matches: nothing is proved"; exit 2; }
[ "$missed" -eq 0 ] || exit 2
exit 1
