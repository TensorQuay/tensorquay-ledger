#!/usr/bin/env bash
# The tests of M4, task 2, tested: each line below breaks the cache of principals in one way, on purpose, and the
# tests of the gate, the service and control are run. The last four are breaks of M3 whose code moved with the task
# (also in M3 T4's and T5's scripts, with their new text), run again where it moved to. Every break must make at least
# one test fail, and keep the code valid, so that it fails the test it is for (M2, task 2). The files are restored
# after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   . .dev/local.env && scripts/dev-db up && verification/M4/T2-principals-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
files="crates/ledger-gate/src/principals.rs crates/ledger-gate/src/lib.rs crates/ledger-control/src/lib.rs"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
run_tests() {
  scripts/capped cargo test -p ledger-gate --test principals --test roles --no-fail-fast 2>&1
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

P=crates/ledger-gate/src/principals.rs
G=crates/ledger-gate/src/lib.rs
C=crates/ledger-control/src/lib.rs
breaks "a cached credential's secret is not compared" $P \
  '                && signed.digest == digest' '                && true'
breaks "a cached credential outlives a change of the epoch" $P \
  '            signed.epoch == epoch' '            true'
breaks "an expired credential is served from the cache" $P \
  '                && signed.expires.is_none_or(|expires| expires > now)' '                && true'
breaks "cached holdings outlive a change of the epoch" $P \
  '.filter(|held| held.epoch == epoch)' '.filter(|_| true)'
breaks "a grant that has ended still counts" $C \
  'self.valid_to.is_none_or(|to| to > now)' 'true'
breaks "the cache never serves" $G \
  '        if let Some(principal) = cached {' '        if let Some(principal) = cached.filter(|_| false) {'
breaks "M3 T4: the inputs a permission allows are ignored" $C \
  '                .is_none_or(|allowed| inputs_allowed(allowed, inputs))' '                .is_none_or(|_allowed| true)'
breaks "M3 T4: a grant before its start counts" $C \
  'self.valid_from.is_none_or(|from| from <= now)' 'true'
breaks "M3 T4: a revoked grant counts" $C \
  '                    and g.revoked_at is null \' '                    and true \'
breaks "M3 T5: where a command may land stops at the grant's own unit" $C \
  '               left join foundation.org_unit s on s.business_id = a.business_id and starts_with(s.path, gun.path) \' '               left join foundation.org_unit s on s.business_id = a.business_id and s.id = gun.id \'

if run_tests | grep -qE '^(test .* \.\.\. FAILED$|NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks caught: $caught; missed: $missed"
[ "$missed" -eq 0 ] || exit 2
exit 1
