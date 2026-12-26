#!/usr/bin/env bash
# The tests of M5's task 1b, tested: each line below breaks, on purpose, the switch to SHA-512 (decision 0009) in the
# migration, the verifier, the sign-in or the gate. Then the tests of crypto agility are run. Every break must make at
# least one of them fail. The file is restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   . .dev/local.env && scripts/dev-db up && verification/M5/T1b-crypto-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
M=migrations/0023_hash_alg.sql
G=crates/ledger-gate/src/lib.rs
T=crates/ledger-gate/src/token.rs
# M8 task 2b: kernel.write_entry, post_entry, append_event, reverse_event and reconcile are replaced by 0059
L0059=migrations/0059_valuation.sql
# M8, the chain whole: these functions are replaced in 0082
L0082=migrations/0082_the_chain_whole.sql
files="$M $G $T migrations/0059_valuation.sql $L0082"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# Not `cargo test -q` (it prints no "test <name> ... FAILED" line), and only behavioural tests are counted: BLD-012
# fails on any break by its nature (found in M5, task 1).
run_tests() {
  if ! scripts/capped cargo test -q -p ledger-gate --test crypto_agility --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-gate --test crypto_agility --no-fail-fast 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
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
  failed="$(printf '%s\n' "$out" | grep -E '^FAIL ' | sed -E 's/^FAIL //' | sort -u)"
  if [ -n "$failed" ]; then
    caught=$((caught+1)); echo "CAUGHT   $what: $(printf '%s\n' "$failed" | wc -l) test(s) fail"; printf '%s\n' "$failed" | sed 's/^/           /'
  else
    missed=$((missed+1)); echo "MISSED   $what: no test fails"
  fi
}

breaks "the label of an event of before is not hashed" $L0082 \
  'body || '\''|alg:sha512'\''' \
  'body || '\'''\'''
breaks "the verifier uses one algorithm for every row" $L0082 \
  'case form when 1 then' \
  'case form when 0 then'
breaks "a step back to an older form is allowed" $L0082 \
  '    if form < reached then' \
  '    if false then'
breaks "a new event is still labelled sha256" $L0082 \
  '  r.hash_alg := '\''sha512'\'';' \
  '  r.hash_alg := '\''sha256'\'';'
breaks "the old rows are labelled as the new algorithm" $M \
  "alter table kernel.event add column hash_alg text not null default 'sha256'" \
  "alter table kernel.event add column hash_alg text not null default 'sha512'"
breaks "the sign-in compares every credential by SHA-512" $M \
  "                                           else sha256(convert_to(secret, 'UTF8')) end" \
  "                                           else sha512(convert_to(secret, 'UTF8')) end"
breaks "the sign-in compares every credential by SHA-256" $M \
  "     and c.secret_digest = case c.hash_alg when 'sha512' then sha512(convert_to(secret, 'UTF8'))" \
  "     and c.secret_digest = case c.hash_alg when 'sha512' then sha256(convert_to(secret, 'UTF8'))"
breaks "a repeat is compared by the new algorithm only" $G \
  'stored == self.digest_by(inputs, &stored_alg).await?,' \
  'stored == self.digest_by(inputs, "sha512").await?,'
breaks "a token without its algorithm is accepted" $T \
  'if body["a"] != json!(ALGORITHM) {' 'if false {'

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
