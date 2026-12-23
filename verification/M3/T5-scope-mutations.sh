#!/usr/bin/env bash
# The tests of M3's fifth task, tested: each line below breaks what an actor may see or where it may write in one way, on purpose, and
# the tests of scope are run. Every break must make at least one test fail, and keep the code valid, so
# that it fails the test it is for (M2, task 2). The file is restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   . .dev/local.env && scripts/dev-db up && verification/M3/T5-scope-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
# M4, task 2 (30 November 2026) moved the grant checks into one load of what an actor holds: the breaks that
# pointed at the old queries point at the same faults there.
# M4, task 4 (30 November 2026): where a command lands is now found for every command (rules apply there), and a
# reply is built from what was done (with its warnings); the breaks that pointed at those lines point there now.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
files="migrations/0015_scope.sql crates/ledger-control/src/lib.rs crates/ledger-gate/src/lib.rs"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# The migrations are built into the kernel crate: touch it so that a broken migration is really the one tested.
run_tests() {
  touch crates/ledger-kernel/src/lib.rs
  scripts/capped cargo test -p ledger-gate --test scope --no-fail-fast 2>&1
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

M=migrations/0015_scope.sql
C=crates/ledger-control/src/lib.rs
G=crates/ledger-gate/src/lib.rs
breaks "every unit is seen" $M \
  "  select coalesce(pg_catalog.current_setting('ledger.scope', true), '') = 'all'" '  select true'
breaks "every location's balance is seen" $M \
  '                        and (a.org_unit_id is null or foundation.sees_unit(a.org_unit_id))));' '                        and true));'
breaks "own means anyone's" $M \
  "                    and e.actor_id::text = coalesce(pg_catalog.current_setting('ledger.actor_id', true), ''))" '                    )'
breaks "a line is seen whatever its entry" $M \
  '         and exists (select 1 from kernel.entry e where e.business_id = entry_line.business_id and e.id = entry_line.entry_id));' '         and true);'
breaks "a command lands anywhere" $G \
  '        if !reach.all && landed.iter().any(|unit| !reach.covers(unit)) {' '        if false && landed.iter().any(|unit| !reach.covers(unit)) {'
breaks "every session sees everything" $G \
  '        .bind(if sight.reach.all { "all" } else { "" })' '        .bind("all")'
breaks "what is seen stops at the grant's own unit" $C \
  '           left join foundation.org_unit s on s.business_id = a.business_id and starts_with(s.path, gun.path) \' '           left join foundation.org_unit s on s.business_id = a.business_id and s.id = gun.id \'
breaks "where a command may land stops at the grant's own unit" $C \
  '               left join foundation.org_unit s on s.business_id = a.business_id and starts_with(s.path, gun.path) \' '               left join foundation.org_unit s on s.business_id = a.business_id and s.id = gun.id \'

if run_tests | grep -qE '^(test .* \.\.\. FAILED$|NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks caught: $caught; missed: $missed"
[ "$missed" -eq 0 ] || exit 2
exit 1
