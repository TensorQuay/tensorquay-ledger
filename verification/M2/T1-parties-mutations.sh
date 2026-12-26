#!/usr/bin/env bash
# The tests of M2's first task, tested: each line below breaks the parties (the migration or the gate) in one
# way, on purpose, and the tests of the gate and of the service are run. Every break must make at least one
# test fail. The file is restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   . .dev/local.env && scripts/dev-db up && verification/M2/T1-parties-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
# M4, task 1 (30 November 2026) moved the commands into crates/ledger-gate/src/handlers/: the anchors that moved
# with them point there now, on the same faults.
# 30 November 2026 (scripts/check-break-anchors, case BLD-012): the breaks whose text later work had changed point at
# the same faults in the code as it is now.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
# M8, the chain whole: these functions are replaced in 0082
L0082=migrations/0082_the_chain_whole.sql
files="migrations/0004_parties.sql crates/ledger-gate/src/lib.rs crates/ledger-gate/src/handlers/master_data.rs migrations/0005_items.sql migrations/0011_org_units.sql migrations/0023_hash_alg.sql migrations/0034_versions_carried.sql migrations/0059_valuation.sql $L0082"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# The migrations are built into the kernel crate: touch it so that a broken migration is really the one tested.
run_tests() {
  touch crates/ledger-kernel/src/lib.rs
  scripts/capped cargo test -p ledger-gate --test parties --no-fail-fast 2>&1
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
M=migrations/0004_parties.sql
# M5 task 1c: a break that names $Lnnnn is re-pointed to the definition in force (a later migration replaced the first)
L0023=migrations/0023_hash_alg.sql
L0005=migrations/0005_items.sql
L0011=migrations/0011_org_units.sql
L0034=migrations/0034_versions_carried.sql
# M8 task 2b: kernel.write_entry, post_entry, append_event, reverse_event and reconcile are replaced by 0059
L0059=migrations/0059_valuation.sql
breaks "a role the business does not have is accepted" $L0011 \
  'if not exists (select 1 from kernel.party_role_kind k where k.business_id = b and k.role = role_word) then' 'if false then'
breaks "a party code is not checked as used" $L0011 \
  'if exists (select 1 from kernel.party p where p.business_id = b and pg_catalog.upper(p.code) = pg_catalog.upper(code)) then' 'if false then'
breaks "the core ships one role only" $M \
  "select new.id, r from pg_catalog.unnest(array['customer', 'supplier', 'employee', 'own_business']) as r;" "select new.id, r from pg_catalog.unnest(array['customer']) as r;"
breaks "an update that gives nothing is accepted" $L0034 \
  "if not (change ? 'name' or change ? 'phone' or change ? 'email') then" 'if false then'
breaks "a change may take effect before the party existed" $L0034 \
  "'party %s: a change cannot take effect before the party''s first version (%s)', code, first_from));" "'party %s: a change cannot take effect before the party''s first version (%s)', code, first_from)) where false;"
breaks "the version before is not superseded" $L0034 \
  '   where v.business_id = b and v.party_id = pid and v.version = cur.version;' '   where false;'
breaks "what an update does not give is lost" $L0034 \
  "case when change ? 'phone' then nullif(change ->> 'phone', '') else base.phone end," "nullif(change ->> 'phone', ''),"
breaks "the digest of the inputs is not kept" $L0082 \
  '  if event ->> '\''inputs_digest'\'' is not null then' \
  '  if false then'
G=crates/ledger-gate/src/lib.rs
MD=crates/ledger-gate/src/handlers/master_data.rs
breaks "a phone and an email are kept in the event" $MD \
  'for field in ["name", "phone", "email"] {' 'for field in ["name"] {'
breaks "the event does not name the party" $MD \
  'map.insert("party_id".into(), result["id"].clone());' 'let _ = &result;'
# re-anchored in M5, task 1b: the comparison by digest now names the row's algorithm (decision 0009); the break is the same
breaks "a repeat is compared by the inputs kept, not as sent" $G \
  '(Some(told), _) => told,' \
  '(Some(_), _) => stored_inputs == *inputs,'
breaks "as of a time reads the current version" $G \
  'else v.valid_from <= $3::timestamptz end"' 'else v.superseded_by_event_id is null end"'

if run_tests | grep -qE '^(test .* \.\.\. FAILED$|NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks caught: $caught; missed: $missed"
[ "$missed" -eq 0 ] || exit 2
exit 1
