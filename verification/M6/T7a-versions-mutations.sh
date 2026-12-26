#!/usr/bin/env bash
# The tests of M6's task 7a, tested: each line below breaks, on purpose, a promise of a change before a scheduled
# version (decision 0011): its own version from its date, the copies of the later versions, the change carried where a
# later version did not set the field itself, custom values written for each version made. Then the versions' tests,
# the parties' and the dictionary's are run. Every break must make at least one of them fail. The files are restored
# after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M6/T7a-versions-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
V=migrations/0034_versions_carried.sql
files="$V"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo test -q -p ledger-gate --test dictionary --test items --test parties --test versions --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-gate --test versions --test parties --test items --test dictionary --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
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

breaks "a later version is not copied" $V \
  '                  where v.business_id = b and v.party_id = pid and v.version <= cur.version and v.valid_from > v_from' '                  where v.business_id = b and v.party_id = pid and v.version <= cur.version and v.valid_from > v_from and false'
breaks "a core value is not carried into a later version" $V \
  "              case when change ? 'phone' and later.phone is not distinct from prev.phone" "              case when false"
breaks "the change does not reach its own version's values" $V \
  "      merged := merged || coalesce(given, '{}'::jsonb);" "      merged := merged;"
breaks "a later version loses a value it set itself" $V \
  "        if (coalesce(src_values, '{}'::jsonb) -> k) is not distinct from (coalesce(prev_values, '{}'::jsonb) -> k) then" "        if true then"
breaks "a later version's values show through before its day" $V \
  "    if merged <> '{}'::jsonb or went_back then" "    if merged <> '{}'::jsonb then"

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
