#!/usr/bin/env bash
# The skill's line on a refused key (M8, task T14d; case CON-004), tested: each line below breaks, on purpose, what the
# skill tells an agent whose key no longer works. Every break must make the skill's tests
# (crates/ledgerd/tests/agent_skill.rs) fail. The skill is restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the skill (about two
# minutes):
#   verification/M8/T14d-skill-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
S=agent/ledger/SKILL.md
files="$S"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_skill() {
  if ! scripts/capped cargo build -q -p tql >/dev/null 2>&1; then echo "error: could not compile the program its tests start"; return; fi
  scripts/capped cargo test -p ledgerd --test agent_skill --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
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

runner=skill
breaks "the skill sends the person to the approval page for a new key" $S \
  'tell your person to make you a new key at `/connect`.' \
  'tell your person to make you a new key at `/approve`.'
breaks "the skill tells the agent to ask for the key itself" $S \
  'tell your person to make you a new key at `/connect`.' \
  'ask your person to send you a new key.'
breaks "the skill grows past its budget with the line said twice" $S \
  '  If even `business describe` is forbidden, tell your person to make you a new key at `/connect`.' \
  '  If even `business describe` is forbidden, tell your person to make you a new key at `/connect`. If even `business describe` is forbidden, tell your person to make you a new key at `/connect`.'

echo "caught $caught, missed $missed"
[ "$missed" -eq 0 ] && exit 1 || exit 2
