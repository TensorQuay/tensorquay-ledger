#!/usr/bin/env bash
# Breaks for the door to the Agent and for what an install does with it (M8, task T14c), which only a real install shows: each line below
# breaks one promise, and scripts/tests/install_test.sh must fail. Run from the root of the repository, with Docker up and nothing
# unstaged in the files it changes (some minutes for each):
#   verification/M8/agent-plugin-install-mutations.sh
# Exit 1 = all caught, 2 = some missed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
I=scripts/install
P=scripts/agent-plugin
files="$I $P"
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
breaks() { # description, file, the text as it is (one line), the text broken
  local what="$1" src="$2" from="$3" to="$4" out failed
  # ONLY=<words>: run only the breaks whose description holds them
  if [ -n "${ONLY-}" ] && [[ "$what" != *"$ONLY"* ]]; then return; fi
  if [ "$(grep -cF -- "$from" "$src")" != 1 ]; then echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return; fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  if git diff --quiet -- "$src"; then echo "NOT RUN  $what (the break changed nothing)"; missed=$((missed+1)); return; fi
  out="$(run_install)"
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

breaks 'the door passes every path' $P \
  '"\t@door path /mcp/compact",' \
  '"\t@door path /*",'
breaks 'every path of the Ledger answers, each as itself' $P \
  '                "\t\trespond 404",' \
  '                f"\t\treverse_proxy {self.service}:7460",'
breaks "the Agent's gateway stands on the Ledger's own network" $P \
  'docker("network", "connect", self.inner, self.door)' \
  'docker("network", "connect", self.inner, self.door), docker("network", "connect", self.inner, self.gateway["Id"])'
breaks 'a removal leaves the door' $I \
  '  docker rm -f "$service-agent" "$service-agent-before" >/dev/null 2>&1' \
  '  true'
breaks 'nobody says that the Agent is not connected' $I \
  'if [ -f "$folder/agent-plugin.json" ]; then' \
  'if false; then'
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" = 0 ] && exit 1 || exit 2
