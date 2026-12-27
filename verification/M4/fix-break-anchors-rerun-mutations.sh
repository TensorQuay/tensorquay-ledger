#!/usr/bin/env bash
# The breaks of earlier tasks whose text later work had changed (found by scripts/check-break-anchors, case BLD-012),
# run again on the code as it is now: the same eleven faults, and the tests of the gate, the service and control. Each
# is also in its own task's script, with its new text: M1 T5 (five), M2 T1, M2 T2, M3 T3, M3 T4 (three). Every break must make at least one test fail, and keep the code valid, so
# that it fails the test it is for (M2, task 2). The file is restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   . .dev/local.env && scripts/dev-db up && verification/M4/fix-break-anchors-rerun-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
# M4, task 2 (30 November 2026) moved the grant checks into one load of what an actor holds: the breaks that
# pointed at the old queries point at the same faults there.
# M4, task 6 (30 November 2026): an agent's reach is now found twice (where it may run, and where it may also
# propose), so the line that intersects it with its person's names which; the break points there.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
files="crates/ledger-gate/src/lib.rs crates/ledgerd/src/serve.rs crates/ledger-control/src/lib.rs"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
run_tests() {
  if ! scripts/capped cargo build -q -p tql >/dev/null 2>&1; then echo "error: could not compile the program its tests start"; return; fi
  scripts/capped cargo test -p ledger-gate -p ledgerd --test gate --test items --test roles --test access_table --no-fail-fast 2>&1
}


missed=0; caught=0
breaks() { # description, file, the text as it is, the text broken
  local what="$1" src="$2" from="$3" to="$4" out failed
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
S=crates/ledgerd/src/serve.rs
C=crates/ledger-control/src/lib.rs
breaks "M1 T5: a dry run commits instead of undoing" $G \
  '        if dry_run {' '        if false {'
breaks "M1 T5: a key reused with other inputs is taken as a replay" $G \
  'if stored_command == command && same && stored_actor == principal.actor {' 'if stored_command == command && stored_actor == principal.actor {'
breaks "M1 T5: a key reused is not a conflict" $G \
  '            ErrorCode::Conflict,' '            ErrorCode::Refused,'
breaks "M1 T5: a refusal comes back without its facts" $G \
  'body = body.with_fact(name, value.clone());' 'let _ = (name, value);'
breaks "M1 T5: a refusal of the kernel comes back as invalid input" $G \
  '                    ErrorCode::Refused' '                    ErrorCode::Invalid'
breaks "M2 T1: as of a time reads the current version" $G \
  'else v.valid_from <= $3::timestamptz end"' 'else v.superseded_by_event_id is null end"'
breaks "M2 T2: a kernel conflict is not read as a conflict" $G \
  'let kind = if code == "LG006" {' 'let kind = if code == "LG006-never" {'
breaks "M3 T3: a command without a credential runs as the owner" $S \
  '        .map_err(|error| Box::new(answer(Reply::error(id, error))))' '        .or_else(|_| Ok::<_, Box<Response>>(ledger_gate::Principal::built_in("owner")))'
breaks "M3 T4: an agent may do more than its person" $C \
  '        (Some(own), Some(person)) => reach_of(person, running).map(|theirs| own.intersect(&theirs)),' '        (Some(own), Some(_)) => Some(own),'
breaks "M3 T4: a grant before its start counts" $C \
  'self.valid_from.is_none_or(|from| from <= now)' 'true'
breaks "M3 T4: a revoked grant counts" $C \
  '                    and g.revoked_at is null \' '                    and true \'

if run_tests | grep -qE '^(test .* \.\.\. FAILED$|NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks caught: $caught; missed: $missed"
[ "$missed" -eq 0 ] || exit 2
exit 1
