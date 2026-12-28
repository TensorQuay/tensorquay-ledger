#!/usr/bin/env bash
# The tests of M2's fourth task, tested: each line below breaks holds (the migration, the gate or the answer key) in one
# way, on purpose, and the tests of the gate and of the service are run. Every break must make at least one
# test fail. The file is restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   . .dev/local.env && scripts/dev-db up && verification/M2/T4-holds-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
# M4, task 1 (30 November 2026) moved the commands into crates/ledger-gate/src/handlers/: the anchors that moved
# with them point there now, on the same faults.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
# restated where a cost got its own day (M8)
L0103=migrations/0103_cost_on_its_day.sql
files="$L0103 migrations/0007_holds.sql crates/ledger-gate/src/lib.rs crates/ledger-sim/src/answer.rs crates/ledger-gate/src/handlers/journal.rs migrations/0008_documents.sql migrations/0012_dimensions.sql migrations/0035_hot_path.sql migrations/0044_dated_postings.sql migrations/0055_documents.sql migrations/0059_valuation.sql migrations/0071_reach_journal.sql migrations/0076_stock_open.sql"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# The migrations are built into the kernel crate: touch it so that a broken migration is really the one tested.
run_tests() {
  touch crates/ledger-kernel/src/lib.rs
  # TESTS=<arguments>: a part of them, for a few breaks (what a part catches, all of them catch)
  scripts/capped cargo test ${TESTS:--p ledger-gate -p ledger-sim --test holds} --no-fail-fast 2>&1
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

M=migrations/0007_holds.sql
# M5 task 1c: a break that names $Lnnnn is re-pointed to the definition in force (a later migration replaced the first)
L0008=migrations/0008_documents.sql
L0012=migrations/0012_dimensions.sql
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
breaks "a hold may reserve more than is available" $L0103 \
  'short := old_q - old_pq - bal.out_q < 0 or old_m - old_pm - bal.out_m < 0;' 'short := false;'
breaks "a posted entry may take what a hold reserved" $L0103 \
  'short := old_q + bal.dq - old_pq < 0 or old_m + bal.dm - old_pm < 0;' 'short := old_q + bal.dq < 0 or old_m + bal.dm < 0;'
breaks "a hold reserves nothing" $L0103 \
  'quantity_pending_out = k.quantity_pending_out + case when is_pending then bal.out_q else 0 end,' 'quantity_pending_out = k.quantity_pending_out,'
breaks "a hold posts at once" $L0103 \
  'quantity_posted = k.quantity_posted + case when is_pending then 0 else bal.dq end,' 'quantity_posted = k.quantity_posted + bal.dq,'
breaks "resolving a hold releases nothing" $L0071 \
  'set quantity_pending_out = k.quantity_pending_out - r.out_q,' 'set quantity_pending_out = k.quantity_pending_out,'
breaks "more than the hold may be posted" $L0071 \
  'if coalesce(part_q, part_m) <= 0 or part_q > held_q or part_m > held_m then' 'if false then'
breaks "a part of uneven lines may be posted" $L0071 \
  'if uneven then' 'if false then'
breaks "a posted entry is taken for a hold" $L0071 \
  "if h.phase <> 'pending' then" 'if false then'
breaks "a hold may be resolved twice" $L0071 \
  'where r.business_id = b and r.resolves_entry_id = h.id;' 'where false;'
breaks "a part post posts the whole hold" $L0071 \
  'else (pg_catalog.sign(l.quantity) * coalesce(part_q, pg_catalog.abs(l.quantity)))::text end,' 'else l.quantity::text end,'
breaks "the service role may write an entry that resolves a hold" $M \
  'grant execute on function kernel.resolve_hold(jsonb) to ledger_app;' 'grant execute on function kernel.resolve_hold(jsonb) to ledger_app; grant execute on function kernel.write_entry(jsonb, uuid) to ledger_app;'
G=crates/ledger-gate/src/lib.rs
J=crates/ledger-gate/src/handlers/journal.rs
breaks "the reply does not name the hold" $J \
  'result["hold"] = json!(step.key);' 'let _ = step.key;'
breaks "the job worker expires holds that are not due" $G \
  "and e.phase = 'pending' and e.expires_at <= clock_timestamp()" "and e.phase = 'pending' and e.expires_at is not null"
breaks "an expiry gives no reason" $G \
  'reason: Some("expired".into()),' 'reason: None,'
breaks "a preview needs a key" $G \
  'None if dry_run => "dry-run",' 'None if false => "dry-run",'
A=crates/ledger-sim/src/answer.rs
breaks "the answer key's floor ignores reservations" $A \
  'let amount = &(posted - self.pending_out.get(key).copied().unwrap_or(0));' 'let amount = posted;'
breaks "the answer key lets a hold take what is reserved" $A \
  'if self.no_negative.contains(account) && posted - reserved - take < 0 {' 'if self.no_negative.contains(account) && posted - take < 0 {'
breaks "the answer key resolves a hold twice" $A \
  'if hold.state != HoldState::Pending {' 'if false {'

if run_tests | grep -qE '^(test .* \.\.\. FAILED$|NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks caught: $caught; missed: $missed"
[ "$missed" -eq 0 ] || exit 2
exit 1
