#!/usr/bin/env bash
# The tests of M2's eighth task, tested: each line below breaks erasing a person or merging parties (the migration or the gate) in one
# way, on purpose, and the tests of the gate and of the service are run. Every break must make at least one
# test fail. The file is restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   . .dev/local.env && scripts/dev-db up && verification/M2/T8-redact-merge-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
# M4, task 1 (30 November 2026) moved the commands into crates/ledger-gate/src/handlers/: the anchors that moved
# with them point there now, on the same faults.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
# these functions are replaced in 0080 (M8, erased means erased)
L0080=migrations/0080_erased_means_erased.sql
# restated where a cost got its own day (M8)
L0103=migrations/0103_cost_on_its_day.sql
files="$L0103 migrations/0010_redact_merge.sql migrations/0062_redact_merged.sql crates/ledger-gate/src/lib.rs crates/ledger-gate/src/handlers/privacy.rs migrations/0012_dimensions.sql migrations/0035_hot_path.sql migrations/0055_documents.sql migrations/0059_valuation.sql migrations/0076_stock_open.sql $L0080"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# The migrations are built into the kernel crate: touch it so that a broken migration is really the one tested.
run_tests() {
  touch crates/ledger-kernel/src/lib.rs
  # TESTS=<arguments>: a part of them, for a few breaks (what a part catches, all of them catch)
  scripts/capped cargo test ${TESTS:--p ledger-gate --test redact_merge} --no-fail-fast 2>&1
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

M=migrations/0010_redact_merge.sql
# M5 task 1c: a break that names $Lnnnn is re-pointed to the definition in force (a later migration replaced the first)
L0012=migrations/0012_dimensions.sql
L0035=migrations/0035_hot_path.sql
# M8 task 2b: kernel.write_entry, post_entry, append_event, reverse_event and reconcile are replaced by 0059
L0059=migrations/0059_valuation.sql
# kernel.write_entry is replaced in 0076 (M8, stock without a cost)
L0076=migrations/0076_stock_open.sql
# M8 fix (20 December 2026): kernel.redact_party is replaced by 0062, which erases the parties merged with it
L0062=migrations/0062_redact_merged.sql
breaks "only the current version is blanked" $L0080 \
  '   where v.business_id = b and v.party_id = any (ids);' '   where v.business_id = b and v.party_id = any (ids) and v.superseded_by_event_id is null;'
breaks "anyone may blank a version" $M \
  "  if pg_catalog.current_setting('ledger.redacting', true) = 'yes'" '  if true'
breaks "a merge moves no money" $M \
  '  if m_lines is not null then' '  if false then'
# M8 task 2a: kernel.write_entry, post_entry and create_document are replaced by 0055; their breaks point there
L0055=migrations/0055_documents.sql
breaks "a merged code does not lead to the survivor" $L0103 \
  '      select coalesce(p.merged_into_id, p.id) into pid from kernel.party p' '      select p.id into pid from kernel.party p'
breaks "a party may be merged twice" $M \
  '  if d.merged_into_id is not null then' '  if false then'
breaks "a party may be merged into a merged one" $M \
  '  if s.merged_into_id is not null then' '  if false then'
breaks "a party may be merged into itself" $M \
  '  if s.id = d.id then' '  if false then'
breaks "a party with holds may be merged" $M \
  '  if exists (select 1 from kernel.balance k where k.business_id = b and k.party_id = d.id' '  if false and exists (select 1 from kernel.balance k where k.business_id = b and k.party_id = d.id'
G=crates/ledger-gate/src/lib.rs
P=crates/ledger-gate/src/handlers/privacy.rs
breaks "a person may be erased without a reason" $P \
  '        reason_given(request)' '        let _ = reason_given(request); Ok(())'

if run_tests | grep -qE '^(test .* \.\.\. FAILED$|NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks caught: $caught; missed: $missed"
[ "$missed" -eq 0 ] || exit 2
exit 1
