#!/usr/bin/env bash
# Limits, shop by shop (milestone M8), tested: each line below breaks, on purpose, a promise of it. Which limit counts is asked where a
# command lands: the most exact permission of each role that reaches there; between roles they add up; a day's number counts what was
# done there. Every break must make at least one of the tests named in run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/limits-by-shop-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="a day" verification/M8/limits-by-shop-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
C=crates/ledger-control/src/lib.rs
G=crates/ledger-gate/src/lib.rs
M=migrations/0100_limits_by_shop.sql
files="$C $G $M"
for f in $files; do
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed (the module's migrations are built into it)
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p ledgerd -p tql >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-control --lib --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-gate --test limits --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test limits_by_shop --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  { scripts/capped cargo test -p ledger-control --lib --no-fail-fast tests::
    scripts/capped cargo test -p ledger-gate --test limits --no-fail-fast
    scripts/capped cargo test -p ledgerd --test limits_by_shop --no-fail-fast; } 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}
missed=0; caught=0; matched=0
once() { # the text is in the file exactly once (it may span lines)
  [ "$(FROM="$2" perl -0ne 'print scalar(() = /\Q$ENV{FROM}\E/g)' "$1")" = 1 ]
}
# description, file, the text as it is, the text broken; and for a break in two places, the second text as it is and
# broken
breaks() {
  local what="$1" src="$2" from="$3" to="$4" from2="${5-}" to2="${6-}" out failed
  # ONLY=<words>: run only the breaks whose description holds them
  if [ -n "${ONLY-}" ] && [[ "$what" != *"$ONLY"* ]]; then return; fi
  matched=$((matched+1))
  if ! once "$src" "$from" || { [ -n "$from2" ] && ! once "$src" "$from2"; }; then
    echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return
  fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  [ -n "$from2" ] && FROM="$from2" TO="$to2" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  if git diff --quiet -- "$src"; then echo "NOT RUN  $what (the break changed nothing)"; missed=$((missed+1)); return; fi
  out="$(run_tests)"
  restore
  if grep -qE '^(NOBUILD|error: could not compile)' <<<"$out"; then echo "NOT RUN  $what (the broken code does not build)"; missed=$((missed+1)); return; fi
  failed="$(printf '%s\n' "$out" | grep -E '^FAIL ' | sed -E 's/^FAIL +//' | sort -u)"
  if [ -n "$failed" ]; then
    caught=$((caught+1)); echo "CAUGHT   $what: $(printf '%s\n' "$failed" | wc -l) test(s) fail"; printf '%s\n' "$failed" | sed 's/^/           /'
  else
    missed=$((missed+1)); echo "MISSED   $what: no test fails"
  fi
}

breaks 'the group goes before its command' $C \
  'ways[*other].exactness() > ways[n].exactness()' \
  'ways[*other].exactness() < ways[n].exactness()'
breaks 'two roles are taken for one' $C \
  'ways[*other].role == ways[n].role && ' \
  '!ways[*other].role.is_empty() && '
breaks 'a limit is asked in every shop alike' $C \
  '.filter(|n| unit.is_none_or(|unit| ways[*n].reach.covers(unit)))' \
  '.filter(|_| unit.is_none_or(|unit| !unit.is_empty()))'
breaks 'what only proposes frees what runs' $C \
  'let runs = there.iter().any(|n| ways[*n].runs);' \
  'let runs = there.len() > 99;'
breaks 'a role granted twice reaches one shop only' $C \
  'way.reach = way.reach.union(&reach);' \
  'let _ = way.reach.union(&reach);'
breaks 'the order of the rows is the database'\''s' $C \
  '(&one.role, &one.resource).cmp(&(&other.role, &other.resource))' \
  'one.role.is_empty().cmp(&other.role.is_empty())'
breaks 'one shop is enough for both' $C \
  'for unit in places {' \
  'for unit in places.into_iter().take(1) {'
breaks 'the agent'\''s person is not asked' $C \
  'holders.dedup();' \
  'holders.truncate(1);'
breaks 'nobody asks where it landed' $G \
  'if let Err(over) = kept.at(&landed) {' \
  'if let Err(over) = kept.at(&landed).or(Ok::<(), ErrorBody>(())) {'
breaks 'the refusal doesn'\''t say whose limit' $C \
  '.replacen(&holder, &format!("{holder} as {}", way.role), 1);' \
  '.replacen(&holder, &holder, 1);'
breaks 'nobody asks where a held one lands' $G \
  'kept.at(&units)' \
  'kept.at(&units).or(Ok(()))'
breaks 'a day counts what was done in every shop' $C \
  'if done >= most && !way.reach.all {' \
  'if done < 0 && !way.reach.all {'
breaks 'what landed in no shop doesn'\''t count' $M \
  '(place.touched = '\''{}'\'' or place.touched && $3)' \
  '(place.touched && $3)'
breaks 'a day counts every shop in the database' $M \
  '(place.touched = '\''{}'\'' or place.touched && $3)' \
  '(place.touched = '\''{}'\'' or place.touched && $3 or true)'
breaks 'an agent'\''s commands are not its person'\''s there' $M \
  '(a.code = $1 or o.code = $1)' \
  '(a.code = $1)'

[ "$matched" -gt 0 ] || { echo "no break holds ONLY=$ONLY" >&2; exit 64; }
if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
