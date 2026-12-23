#!/usr/bin/env bash
# The tests of M3's seventh task, tested: each line below breaks who sees a personal field, or the log of it in one way, on purpose, and
# the tests of field classes are run. Every break must make at least one test fail, and keep the code valid, so
# that it fails the test it is for (M2, task 2). The file is restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   . .dev/local.env && scripts/dev-db up && verification/M3/T7-classes-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
files="migrations/0017_field_classes.sql crates/ledger-control/src/lib.rs crates/ledger-gate/src/lib.rs"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# The migrations are built into the kernel crate: touch it so that a broken migration is really the one tested.
run_tests() {
  touch crates/ledger-kernel/src/lib.rs
  scripts/capped cargo test -p ledger-gate --test classes --no-fail-fast 2>&1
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

M=migrations/0017_field_classes.sql
C=crates/ledger-control/src/lib.rs
G=crates/ledger-gate/src/lib.rs
breaks "the view shows the phone to anyone" $M \
  "         case when foundation.holds_class('personal') then phone end as phone," '         phone as phone,'
breaks "every session holds every class" $M \
  "  select class = 'public'" '  select true'
breaks "the service role reads the personal columns" $M \
  'revoke select on kernel.party_version from ledger_app;' 'select 1;'
breaks "a personal read is logged without who" $M \
  "  values (foundation.current_business(), nullif(pg_catalog.current_setting('ledger.actor_id', true), '')::uuid," '  values (foundation.current_business(), null::uuid,'
breaks "an agent holds classes its person does not" $C \
  '        classes.retain(|class| theirs.contains(class));' '        classes.retain(|_| !theirs.is_empty());'
breaks "group:* holds no class" $C \
  '                None => classes.extend(["internal", "personal", "cost", "bank"].map(String::from)),' '                None => {}'
breaks "the session holds no class" $G \
  '        .bind(sight.classes.iter().map(String::as_str).collect::<Vec<_>>().join(","))' '        .bind("")'
breaks "a personal read is not logged" $G \
  '            && (0..3).any(|n| row.get::<Option<String>, _>(2 + n).is_some())' '            && false'

if run_tests | grep -qE '^(test .* \.\.\. FAILED$|NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks caught: $caught; missed: $missed"
[ "$missed" -eq 0 ] || exit 2
exit 1
