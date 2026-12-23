#!/usr/bin/env bash
# The tests of M1's second task, tested: each line below breaks the contract types in one way, on purpose, and
# the tests are run. Every break must make at least one test fail. The code is restored after each.
#
# Run from the root of the repository, with nothing unstaged in the file it changes:
#   verification/M1/T2-contract-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
src=crates/ledger-api/src/lib.rs
if ! git diff --quiet -- "$src"; then echo "unstaged changes in the file to be broken: stage or commit them first" >&2; exit 64; fi
restore() { git checkout -q -- "$src"; }
trap restore EXIT

missed=0; caught=0
breaks() { # description, the line as it is, the line broken
  local what="$1" from="$2" to="$3" out failed
  if [ "$(grep -cF -- "$from" "$src")" != 1 ]; then echo "NOT RUN  $what (the line to break is not there exactly once)"; missed=$((missed+1)); return; fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  out="$(scripts/capped cargo test -p ledger-api 2>&1)"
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

breaks "a conflict leaves with the exit code of 'not permitted'" \
  'ErrorCode::Conflict => 6,' 'ErrorCode::Conflict => 5,'
breaks "ok and the type of a reply need not agree" \
  'if ok != (kind != ReplyKind::Error) {' 'if false {'
breaks "a reply of a newer schema is read as if it were known" \
  'if version != SCHEMA_VERSION {' 'if false {'
breaks "a success does not show its state token" \
  'state_token: ok.then_some(self.state_token.as_deref()),' 'state_token: None,'
breaks "an empty correlation id is accepted" \
  '.filter(|id| !id.is_empty())' '.filter(|_| true)'
breaks "a request may come with no inputs" \
  'pub inputs: Map<String, Value>,' '#[serde(default)] pub inputs: Map<String, Value>,'
breaks "a success may come with no result" \
  'if read.result.is_none() {' 'if false {'

if scripts/capped cargo test -p ledger-api --quiet >/dev/null 2>&1; then echo "restored: the tests pass again on the code as it is"; else echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "breaks caught: $caught; missed: $missed"
[ "$missed" -eq 0 ] || exit 2
exit 1
