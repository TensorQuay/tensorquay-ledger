#!/usr/bin/env bash
# The tests of M2's fifth task, tested: each line below breaks documents (the migration or the gate) in one
# way, on purpose, and the tests of the gate and of the service are run. Every break must make at least one
# test fail. The file is restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   . .dev/local.env && scripts/dev-db up && verification/M2/T5-documents-mutations.sh
# or only the breaks whose description matches a pattern (grep -E), the others said to be NOT ASKED:
#   ONLY="hold" verification/M2/T5-documents-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
# M4, task 1 (30 November 2026) moved the commands into crates/ledger-gate/src/handlers/: the anchors that moved
# with them point there now, on the same faults.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
# restated where a cost got its own day (M8)
L0103=migrations/0103_cost_on_its_day.sql
files="$L0103 migrations/0008_documents.sql crates/ledger-gate/src/lib.rs crates/ledger-gate/src/handlers/journal.rs migrations/0011_org_units.sql migrations/0012_dimensions.sql migrations/0035_hot_path.sql migrations/0044_dated_postings.sql migrations/0055_documents.sql migrations/0059_valuation.sql migrations/0071_reach_journal.sql migrations/0076_stock_open.sql"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# The migrations are built into the kernel crate: touch it so that a broken migration is really the one tested.
run_tests() {
  touch crates/ledger-kernel/src/lib.rs
  # TESTS=<arguments>: a part of them, for a few breaks (what a part catches, all of them catch)
  scripts/capped cargo test ${TESTS:--p ledger-gate --test documents} --no-fail-fast 2>&1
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

M=migrations/0008_documents.sql
# M5 task 1c: a break that names $Lnnnn is re-pointed to the definition in force (a later migration replaced the first)
L0012=migrations/0012_dimensions.sql
L0011=migrations/0011_org_units.sql
L0035=migrations/0035_hot_path.sql
# the definitions of kernel.resolve_hold and kernel.reverse_event in force: M7's task 5d replaced them, with a day for the entry
L0044=migrations/0044_dated_postings.sql
# after 8b-4: replaced again in 0071, the journal's commands in reach
L0071=migrations/0071_reach_journal.sql
# M8 task 2a: kernel.write_entry, post_entry and create_document are replaced by 0055; their breaks point there
L0055=migrations/0055_documents.sql
# M8 task 2b: kernel.write_entry, post_entry, append_event, reverse_event and reconcile are replaced by 0059
L0059=migrations/0059_valuation.sql
# kernel.write_entry is replaced in 0076 (M8, stock without a cost)
L0076=migrations/0076_stock_open.sql
breaks "the counter does not move" $L0055 \
  'update kernel.numbering n set next_no = n.next_no + 1 where n.business_id = b and n.doc_type = doc_type;' 'perform 1;'
breaks "the counter is read without its lock" $L0055 \
  'select * into counter from kernel.numbering n where n.business_id = b and n.doc_type = doc_type for update;' 'select * into counter from kernel.numbering n where n.business_id = b and n.doc_type = doc_type;'
breaks "any move is allowed" $M \
  'if not exists (select 1 from kernel.workflow_move m' 'if false and not exists (select 1 from kernel.workflow_move m'
breaks "a person may make the kernel's moves" $M \
  'and m.to_status = to_status and m.by_kernel = by_kernel) then' 'and m.to_status = to_status) then'
breaks "the history keeps the old status" $M \
  'select b, doc_id, pg_catalog.max(s.seq) + 1, to_status, ev from kernel.document_status s' 'select b, doc_id, pg_catalog.max(s.seq) + 1, d.status, ev from kernel.document_status s'
breaks "the post of a hold opens a document of its own" $L0103 \
  "  elsif resolves is null then" "  elsif true then"
breaks "a posted hold's document stays pending" $L0071 \
  "doc_number := kernel.move_document(h.document_id, 'posted', true);" 'doc_number := null;'
breaks "a voided hold's document stays pending" $L0071 \
  "doc_number := kernel.move_document(h.document_id, 'voided', true);" 'doc_number := null;'
G=crates/ledger-gate/src/lib.rs
J=crates/ledger-gate/src/handlers/journal.rs
breaks "the reply of a journal names no document" $J \
  '"document": posted["document"],' ''

if run_tests | grep -qE '^(test .* \.\.\. FAILED$|NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks caught: $caught; missed: $missed"
echo "ran $asked of $all breaks"
[ "$asked" -gt 0 ] || { echo "no break matches: nothing is proved"; exit 2; }
[ "$missed" -eq 0 ] || exit 2
exit 1
