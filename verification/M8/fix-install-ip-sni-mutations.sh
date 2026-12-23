#!/usr/bin/env bash
# The fix "an https install reached by an IP address", tested: each line below breaks, on purpose, its promise (a
# client that reaches the proxy by an IP address names no server, and the proxy still answers it, with the same TLS
# 1.3 and the same key exchange). Every break must make the install's own test (scripts/tests/install_test.sh), which
# installs, checks and removes for real, fail. The file is restored after each.
#
# Run from the root of the repository, with Docker up and nothing unstaged in the file it changes (about ten minutes
# a break):
#   verification/M8/fix-install-ip-sni-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
I=scripts/install
files="$I"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
run_install() {
  if ! scripts/capped cargo build --release --quiet -p ledgerd -p tql >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/tests/install_test.sh 2>&1 | grep -E '^FAIL '
}

missed=0; caught=0
breaks() { # description, file, the text as it is (one line), the text broken; run by $runner
  local what="$1" src="$2" from="$3" to="$4" out failed
  if [ "$(grep -cF -- "$from" "$src")" != 1 ]; then echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return; fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  if git diff --quiet -- "$src"; then echo "NOT RUN  $what (the break changed nothing)"; missed=$((missed+1)); return; fi
  out="$(run_$runner)"
  restore
  # a break that does not build proves nothing
  if grep -qE '^(NOBUILD|error: could not compile)' <<<"$out"; then echo "NOT RUN  $what (the broken code does not build)"; missed=$((missed+1)); return; fi
  failed="$(printf '%s\n' "$out" | grep -E '^FAIL ' | sed -E 's/^FAIL +//' | sort -u)"
  if [ -n "$failed" ]; then
    caught=$((caught+1)); echo "CAUGHT   $what: $(printf '%s\n' "$failed" | wc -l) test(s) fail"; printf '%s\n' "$failed" | sed 's/^/           /'
  else
    missed=$((missed+1)); echo "MISSED   $what: no test fails"
  fi
}

runner=install
breaks "an IP address gets no default server name" $I \
  'if [[ "$https" =~ ^[0-9]+(\.[0-9]+){3}$ ]]; then sni=' 'if [[ "$https" =~ ^never$ ]]; then sni='
breaks "the default server name is a name, not the address" $I \
  'sni=("	default_sni $https")' 'sni=("	default_sni localhost")'

restored_ok=yes
run_install | grep -qE '^(FAIL |NOBUILD|error: could not compile)' && restored_ok=no
if [ "$restored_ok" = no ]; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
