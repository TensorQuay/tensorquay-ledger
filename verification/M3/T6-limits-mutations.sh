#!/usr/bin/env bash
# The tests of M3's sixth task, tested: each line below breaks a limit in one way, on purpose, and
# the tests of limits are run. Every break must make at least one test fail, and keep the code valid, so
# that it fails the test it is for (M2, task 2). The file is restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   . .dev/local.env && scripts/dev-db up && verification/M3/T6-limits-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
files="migrations/0016_limits.sql crates/ledger-control/src/lib.rs migrations/0021_expiry_propose.sql crates/ledger-gate/src/lib.rs"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# The migrations are built into the kernel crate: touch it so that a broken migration is really the one tested.
run_tests() {
  touch crates/ledger-kernel/src/lib.rs
  scripts/capped cargo test -p ledger-gate --test limits --no-fail-fast 2>&1
}


missed=0; caught=0
breaks() { # description, file, the text as it is, the text broken
  local what="$1" src="$2" from="$3" to="$4" out failed
  if [ "$(grep -cF -- "$from" "$src")" != 1 ]; then echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return; fi
  # beside it, a second lock that keeps the same promise is taken away: ALSO_FROM and ALSO_TO, in the gate
  if [ -n "${ALSO_FROM-}" ]; then
    if [ "$(grep -cF -- "$ALSO_FROM" "$G")" != 1 ]; then echo "NOT RUN  $what (the second text to break is not there exactly once)"; missed=$((missed+1)); return; fi
    FROM="$ALSO_FROM" TO="$ALSO_TO" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$G"
  fi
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

C=crates/ledger-control/src/lib.rs
G=crates/ledger-gate/src/lib.rs
M=migrations/0016_limits.sql
# M5 task 1c: a break that names $Lnnnn is re-pointed to the definition in force (a later migration replaced the first)
L0021=migrations/0021_expiry_propose.sql
breaks "no amount is too much" $C \
  '    if amount > 0 && (of != currency || amount > most) {' '    if false {'
breaks "no quantity is too much" $C \
  '            if beyond {' '            if false {'
breaks "no day is too busy" $C \
  '            if done >= most {' '            if false {'
breaks "the last allowed is one more" $C \
  '            if done >= most {' '            if done > most {'
# since M6 (task 3) the gate takes the business's write lock before anything is counted: either lock alone keeps two at once in turn
ALSO_FROM='select pg_advisory_xact_lock(hashtextextended($1, 726500118))' ALSO_TO='select $1::text'
breaks "two at once are counted apart" $C \
  "            sqlx::query(\"select pg_advisory_xact_lock(hashtextextended(\$1 || '|' || \$2 || '|' || \$3, 4207))\")" '            sqlx::query("select $1::text, $2::text, $3::text")'
unset ALSO_FROM ALSO_TO
breaks "an agent's commands are not its person's" $C \
  '                  where e.business_id = $1::uuid and (a.code = $2 or o.code = $2) \' '                  where e.business_id = $1::uuid and (a.code = $2) \'
breaks "a reversed command no longer counts" $C \
  '                  group by e.command",' '                    and not exists (select 1 from kernel.event r where r.business_id = e.business_id and r.reverses_event_id = e.id) group by e.command",'
breaks "a word narrows nothing" $C \
  '            serde_json::Value::String(text) => text' '            serde_json::Value::String(text) => text.get(..0).unwrap_or_default()'
breaks "a limit may name anything" $L0021 \
  "                   where k not in ('amount_minor', 'currency', 'quantity', 'per_day'))" '                   where false)'

if run_tests | grep -qE '^(test .* \.\.\. FAILED$|NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks caught: $caught; missed: $missed"
[ "$missed" -eq 0 ] || exit 2
exit 1
