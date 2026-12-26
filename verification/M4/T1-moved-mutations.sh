#!/usr/bin/env bash
# The breaks of earlier tasks whose code moved with M4, task 1, run again where it moved to: the same eight faults, and
# the tests of the gate, the service and the simulator. Each is also in its own task's script, with its new anchor:
# M1 T5, M2 T1 (two), M2 T4, M2 T5, M2 T8, M3 T4, M3 T8. Every break must make at least one test fail, and keep the code valid, so
# that it fails the test it is for (M2, task 2). The file is restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   . .dev/local.env && scripts/dev-db up && verification/M4/T1-moved-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
files="crates/ledger-gate/src/lib.rs crates/ledger-gate/src/handlers/privacy.rs crates/ledger-gate/src/handlers/mod.rs crates/ledger-gate/src/handlers/access.rs crates/ledger-gate/src/handlers/journal.rs crates/ledger-gate/src/handlers/master_data.rs crates/ledger-gate/src/handlers/reads.rs"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
run_tests() {
  scripts/capped cargo test -p ledger-gate --test dimensions --test gate --test holds --test parties --test redact_merge --test roles --no-fail-fast 2>&1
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
H=crates/ledger-gate/src/handlers
breaks "M1 T5: an unknown command has a handler of last resort" $G \
  'let Some(handler) = self.catalogue().command(command) else {' 'let Some(handler) = self.catalogue().command(command).or(self.catalogue().command("account.add")) else {'
breaks "M2 T1: a phone and an email are kept in the event" $H/master_data.rs \
  'for field in ["name", "phone", "email"] {' 'for field in ["name"] {'
breaks "M2 T1: the event does not name the party" $H/master_data.rs \
  'map.insert("party_id".into(), result["id"].clone());' 'let _ = &result;'
breaks "M2 T4: the reply does not name the hold" $H/journal.rs \
  'result["hold"] = json!(step.key);' 'let _ = step.key;'
breaks "M2 T5: the reply of a journal names no document" $H/journal.rs \
  '"document": posted["document"],' ''
breaks "M2 T8: a person may be erased without a reason" $H/privacy.rs \
  '        reason_given(request)' '        let _ = reason_given(request); Ok(())'
breaks "M3 T4: changing access is master data" $H/access.rs \
  'const GROUP: &str = "access";' 'const GROUP: &str = "master-data";'
breaks "M3 T8: the audit trail is anyone's" $H/reads.rs \
  'const AUDIT: &str = "audit";' 'const AUDIT: &str = "self";'

if run_tests | grep -qE '^(test .* \.\.\. FAILED$|NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks caught: $caught; missed: $missed"
[ "$missed" -eq 0 ] || exit 2
exit 1
