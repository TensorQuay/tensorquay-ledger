#!/usr/bin/env bash
# The tests of M5's task 1, tested: each line below breaks, on purpose, the setting that stops a test service when
# its input closes, the test helper that uses it, or the reaper of services left before. Then the tests of `ledgerd
# serve`, the tool tests and the killed-run proof are run. Every break must make at least one of them fail. The file
# is restored after each.
#
# Run from the root of the repository, with nothing unstaged in the files it changes:
#   . .dev/local.env && verification/M5/T1-test-services-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
files="crates/ledgerd/src/serve.rs crates/ledgerd/tests/support/mod.rs scripts/stop-test-services"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
run_tests() { # every failure as a line "FAIL <what>"
  if ! scripts/capped cargo test -q -p ledgerd --test serve --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  # Not `cargo test -q`: in quiet mode the test runner prints no "test <name> ... FAILED" line, so a failing serve
  # test would not be counted (found by the first run of 4 December).
  scripts/capped cargo test -p ledgerd --test serve --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL serve: \1/p'
  # BLD-012 (every break still finds its text) fails whenever any break is applied, this one included, so it
  # cannot tell whether a break was caught; it is left out of the count.
  scripts/tests/tools_test.sh 2>&1 | grep -E '^FAIL ' | grep -v 'BLD-012'
  verification/M5/T1-killed-run.sh >/dev/null 2>&1 || echo "FAIL the killed-run proof"
  scripts/stop-test-services >/dev/null 2>&1 # whatever a break left behind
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
  failed="$(printf '%s\n' "$out" | grep -E '^FAIL ' | sed -E 's/^FAIL ([^(]*).*/\1/' | sort -u)"
  if [ -n "$failed" ]; then
    caught=$((caught+1)); echo "CAUGHT   $what: $(printf '%s\n' "$failed" | wc -l) test(s) fail"; printf '%s\n' "$failed" | sed 's/^/           /'
  else
    missed=$((missed+1)); echo "MISSED   $what: no test fails"
  fi
}

# A break must be written on one line: the check that it is there exactly once reads each line as its own pattern.

S=crates/ledgerd/src/serve.rs
H=crates/ledgerd/tests/support/mod.rs
R=scripts/stop-test-services

breaks "the setting is read but its input is never watched" $S \
  'Ok(text) if text == "1" => Some(watch_input()),' 'Ok(text) if text == "1" => None,'
breaks "any value of the setting is taken" $S \
  'Ok(text) if text == "1" => Some(watch_input()),' 'Ok(_) => Some(watch_input()),'
breaks "the input is watched without the setting" $S \
  'Err(_) => None,' 'Err(_) => Some(watch_input()),'
breaks "the end of the input is never told" $S \
  'tell.send(()).ok();' ''
breaks "the test services are started without the setting" $H \
  '.env("LEDGER_STOP_WITH_STDIN", "1")' ''
breaks "the reaper stops a service whose test is still running" $R \
  '[ "$parent" = 1 ] || continue' ''
breaks "the reaper stops a service without the mark" $R \
  "tr '\0' '\n' < \"\$dir/environ\" 2>/dev/null | grep -qx 'LEDGER_STOP_WITH_STDIN=1' || continue" ''
breaks "the reaper does not know a rebuilt binary" $R \
  'exe="${exe% (deleted)}" # a binary rebuilt since the service started' ''

echo
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
