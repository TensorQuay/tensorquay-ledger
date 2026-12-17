#!/usr/bin/env bash
# The tests of the fix to the database tests' port, tested: each line below breaks scripts/free-port in one way, on
# purpose, and the tests of the tools are run. Every break must make at least one test fail. The file is restored after each.
#
# Run from the root of the repository, with nothing unstaged in the file it changes:
#   . .dev/local.env && verification/M4/fix-dev-db-port-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
files="scripts/free-port"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
run_tests() {
  scripts/tests/tools_test.sh 2>&1
}


missed=0; caught=0
breaks() { # description, file, the text as it is, the text broken
  local what="$1" src="$2" from="$3" to="$4" failed
  if [ "$(grep -cF -- "$from" "$src")" != 1 ]; then echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return; fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  failed="$(run_tests | grep -E '^FAIL ' | sed -E 's/^FAIL ([^(]*).*/\1/' | sort -u)"
  restore
  if [ -n "$failed" ]; then
    caught=$((caught+1)); echo "CAUGHT   $what: $(printf '%s\n' "$failed" | wc -l) test(s) fail"; printf '%s\n' "$failed" | sed 's/^/           /'
  else
    missed=$((missed+1)); echo "MISSED   $what: no test fails"
  fi
}

# A break must be written on one line: the check that it is there exactly once reads each line as its own pattern.

P=scripts/free-port

breaks "the range reaches into the ports of outgoing connections" $P \
  'to=$(( $(cut -f1 /proc/sys/net/ipv4/ip_local_port_range 2>/dev/null || echo 32768) - 1 ))' 'to=39999'
breaks "a port that a socket holds is given" $P \
  'held() { ss -Htan "( sport = :$1 )" 2>/dev/null | grep -q .; }' 'held() { false; }'
breaks "an empty range is not named" $P \
  '[ "$from" -le "$to" ] || { echo "free-port: the range $from to $to is empty" >&2; exit 64; }' 'true || { echo "free-port: the range $from to $to is empty" >&2; exit 64; }'

if run_tests | grep -qE '^FAIL '; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks caught: $caught; missed: $missed"
[ "$missed" -eq 0 ] || exit 2
exit 1
