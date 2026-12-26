#!/usr/bin/env bash
# The tests of M7's task 7a, tested: each line below breaks, on purpose, a promise of the company profile (P1-08,
# F-IN-5). Then the profile's and the packs' planner tests, the export at the gate, the profile through ledgerd and tql,
# and the test that every command is reached through tql (CLI-010) are run.
# Every break must make at least one of them fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M7/T7a-profile-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
R=crates/ledger-services/src/profiles.rs
P=crates/ledger-services/src/packs/plan.rs
GP=crates/ledger-gate/src/packs.rs
G=crates/ledger-gate/src/lib.rs
X=migrations/0052_profile.sql
V=crates/ledger-services/src/lib.rs
Q=crates/tql/src/main.rs
files="$R $P $G $X $V $Q $GP"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p ledgerd -p tql >/dev/null 2>&1 || \
     ! scripts/capped cargo test -q -p ledger-services --test pack_plan --test profile_plan --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-gate --test profile_export --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test profiles --test tql_service --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-services --test profile_plan --test pack_plan --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledger-gate --test profile_export --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledgerd --test profiles --test tql_service --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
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
  failed="$(printf '%s\n' "$out" | grep -E '^FAIL ' | sed -E 's/^FAIL //' | sort -u)"
  if [ -n "$failed" ]; then
    caught=$((caught+1)); echo "CAUGHT   $what: $(printf '%s\n' "$failed" | wc -l) test(s) fail"; printf '%s\n' "$failed" | sed 's/^/           /'
  else
    missed=$((missed+1)); echo "MISSED   $what: no test fails"
  fi
}

# the profile, read
breaks "a pack's manifest is read as a profile" $R \
  "        let Some(Value::Table(head)) = table.get(\"profile\") else {" "        let Some(Value::Table(head)) = table.get(\"pack\") else {"
breaks "a format this build does not know is read" $R \
  "        if format != Some(FORMAT) {" "        if false {"
breaks "the digest holds when it was exported" $R \
  "            head.remove(\"exported_at\");" "            head.remove(\"never\");"

# the profile, planned
breaks "a profile is planned with the installer's commands" $P \
  "            For::Profile { .. } => (def.business, def.business)," "            For::Profile { .. } => (def.command, def.checked_as),"
breaks "a profile's steps share one key" $P \
  "                        For::Profile { prefix } => format!(\"{prefix}:{}:{code}\", def.kind)," "                        For::Profile { prefix } => prefix.clone(),"
breaks "a profile's requirements are not looked at" $P \
  "            &profile.requirements()," "            &[],"
breaks "a requirement's fault is the pack's" $P \
  "                if matches!(mode, For::Pack(_)) {" "                if true {"
breaks "a business's rule is the installer's" $GP \
  "        business: \"rule.set\"," "        business: \"rule.install\","
breaks "a business's measure is the installer's" $GP \
  "        business: \"measure.define\", // a profile's measure is the business's own" "        business: \"measure.install\","

# the export
breaks "the export does not name its business" $G \
  "            json!({\"name\": row.get::<String, _>(1), \"format\": 1, \"exported_at\": row.get::<String, _>(2)})," "            json!({\"name\": \"a business\", \"format\": 1, \"exported_at\": row.get::<String, _>(2)}),"
breaks "a closed unit is exported" $X \
  "   where u.business_id = b and u.status = 'open'" "   where u.business_id = b"
breaks "a unit is exported under itself" $X \
  "'under', p.code)" "'under', u.code)"
breaks "units are exported before the units they are under" $X \
  "order by pg_catalog.length(u.path), u.code)" "order by pg_catalog.length(u.path) desc, u.code)"
breaks "a retired dimension is exported" $X \
  "   where d.business_id = b and d.status = 'active'" "   where d.business_id = b"
breaks "a closed dimension value is exported" $X \
  "   where v.business_id = b and v.status = 'open'" "   where v.business_id = b"
breaks "a pack's role is exported" $X \
  "and m.object_kind = 'role' and m.object_code = r.code)" "and m.object_kind = 'never' and m.object_code = r.code)"
breaks "a permission is exported as first set" $X \
  "'role', p.role_code, 'resource', p.resource, 'scope', p.scope_kind," "'role', p.role_code, 'resource', p.resource, 'scope', 'all',"
breaks "a pack's account is exported" $X \
  "and m.object_kind = 'account' and m.object_code = a.code)" "and m.object_kind = 'never' and m.object_code = a.code)"
breaks "a retired field is exported" $X \
  "   where f.business_id = b and f.origin = 'business' and f.status = 'active'" "   where f.business_id = b and f.origin = 'business'"
breaks "an empty list is exported" $X \
  "then null else x end" "then x else x end"
breaks "a retired measure is exported" $X \
  "   where x.business_id = b and x.origin = 'business' and x.retired_event_id is null" "   where x.business_id = b and x.origin = 'business'"
breaks "every version of a saved report is exported" $X \
  "   where s.business_id = b and s.origin = 'business' and s.retired_event_id is null" "   where s.business_id = b and s.origin = 'business'"
breaks "a retired rule is exported" $X \
  "   where r.business_id = b and r.layer = 'business' and r.retired_event_id is null" "   where r.business_id = b and r.layer = 'business'"
breaks "the packs installed are not required" $X \
  "from control.pack k where k.business_id = b and k.state = 'installed';" "from control.pack k where k.business_id = b and k.state = 'never';"
breaks "an empty section is exported" $X \
  "where pg_catalog.jsonb_typeof(s.value) = 'array');" "where true);"
breaks "a profile is recorded without its digest" $X \
  "  if coalesce(r ->> 'digest', '') !~ '^[0-9a-f]{128}\$' then" "  if false then"

# the service's steps
breaks "ledgerd gives the profile straight to the gate" $V \
  "        \"profile.apply\" => profiles::apply(gate, principal, request, key, dry_run).await," "        \"profile.apply.off\" => profiles::apply(gate, principal, request, key, dry_run).await,"
breaks "a dry run makes the steps" $R \
  "    if dry_run {" "    if false {"
breaks "a step is run without its key" $R \
  "            .run_as(principal, &step.command, &sent, Some(&step.key), false)" "            .run_as(principal, &step.command, &sent, None, false)"
breaks "a replayed step is counted as made" $R \
  "            None if ran.is_replayed() => replayed += 1," "            None if false => replayed += 1,"
breaks "a step refused does not say which" $R \
  "                    step.kind.replace('_', \" \")," "                    \"step\","

# tql
breaks "tql writes no file" $Q \
  "        if arguments[1] == \"export\" && arguments.iter().any(|word| word == \"--file\") {" "        if false && arguments.iter().any(|word| word == \"--file\") {"
breaks "tql sends the file's name, not the file" $Q \
  "        if arguments[1] == \"apply\" && arguments.get(2).is_some_and(|word| !word.starts_with('-')) {" "        if false && arguments.get(2).is_some_and(|word| !word.starts_with('-')) {"

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
