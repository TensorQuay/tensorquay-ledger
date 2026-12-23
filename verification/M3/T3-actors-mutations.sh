#!/usr/bin/env bash
# The tests of M3's third task, tested: each line below breaks who may sign in in one way, on purpose, and
# the tests of actors, the service and tql are run. Every break must make at least one test fail, and keep the code valid, so
# that it fails the test it is for (M2, task 2). The file is restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   . .dev/local.env && scripts/dev-db up && verification/M3/T3-actors-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
# 30 November 2026 (scripts/check-break-anchors, case BLD-012): the breaks whose text later work had changed point at
# the same faults in the code as it is now.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
files="migrations/0013_actors_credentials.sql crates/ledger-control/src/lib.rs crates/ledgerd/src/serve.rs crates/tql/src/main.rs migrations/0023_hash_alg.sql"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# The migrations are built into the kernel crate: touch it so that a broken migration is really the one tested.
run_tests() {
  touch crates/ledger-kernel/src/lib.rs
  scripts/capped cargo test -p ledger-gate --test actors -p ledgerd --test serve --no-fail-fast 2>&1
  scripts/capped cargo test -p tql --no-fail-fast 2>&1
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
  failed="$(printf '%s\n' "$out" | grep -E '^test .* \.\.\. FAILED$' | sed -E 's/^test (.*) \.\.\. FAILED$/\1/' | sort -u)"
  if [ -n "$failed" ]; then
    caught=$((caught+1)); echo "CAUGHT   $what: $(printf '%s\n' "$failed" | wc -l) test(s) fail"; printf '%s\n' "$failed" | sed 's/^/           /'
  else
    missed=$((missed+1)); echo "MISSED   $what: no test fails"
  fi
}

# A break must be written on one line: the check that it is there exactly once reads each line as its own pattern.

M=migrations/0013_actors_credentials.sql
# M5 task 1c: a break that names $Lnnnn is re-pointed to the definition in force (a later migration replaced the first)
L0023=migrations/0023_hash_alg.sql
breaks "a revoked credential still signs in" $L0023 \
  '     and c.revoked_at is null and (c.expires_at is null or c.expires_at > clock_timestamp())' '     and (c.expires_at is null or c.expires_at > clock_timestamp())'
breaks "an expired credential still signs in" $L0023 \
  '     and c.revoked_at is null and (c.expires_at is null or c.expires_at > clock_timestamp())' '     and c.revoked_at is null'
breaks "a disabled actor still signs in" $L0023 \
  "     and a.status = 'active' and a.kind in ('person', 'agent')" "     and a.kind in ('person', 'agent')"
breaks "an agent signs in when its person is disabled" $L0023 \
  "     and (a.principal_id is null or p.status = 'active')" '     and true'
breaks "the secret is not compared" $L0023 \
  "     and c.secret_digest = case c.hash_alg when 'sha512' then sha512(convert_to(secret, 'UTF8'))" "     and c.secret_digest = case c.hash_alg when 'sha512' then c.secret_digest"
breaks "a built-in actor may be disabled" $M \
  "  if found_actor.code = 'owner' or found_actor.kind = 'job' then" '  if false then'
breaks "an agent may work for an agent" $M \
  "    if not found or person.kind <> 'person' or person.status <> 'active' then" '    if false then'
breaks "the job worker may hold a credential" $L0023 \
  "  if holder.kind not in ('person', 'agent') or holder.status <> 'active' then" '  if false then'
breaks "a failed sign-in is not logged" crates/ledger-control/src/lib.rs \
  "            sqlx::query(\"select control.log_access('sign-in-failed', \$1)\")" '            sqlx::query("select $1::text")'
breaks "a command without a credential runs as the owner" crates/ledgerd/src/serve.rs \
  '        .map_err(|error| Box::new(answer(Reply::error(id, error))))' '        .or_else(|_| Ok::<_, Box<Response>>(ledger_gate::Principal::built_in("owner")))'
breaks "tql does not send the credential with a command" crates/tql/src/main.rs \
  '            post = post.header("Authorization", authorization.as_str());' '            post = post.header("X-Not-Sent", authorization.as_str());'
breaks "tql reads a credential that others can read" crates/tql/src/main.rs \
  '    if metadata.permissions().mode() & 0o077 != 0 {' '    if false {'

if run_tests | grep -qE '^(test .* \.\.\. FAILED$|NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks caught: $caught; missed: $missed"
[ "$missed" -eq 0 ] || exit 2
exit 1
