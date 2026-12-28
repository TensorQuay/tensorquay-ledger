#!/usr/bin/env bash
# The tests of M4, task 5, tested: each line below breaks approvals in one way, on purpose, and the tests of the gate,
# control and the service are run. Every break must make at least one test fail, and keep the code valid, so that it
# fails the test it is for (M2, task 2). The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   . .dev/local.env && scripts/dev-db up && verification/M4/T5-approvals-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
# M4, task 4 (30 November 2026): where a command lands is now found for every command (rules apply there), and a
# reply is built from what was done (with its warnings); the breaks that pointed at those lines point there now.
# M4, task 6 (30 November 2026): the person an agent acted for may now decide what it only proposed, so the
# proposer's check names that case; and migration 0021 replaces the trigger that keeps a decided request and the
# list of who may decide, so those two breaks point at 0021 (a break of 0020's copies would change nothing).
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
# these functions are replaced in 0080 (M8, erased means erased)
L0080=migrations/0080_erased_means_erased.sql
# M8, the chain whole: these functions are replaced in 0082
L0082=migrations/0082_the_chain_whole.sql
files="crates/ledger-gate/src/lib.rs migrations/0020_approvals.sql migrations/0021_expiry_propose.sql migrations/0023_hash_alg.sql migrations/0074_every_rule_that_held.sql $L0080 $L0082 migrations/0101_who_may_approve.sql"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# The migrations are built into the kernel crate, and the service's tests run the built tql: both are rebuilt first.
run_tests() {
  touch crates/ledger-kernel/src/lib.rs
  if ! scripts/capped cargo build -p tql -p ledgerd >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  # TESTS=<arguments>: a part of them, for a few breaks (what a part catches, all of them catch)
  scripts/capped cargo test ${TESTS:--p ledger-gate --test approvals} --no-fail-fast 2>&1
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

# control.approvers is restated where a request lands in no unit (M8, task 11)
WHO=migrations/0101_who_may_approve.sql
G=crates/ledger-gate/src/lib.rs
M=migrations/0020_approvals.sql
M21=migrations/0021_expiry_propose.sql
# M5 task 1c: a break that names $Lnnnn is re-pointed to the definition in force (a later migration replaced the first)
L0023=migrations/0023_hash_alg.sql
# M8, after the third fix: control.judge and pending_command_moves are replaced in 0074, every rule that held a request
L0074=migrations/0074_every_rule_that_held.sql
breaks "an agent may decide" $G \
  '        if principal.kind != "person" {' '        if false {'
breaks "the proposer may decide its own request" $G \
  '        if alone && let Some(other) = self.another_could(number, asked, others).await? {' '        if alone && number.is_empty() && let Some(other) = self.another_could(number, asked, others).await? {'
breaks "an approver need not reach where the command lands" $G \
  '        if !permit.reach.all && units.iter().any(|unit| !permit.reach.covers(unit)) {' '        if false && units.iter().any(|unit| !permit.reach.covers(unit)) {'
breaks "an approver's own limits are ignored" $G \
  '        within.map_err(|error| {' '        within.or(Ok::<(), ErrorBody>(())).map_err(|error| {'
breaks "the event forgets who approved" $G \
  '            event["approved_by"] = json!(approval.approver);' '            let _ = &approval.approver;'
breaks "the request stays pending after its approval" $G \
  '"status": "committed", "decided_by": approval.approver' '"status": "pending", "decided_by": approval.approver'
breaks "the rule that held a command also judges its approval" $L0074 \
  "       and not coalesce(facts -> 'except' ? x.code, false)" '       and true'
breaks "the chain leaves out who approved" $L0082 \
  'kernel.part('\''approved_by'\'', e.approved_by::text)' \
  'kernel.part('\''approved_by'\'', null)'
breaks "a decided request moves again" $L0080 \
  "  if old.status <> 'pending' then" '  if false then'
breaks "nobody is listed to decide" $WHO \
  "who.kind = 'person' and who.status = 'active'" "who.kind = 'nobody' and who.status = 'active'"

if run_tests | grep -qE '^(test .* \.\.\. FAILED$|NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks caught: $caught; missed: $missed"
[ "$missed" -eq 0 ] || exit 2
exit 1
