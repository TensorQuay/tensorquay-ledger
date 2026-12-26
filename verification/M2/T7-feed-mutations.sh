#!/usr/bin/env bash
# The tests of M2's seventh task, tested: each line below breaks the feed (the gate or the service) in one
# way, on purpose, and the tests of the gate and of the service are run. Every break must make at least one
# test fail. The file is restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   . .dev/local.env && scripts/dev-db up && verification/M2/T7-feed-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
files="crates/ledger-gate/src/lib.rs crates/ledgerd/src/serve.rs"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# The migrations are built into the kernel crate: touch it so that a broken migration is really the one tested.
run_tests() {
  touch crates/ledger-kernel/src/lib.rs
  scripts/capped cargo test -p ledger-gate -p ledgerd --test feed --test serve --no-fail-fast 2>&1
}

missed=0; caught=0
breaks() { # description, file, the text as it is, the text broken
  local what="$1" src="$2" from="$3" to="$4" out failed
  # ONLY=<words>: run only the breaks whose description holds them
  if [ -n "${ONLY-}" ] && [[ "$what" != *"$ONLY"* ]]; then return; fi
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
breaks "the feed starts at the start whatever it is asked" $G \
  'where e.business_id = $1::uuid and e.seq > $2 and e.seq <= $4 and kernel.event_listed(e.id) order by e.seq limit $3",' 'where e.business_id = $1::uuid and e.seq > 0 and $2 >= 0 and kernel.event_listed(e.id) order by e.seq limit $3",'
breaks "the feed ignores its limit" $G \
  'where e.business_id = $1::uuid and e.seq > $2 and e.seq <= $4 and kernel.event_listed(e.id) order by e.seq limit $3",' 'where e.business_id = $1::uuid and e.seq > $2 and e.seq <= $4 and $3 > 0 and kernel.event_listed(e.id) order by e.seq limit 1000",'
breaks "the feed comes newest first" $G \
  'where e.business_id = $1::uuid and e.seq > $2 and e.seq <= $4 and kernel.event_listed(e.id) order by e.seq limit $3",' 'where e.business_id = $1::uuid and e.seq > $2 and e.seq <= $4 and kernel.event_listed(e.id) order by e.seq desc limit $3",'
breaks "the wait never waits" $G \
  'if !rows.is_empty() || std::time::Instant::now() >= until {' 'if true {'
breaks "the wait waits to its end even when an event came" $G \
  'if !rows.is_empty() || std::time::Instant::now() >= until {' 'if std::time::Instant::now() >= until {'
breaks "any wait is allowed" $G \
  'if !(0..=30).contains(&wait) {' 'if false {'
breaks "any page is allowed" $G \
  'if !(1..=1000).contains(&limit) {' 'if false {'
S=crates/ledgerd/src/serve.rs
breaks "the query of a read stays text" $S \
  '        InputKind::Integer => text' '        InputKind::Integer if !text.is_empty() => Value::String(text), InputKind::Integer => text'

if run_tests | grep -qE '^(test .* \.\.\. FAILED$|NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks caught: $caught; missed: $missed"
[ "$missed" -eq 0 ] || exit 2
exit 1
