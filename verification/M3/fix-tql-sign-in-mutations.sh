#!/usr/bin/env bash
# The tests of the second fix of 30 November, tested: each line below breaks how tql passes on a refused sign-in, on
# purpose, and the test through tql and the real service is run. Every break must make at least one test fail, and keep the code valid, so
# that it fails the test it is for (M2, task 2). The file is restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   . .dev/local.env && scripts/dev-db up && verification/M3/fix-tql-sign-in-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
files="crates/tql/src/main.rs"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# The test runs the built tql: build it first, so that the broken one is really the one tested.
run_tests() {
  scripts/capped cargo build -p tql >/dev/null 2>&1
  scripts/capped cargo test -p ledgerd --test access_table --no-fail-fast 2>&1
}


missed=0; caught=0
breaks() { # description, file, the text as it is, the text broken
  local what="$1" src="$2" from="$3" to="$4" failed
  if [ "$(grep -cF -- "$from" "$src")" != 1 ]; then echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return; fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  failed="$(run_tests | grep -E '^test .* \.\.\. FAILED$' | sed -E 's/^test (.*) \.\.\. FAILED$/\1/' | sort -u)"
  restore
  if [ -n "$failed" ]; then
    caught=$((caught+1)); echo "CAUGHT   $what: $(printf '%s\n' "$failed" | wc -l) test(s) fail"; printf '%s\n' "$failed" | sed 's/^/           /'
  else
    missed=$((missed+1)); echo "MISSED   $what: no test fails"
  fi
}

# A break must be written on one line: the check that it is there exactly once reads each line as its own pattern.

T=crates/tql/src/main.rs
breaks "a refused registry taken for a broken service" $T \
  '    if let Some(error) = reply.error_body() {' '    if let Some(error) = reply.error_body().filter(|_| false) {'
breaks "the refusal's code made a plain error" $T \
  '            code: error.code,' '            code: ErrorCode::Error,'
breaks "the service's words replaced by tql's" $T \
  '            message: error.message.clone(),' '            message: format!("refused: {}", error.message),'

if run_tests | grep -qE '^test .* \.\.\. FAILED$'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks caught: $caught; missed: $missed"
[ "$missed" -eq 0 ] || exit 2
exit 1
