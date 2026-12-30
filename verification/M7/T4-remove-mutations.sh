#!/usr/bin/env bash
# The tests of M7's task 4, tested: each line below breaks, on purpose, a promise of a pack's removal (PCK-011, PCK-012,
# PCK-017, PCK-020, PCK-021; DEP-004). Then the installer's gate tests, the list of what the service's role may call, and
# the packs through ledgerd and tql are run. Every break must make at least one of them fail. The files are restored
# after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M7/T4-remove-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
R=migrations/0039_pack_removal.sql
N=migrations/0099_kept_permissions.sql
G=crates/ledger-gate/src/lib.rs
P=crates/ledger-services/src/packs/plan.rs
I=crates/ledger-services/src/packs/installer.rs
# the latest definition of pack.begin (task 4b replaced task 4's)
U=migrations/0040_pack_upgrade.sql
# the latest definition of what uses an object (task 5e replaced task 4's, with a line's field and a measure; M8,
# task 8b-1, again: a pack's measure is held back by the business's own measures only; task 8b-2, again: a variant's
# field by the variants that hold it; task 3, again: the five new kinds of the installer's sections; task 6b, again:
# a subject; task 8b-3, again: a field's holders named as items or parties)
F=migrations/0069_variant_groupings.sql
# control.pack_object_use is replaced in 0077 (M8, what a removed pack leaves behind)
L0077=migrations/0077_settings_in_profile.sql
# these functions are replaced in 0079 (M8, the value of a setting taken back)
L0079=migrations/0079_setting_unset.sql
files="$R $N $G $P $I $U $F $L0077 $L0079"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p ledgerd -p tql >/dev/null 2>&1 || \
     ! scripts/capped cargo test -q -p ledger-gate --test holds --test installer --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test packs --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-gate --test installer --test holds --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledgerd --test packs --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}

missed=0; caught=0
breaks() { # description, file, the text as it is (one line), the text broken
  local what="$1" src="$2" from="$3" to="$4" out failed
  # ONLY=<pattern>: run only the breaks whose description matches it
  if [ -n "${ONLY-}" ] && ! printf '%s\n' "$what" | grep -qE -- "$ONLY"; then return; fi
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

breaks "a pack that is not installed is removed" $R \
  "  if held.state not in ('installed', 'installing') then" "  if false then"
breaks "a removal ends installed" $N \
  "  ends := case when held.state = 'removing' then 'removed' else 'installed' end;" "  ends := case when held.state = 'removing' then 'installed' else 'installed' end;"
breaks "a removed pack begins again" $U \
  "      perform kernel.invalid(pg_catalog.format('pack %s was removed: a removed pack is not installed again', code));" "      null;"
breaks "an object leaves a pack that is not being removed" $R \
  "  if not found or held.state not in ('removing', 'upgrading') then" "  if not found then"
breaks "an object the pack never made leaves it" $R \
  "    perform kernel.invalid(pg_catalog.format('pack %s made no %s %s that is still its own'," "    perform pg_catalog.length(pg_catalog.format('pack %s made no %s %s that is still its own',"
breaks "the installer's door retires a business rule" $R \
  "  if held = 'business' then" "  if false then"
breaks "an account with entry lines counts as unused" $L0079 \
  "    return case when n > 0 then pg_catalog.format('it has %s entry line%s', n, case when n = 1 then '' else 's' end) end;" "    return case when false then pg_catalog.format('it has %s entry line%s', n, case when n = 1 then '' else 's' end) end;"
breaks "a field that holds values counts as unused" $L0079 \
  "    return case when n > 0 then pg_catalog.format('it holds values in %s %s', n," "    return case when false then pg_catalog.format('it holds values in %s %s', n,"
breaks "the service's role is given the removal" $R \
  "revoke all on function control.retire_pack(jsonb) from public;" "grant execute on function control.retire_pack(jsonb) to ledger_app;"
breaks "a pack that another requires is removed" $P \
  "                && other.requires.iter().any(|(needed, _)| needed == code)" "                && false"
breaks "what is used is removed all the same" $P \
  "                faults.push(Fault::new(&object.kind, &object.code, used.clone()));" "                let _ = used;"
breaks "objects are retired in the order they were made" $P \
  "            .rev()" "            "
breaks "a field is released, not retired" $P \
  "        \"field\" => {" "        \"no-such-kind\" => {"
breaks "a pack already removed is removed again" $I \
  "        \"removed\" => {" "        \"gone\" => {"
breaks "what a step took from a pack is recorded as made" $G \
  "            let sql = if made[\"removed\"] == true {" "            let sql = if false {"

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
