#!/usr/bin/env bash
# The worked example pack (an online seller's, cases ONL-001 to ONL-008), tested: each line below breaks, on purpose,
# one thing the pack file promises, the way a contributor could get it wrong. Every break must make at least one
# test of crates/ledgerd/tests/pack_online_seller.rs fail. The file is restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the file it changes:
#   verification/M8/ONL-online-seller-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
P=packs/trade/online-seller-1.0.toml
files="$P"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# the pack is read when a test runs, so the binaries are built once, before the breaks
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
{ scripts/capped cargo build -q -p ledgerd -p tql && scripts/capped cargo test -q -p ledgerd --test pack_online_seller --no-run; } >/dev/null 2>&1 || { echo "the tests do not build" >&2; exit 64; }
run_tests() {
  scripts/capped cargo test -p ledgerd --test pack_online_seller --no-fail-fast 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}

missed=0; caught=0
breaks() { # description, file, the text as it is (one line), the text broken
  local what="$1" src="$2" from="$3" to="$4" out failed
  if [ "$(grep -cF -- "$from" "$src")" != 1 ]; then echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return; fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  if git diff --quiet -- "$src"; then echo "NOT RUN  $what (the break changed nothing)"; missed=$((missed+1)); return; fi
  out="$(run_tests)"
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

breaks "the helper's permission reads the accounts, not the customers" $P \
  'resource = "read:record.list"' 'resource = "read:account.list"'
breaks "the role is made for agents, not people" $P \
  'for_kind = "person"' 'for_kind = "agent"'
breaks "a channel the shop sells through is left out" $P \
  'allowed_values = ["website", "marketplace", "social", "stall"]' 'allowed_values = ["website", "marketplace", "social"]'
breaks "the limit holds S\$2,000.00 itself" $P \
  'condition = "amount > 2000.00"' 'condition = "amount >= 2000.00"'
breaks "the rule watches customers, not journals" $P \
  'applies_to = "group:journal"' 'applies_to = "group:party"'
breaks "the report adds both sides of each sale" $P \
  'measures = ["amount_in"]' 'measures = ["amount_total"]'

echo "caught $caught, missed $missed"
[ "$missed" -eq 0 ] && exit 1 || exit 2
