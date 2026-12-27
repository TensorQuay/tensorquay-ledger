#!/usr/bin/env bash
# The tests of M6's task 1, tested: each line below breaks, on purpose, a promise of the jobs:
# - one worker at a time per kind;
# - a dead worker's run abandoned and its work done once;
# - a run recorded with what it did;
# - every write by the actor `job`;
# - every kind run by the service's loop.
# Then the job tests are run, at the gate and through `ledgerd` (with the fault points), with the follow-ups through the
# real service. Every break must make at least one of them fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M6/T1-jobs-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
J=crates/ledger-gate/src/jobs.rs
G=crates/ledger-gate/src/lib.rs
S=crates/ledgerd/src/serve.rs
M=migrations/0031_jobs.sql
files="$J $G $S $M"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p tql >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-gate --test jobs --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --features fault-points --test jobs --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test follow_ups --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-gate --test jobs --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledgerd --features fault-points --test jobs --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledgerd --test follow_ups --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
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

breaks "a second worker runs a kind another holds" $J \
  '        if !locked {' '        if false && !locked {'
breaks "a dead worker's run is never abandoned" $M \
  "   where r.business_id = b and r.kind = job_begin.kind and r.status = 'running';" "   where r.business_id = b and r.kind = job_begin.kind and r.status = 'running' and false;"
breaks "a run that did its work is recorded as failed" $J \
  '            Ok(outcome) => ("done", outcome),' '            Ok(outcome) => ("failed", outcome),'
breaks "a run does not say what it did" $J \
  '            Ok(outcome) => ("done", outcome),' '            Ok(_) => ("done", json!({"count": 0})),'
breaks "expiry is written by the owner, not the job" $G \
  '                &Principal::built_in("job"),' '                &Principal::built_in("owner"),'
# 7 December 2026 (the correction, design m6-foundation-exit.md): the pass over the kinds moved from the service's loop
# to the gate (run_due_jobs); the same fault, where the code is now
breaks "a pass runs only expiry" $J \
  '        for kind in self.job_kinds() {' '        for kind in ["expire"] {'
breaks "a kind's work is not run" $J \
  '            "expire" => self.expire_due().await.map(|count| json!({"count": count})),' '            "expire" => Ok(json!({"count": 0})),'

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
