#!/usr/bin/env bash
# The tests of M4, task 6, tested: each line below breaks expiry or "propose only" in one way, on purpose, and the
# tests of the gate, control and the service are run. Every break must make at least one test fail, and keep the code valid, so that it
# fails the test it is for (M2, task 2). The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   . .dev/local.env && scripts/dev-db up && verification/M4/T6-expiry-propose-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
# these functions are replaced in 0080 (M8, erased means erased)
L0080=migrations/0080_erased_means_erased.sql
files="crates/ledger-gate/src/lib.rs crates/ledger-control/src/lib.rs migrations/0021_expiry_propose.sql migrations/0074_every_rule_that_held.sql $L0080 migrations/0101_who_may_approve.sql"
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
  scripts/capped cargo test ${TESTS:--p ledger-gate --test expiry --test approvals} --no-fail-fast 2>&1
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
C=crates/ledger-control/src/lib.rs
M=migrations/0021_expiry_propose.sql
# M8, after the third fix: control.pending_command_moves is replaced in 0074, every rule that held a request
L0074=migrations/0074_every_rule_that_held.sql
breaks "a command its asker may only propose runs" $G \
  '        if approval.is_none() && !permit.runs_at(&landed) {' '        if false && !permit.runs_at(&landed) {'
breaks "a permission that only proposes counts as one that runs" $C \
  '            .filter(|g| g.actor == actor && matches(g) && !(running && g.propose))' '            .filter(|g| g.actor == actor && matches(g))'
breaks "a command landing on no unit runs on a permission that only proposes" $C \
  '        self.may_run && (self.runs.all || landed.iter().all(|unit| self.runs.covers(unit)))' '        (self.runs.all || landed.iter().all(|unit| self.runs.covers(unit)))'
breaks "the person an agent acted for may not decide what it proposed" $G \
  '        let proposed = rules::own_person_decides(asked["rules"].as_array().into_iter().flatten());' '        let proposed = false;'
breaks "the person an agent acted for may decide what a rule held" $G \
  '        let proposed = rules::own_person_decides(asked["rules"].as_array().into_iter().flatten());' '        let proposed = true;'
breaks "one who may only propose the command decides it" $G \
  '        if !permit.runs_at(&units) {' '        if false {'
breaks "a permission to decide that only proposes decides" $G \
  '            if !own && !permit.runs_at(&[]) {' '            if false {'
breaks "the person is left off the list of a proposal" $G \
  '            let own = rules::own_person_decides(codes.iter().copied());' '            let own = false;'
breaks "a permission that only proposes is listed to decide" $WHO \
  '             and not p.propose' '             and true'
breaks "propose is not kept" $M \
  "              coalesce((p ->> 'propose')::boolean, false), ev)" '              false, ev)'
breaks "a request past its time moves at the door" $L0080 \
  "  if new.status <> 'expired' and old.expires_at <= pg_catalog.clock_timestamp() then" '  if false then'
breaks "a request is expired before its time" $M \
  '  if asked.expires_at > pg_catalog.clock_timestamp() then' '  if false then'
breaks "the job's round finds no request" $M \
  '     and p.expires_at <= pg_catalog.clock_timestamp()' '     and false'
breaks "an expired request is closed as rejected" $M \
  "     set status = 'expired', decided_by = (select a.id from foundation.actor a where a.business_id = b and a.code = 'job')," "     set status = 'rejected', decided_by = (select a.id from foundation.actor a where a.business_id = b and a.code = 'job'),"
breaks "the job's key is not expire:<request>" $G \
  '                Some(&format!("expire:{id}")),' '                Some(&format!("job:{id}")),'
breaks "the job may not expire requests" $M \
  "    (b, 'job', 'command:approval.expire', 'all', null)," "    (b, 'job', 'command:hold.void', 'unit', null),"
# moved by this task (each re-anchored in its own script; run here again)
breaks "M3 T4: an agent may do more than its person" $C \
  '        (Some(own), Some(person)) => reach_of(person, running).map(|theirs| own.intersect(&theirs)),' '        (Some(own), Some(_)) => Some(own),'
breaks "M4 T5: the proposer may decide its own request" $G \
  '        if alone && let Some(other) = self.another_could(number, asked, others).await? {' '        if alone && number.is_empty() && let Some(other) = self.another_could(number, asked, others).await? {'
breaks "M4 T5: a decided request moves again" $L0080 \
  "  if old.status <> 'pending' then" '  if false then'
breaks "M4 T5: nobody is listed to decide" $WHO \
  "who.kind = 'person' and who.status = 'active'" "who.kind = 'nobody' and who.status = 'active'"

if run_tests | grep -qE '^(test .* \.\.\. FAILED$|NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks caught: $caught; missed: $missed"
[ "$missed" -eq 0 ] || exit 2
exit 1
