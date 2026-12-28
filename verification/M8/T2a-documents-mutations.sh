#!/usr/bin/env bash
# The tests of M8's task 2a tested: each line below breaks, on purpose, documents in the kernel (design
# m8-shop-track.md, section 14.3, "Breaks"). Each break is tested by ledger-kernel's documents tests and the kernel's
# function tests. Every break must make at least one of them fail. The file is restored after each.
#
# Run from the root of the repository, with the development database up, every file it changes known to git and
# nothing unstaged in it:
#   CARGO_BUILD_JOBS=8 verification/M8/T2a-documents-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
M=migrations/0055_documents.sql
# M8 task 2b: kernel.write_entry, post_entry, append_event, reverse_event and reconcile are replaced by 0059
L0059=migrations/0059_valuation.sql
# kernel.write_entry is replaced in 0076 (M8, stock without a cost)
L0076=migrations/0076_stock_open.sql
# M8 task 5a: kernel.make_document is replaced by 0064 (it takes a party)
L0064=migrations/0064_sales.sql
L0083=migrations/0083_events_in_reach.sql
# M8 task 5c: kernel.write_document_lines is replaced by 0066 (a line keeps its cost and the line it gives back)
L0066=migrations/0066_refunds.sql
# task 9a restates these functions: their breaks are made where they are now
OK=migrations/0090_orders.sql
# restated where a cost got its own day (M8)
L0103=migrations/0103_cost_on_its_day.sql
files="$L0103 $M migrations/0059_valuation.sql $L0064 $L0066 $L0076 $L0083 $OK"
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
  if ! scripts/capped cargo test -q -p ledger-kernel --test documents --test functions --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-kernel --test documents --test functions --no-fail-fast 2>&1 | failed_of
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
breaks "write_entry takes a document of any event" $L0103 \
  '    if doc.created_event_id <> ev then' \
  '    if false then'
breaks "post_entry does not strip document_id" $L0059 \
  "  return kernel.write_entry(entry - 'reverses_entry_id' - 'document_id', null);" \
  "  return kernel.write_entry(entry - 'reverses_entry_id', null);"
breaks "the type-order check dropped" $M \
  '  if last is not null and doc_type collate "C" < last collate "C" then' \
  '  if false then'
breaks "the counter's lock dropped" $M \
  '  select * into counter from kernel.numbering n where n.business_id = b and n.doc_type = doc_type for update;' \
  '  select * into counter from kernel.numbering n where n.business_id = b and n.doc_type = doc_type;'
breaks "the outside reference's index not unique" $OK \
  'create unique index document_outside_ref on kernel.document' \
  'create index document_outside_ref on kernel.document'
breaks "the lines' sums unchecked" $L0066 \
  '  if d.total_minor is not null and (sum_total <> d.total_minor or sum_tax <> d.tax_minor) then' \
  '  if false then'
breaks "the lines' tax unchecked" $L0066 \
  '(sum_total <> d.total_minor or sum_tax <> d.tax_minor)' \
  '(sum_total <> d.total_minor)'
breaks "lines written for a document of any event" $L0066 \
  '  if d.created_event_id <> ev then' \
  '  if false then'
breaks "lines written twice" $L0066 \
  '  if exists (select 1 from kernel.document_line l where l.business_id = b and l.document_id = document_id) then' \
  '  if false then'
breaks "a document with totals and no lines commits" $M \
  '  if new.total_minor is not null' \
  '  if false'
breaks "the link kind unchecked" $M \
  '  if not exists (select 1 from kernel.link_kind k where k.business_id = b and k.kind = kind' \
  '  if false and not exists (select 1 from kernel.link_kind k where k.business_id = b and k.kind = kind'
breaks "a link from a document of any event" $M \
  '  if f.created_event_id <> ev then' \
  '  if false then'
breaks "a document linked to itself" $M \
  '  if from_id = to_id then' \
  '  if false then'
breaks "a link changed" $M \
  'create trigger document_link_unchangeable before update or delete or truncate on kernel.document_link' \
  'create trigger document_link_unchangeable before truncate on kernel.document_link'
breaks "make_document granted to ledger_app" $M \
  '-- ---------------------------------------------------------------- kernel.write_document_lines' \
  'grant execute on function kernel.make_document(jsonb) to ledger_app;'
breaks "source without outside reference accepted" $OK \
  "  if (doc ->> 'source' is null) <> (doc ->> 'outside_ref' is null) then" \
  "  if false then"

echo "caught $caught, missed $missed"
[ "$missed" = 0 ] && exit 1 || exit 2
