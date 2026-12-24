#!/usr/bin/env bash
# The tests of M3's fourth task, tested: each line below breaks what an actor may do in one way, on purpose, and
# the tests of roles and actors are run. Every break must make at least one test fail, and keep the code valid, so
# that it fails the test it is for (M2, task 2). The file is restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   . .dev/local.env && scripts/dev-db up && verification/M3/T4-roles-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
# M4, task 1 (30 November 2026) moved the commands into crates/ledger-gate/src/handlers/: the anchors that moved
# with them point there now, on the same faults.
# 30 November 2026 (scripts/check-break-anchors, case BLD-012): the breaks whose text later work had changed point at
# the same faults in the code as it is now.
# M4, task 2 (30 November 2026) moved the grant checks into one load of what an actor holds: the breaks that
# pointed at the old queries point at the same faults there.
# M4, task 6 (30 November 2026): an agent's reach is now found twice (where it may run, and where it may also
# propose), so the line that intersects it with its person's names which; the break points there.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
# M8, the chain whole: these functions are replaced in 0082
L0082=migrations/0082_the_chain_whole.sql
files="migrations/0014_roles.sql crates/ledger-control/src/lib.rs crates/ledger-gate/src/lib.rs crates/ledger-gate/src/handlers/access.rs migrations/0021_expiry_propose.sql migrations/0023_hash_alg.sql $L0082"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# The migrations are built into the kernel crate: touch it so that a broken migration is really the one tested.
run_tests() {
  touch crates/ledger-kernel/src/lib.rs
  scripts/capped cargo test -p ledger-gate --test roles --test actors --no-fail-fast 2>&1
}


missed=0; caught=0
breaks() { # description, file, the text as it is, the text broken
  local what="$1" src="$2" from="$3" to="$4" out failed
  # ONLY=<pattern>: run only the breaks whose description matches it (grep -E)
  if [ -n "${ONLY-}" ] && ! printf '%s\n' "$what" | grep -qE -- "$ONLY"; then echo "NOT ASKED $what"; return; fi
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

C=crates/ledger-control/src/lib.rs
G=crates/ledger-gate/src/lib.rs
A=crates/ledger-gate/src/handlers/access.rs
M=migrations/0014_roles.sql
# M5 task 1c: a break that names $Lnnnn is re-pointed to the definition in force (a later migration replaced the first)
L0023=migrations/0023_hash_alg.sql
L0021=migrations/0021_expiry_propose.sql
breaks "an agent may do more than its person" $C \
  '        (Some(own), Some(person)) => reach_of(person, running).map(|theirs| own.intersect(&theirs)),' '        (Some(own), Some(_)) => Some(own),'
breaks "the inputs a permission allows are ignored" $C \
  '                .is_none_or(|allowed| inputs_allowed(allowed, inputs))' '                .is_none_or(|_allowed| true)'
breaks "group:* names nothing" $C \
  '    resource == "group:*"' '    resource == "group:none"'
breaks "a grant before its start counts" $C \
  'self.valid_from.is_none_or(|from| from <= now)' 'true'
breaks "a revoked grant counts" $C \
  '                    and g.revoked_at is null \' '                    and true \'
breaks "a key answers another actor" $G \
  '        if stored_command == command && same && stored_actor == principal.actor {' '        if stored_command == command && same {'
breaks "changing access is master data" $A \
  'const GROUP: &str = "access";' 'const GROUP: &str = "master-data";'
breaks "the event forgets the person an agent acted for" $G \
  '            "actor": principal.actor, "on_behalf_of": principal.on_behalf_of,' '            "actor": principal.actor, "on_behalf_of": null,'
breaks "the chain check leaves the person out" $L0082 \
  'kernel.part('\''on_behalf_of'\'', e.on_behalf_of::text)' \
  'kernel.part('\''on_behalf_of'\'', null)'
breaks "a role for people is granted to an agent" $M \
  "  if the_role.for_kind <> 'any' and the_role.for_kind <> holder.kind then" '  if false then'
breaks "the owner's grant may be revoked" $M \
  "  if (found_grant.actor_code = 'owner' and found_grant.role_code = 'owner') or found_grant.role_code = 'job' then" '  if false then'
breaks "the built-in roles' permissions change" $L0021 \
  "  if the_role.code in ('owner', 'job') then" '  if false then'

if run_tests | grep -qE '^(test .* \.\.\. FAILED$|NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks caught: $caught; missed: $missed"
[ "$missed" -eq 0 ] || exit 2
exit 1
