#!/usr/bin/env bash
# The tests of M6's task 2, tested: each line below breaks, on purpose, a promise of the nightly jobs:
# - every balance reconciled, posted and pending-out, quantity and money, open holds only;
# - clean data writes nothing;
# - a difference opens one task;
# - the verification recorded and a break raised;
# - only the job writes the report or the checkpoint;
# - a nightly kind due once a night, within its window, in the service's loop too.
# Then the nightly and job tests at the gate and the first day through the real service are run. Every break must make
# at least one of them fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M6/T2-nightly-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
J=crates/ledger-gate/src/jobs.rs
G=crates/ledger-gate/src/lib.rs
S=crates/ledgerd/src/serve.rs
N=migrations/0032_nightly.sql
# M8 task 2b: kernel.write_entry, post_entry, append_event, reverse_event and reconcile are replaced by 0059
L0059=migrations/0059_valuation.sql
# restated where what an undoing leaves is put right (M8)
L0104=migrations/0104_undone_goods.sql
MANY=migrations/0113_many_articles.sql
files="$L0104 $J $G $S $N migrations/0059_valuation.sql migrations/0087_last_job_runs.sql $MANY"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p tql -p ledger-sim >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-gate --test jobs --test nightly --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test first_day --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-gate --test nightly --test jobs --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledgerd --test first_day --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}

missed=0; caught=0
breaks() { # description, file, the text as it is (one line), the text broken
  local what="$1" src="$2" from="$3" to="$4" out failed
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

breaks "posted money is not reconciled" $MANY \
  '        or coalesce(c.amount_posted_minor, 0) <> coalesce(c.posted_m, 0)' '        or false'
breaks "posted quantities are not reconciled" $MANY \
  '   where coalesce(c.quantity_posted, 0) <> coalesce(c.posted_q, 0)' '   where false'
breaks "pending-out money is not reconciled" $MANY \
  '        or coalesce(c.amount_pending_out_minor, 0) <> coalesce(c.pending_m, 0))' '        or false)'
breaks "a resolved hold still counts as open" $MANY \
  '       and not exists (select 1 from kernel.entry r where r.business_id = e.business_id and r.resolves_entry_id = e.id)' '       and true'
breaks "clean data writes a report" $J \
  '        if count == 0 {' '        if count == usize::MAX {'
breaks "a difference already open opens a second task" $L0104 \
  "    if not exists (select 1 from control.task t where t.business_id = b and t.kind = 'reconcile'" "    if true or not exists (select 1 from control.task t where t.business_id = b and t.kind = 'reconcile'"
breaks "the verification is not recorded" $J \
  '        self.job_command("audit.checkpoint", checkpoint, &format!("checkpoint:{run}"))' '        self.job_command("audit.nothing", checkpoint, &format!("checkpoint:{run}"))'
breaks "a broken chain raises no task" $N \
  "  if (d ->> 'ok')::boolean then" "  if true then"
breaks "anyone writes the job's report or checkpoint" $G \
  '        if (jobs::JOB_ONLY.contains(&command) || handler.job_only()) && principal.kind != "job" {' '        if false && (jobs::JOB_ONLY.contains(&command) || handler.job_only()) && principal.kind != "job" {'
# M8: control.nightly_due is replaced by 0087, which asks control.last_night for the hour
L0087=migrations/0087_last_job_runs.sql
breaks "a nightly kind is due all day" $L0087 \
  "  select now < n.until" "  select true"
breaks "a nightly kind runs again after a done run" $L0087 \
  "                        and r.status = 'done' and r.finished_at >= n.due)" "                        and false)"
# 7 December 2026 (the correction, design m6-foundation-exit.md): the pass over the kinds moved from the service's loop
# to the gate (run_due_jobs); the same fault, where the code is now. It was caught by the first day's record only, which
# has one event too many at night whatever the code; the gate's test of a pass catches it at any hour
breaks "a pass runs a nightly kind whenever" $J \
  '                Ok(false) => continue,' '                Ok(false) => pass.push((kind, self.run_job(kind, worker).await)),'

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
