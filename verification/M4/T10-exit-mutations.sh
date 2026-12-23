#!/usr/bin/env bash
# The exit test of M4, tested: each line below breaks approvals, rules or "propose only" in one way, on purpose, and
# only the end-to-end tests through tql and the real service are run (crates/ledgerd/tests/access_table.rs). Every break must make at least one of them fail, and keep the code valid, so that it
# fails the test it is for (M2, task 2). The files are restored after each. The same lines are broken in the scripts
# of tasks 4 to 6, against the gate's own tests; here they show that the exit test catches them on its own.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   . .dev/local.env && scripts/dev-db up && verification/M4/T10-exit-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
files="crates/ledger-gate/src/lib.rs crates/ledger-control/src/rules.rs migrations/0020_approvals.sql migrations/0074_every_rule_that_held.sql"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# The migrations are built into the kernel crate, and the service's tests run the built tql: both are rebuilt first.
run_tests() {
  touch crates/ledger-kernel/src/lib.rs
  if ! scripts/capped cargo build -p tql -p ledgerd >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledgerd --test access_table --no-fail-fast 2>&1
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

G=crates/ledger-gate/src/lib.rs
R=crates/ledger-control/src/rules.rs
M=migrations/0020_approvals.sql
# M8, after the third fix: control.judge is replaced in 0074, every rule that held a request
L0074=migrations/0074_every_rule_that_held.sql

breaks "a held command is done" $R \
  '    } else if !holding.is_empty() {' '    } else if false && !holding.is_empty() {'
breaks "an agent may decide" $G \
  '        if principal.kind != "person" {' '        if false {'
breaks "one who may only propose the command decides it" $G \
  '        if !permit.runs_at(&units) {' '        if false {'
breaks "an approver's own limits are ignored" $G \
  '        within.map_err(|error| {' '        within.or(Ok::<(), ErrorBody>(())).map_err(|error| {'
breaks "the event forgets who approved" $G \
  '            event["approved_by"] = json!(approval.approver);' '            let _ = &approval.approver;'
breaks "the request stays pending after its approval" $G \
  '"status": "committed", "decided_by": approval.approver' '"status": "pending", "decided_by": approval.approver'
breaks "a request refused at its approval is not closed as refused" $G \
  '                    json!({"request": number, "status": "refused", "decided_by": principal.actor,' '                    json!({"request": number, "status": "rejected", "decided_by": principal.actor,'
breaks "the rule that held a command also judges its approval" $L0074 \
  "       and not coalesce(facts -> 'except' ? x.code, false)" '       and true'
breaks "a command its asker may only propose runs" $G \
  '        if approval.is_none() && !permit.runs_at(&landed) {' '        if false && !permit.runs_at(&landed) {'

if run_tests | grep -qE '^(test .* \.\.\. FAILED$|NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks caught: $caught; missed: $missed"
[ "$missed" -eq 0 ] || exit 2
exit 1
