#!/usr/bin/env bash
# The tests of M3's first task, tested: each line below breaks the organisation tree in one way, on purpose, and
# the tests of the tree are run. Every break must make at least one test fail, and keep the migration valid, so
# that it fails the test it is for (M2, task 2). The file is restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   . .dev/local.env && scripts/dev-db up && verification/M3/T1-tree-mutations.sh
# or only the breaks whose description matches a pattern (grep -E), the others said to be NOT ASKED:
#   ONLY="..." verification/M3/T1-tree-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
files="migrations/0088_closed_shops.sql migrations/0072_lands_first.sql migrations/0011_org_units.sql migrations/0012_dimensions.sql migrations/0055_documents.sql"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# The migrations are built into the kernel crate: touch it so that a broken migration is really the one tested.
run_tests() {
  touch crates/ledger-kernel/src/lib.rs
  scripts/capped cargo test -p ledger-gate --test structure --no-fail-fast 2>&1
}

missed=0; caught=0
all=0; asked=0
if [ -n "${ONLY-}" ]; then echo "only the breaks that match: $ONLY"; else echo "every break is run: no ONLY is given"; fi
breaks() { # description, file, the text as it is, the text broken
  local what="$1" src="$2" from="$3" to="$4" out failed
  all=$((all+1))
  if [ -n "${ONLY-}" ] && ! printf '%s\n' "$what" | grep -qE -- "$ONLY"; then echo "NOT ASKED $what"; return; fi
  asked=$((asked+1))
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

M=migrations/0011_org_units.sql
# M8, after fix-reach-2: kernel.unit_for_entry is replaced in 0072, its choice made by kernel.entry_lands
L0072=migrations/0072_lands_first.sql
# M5 task 1c: a break that names $Lnnnn is re-pointed to the definition in force (a later migration replaced the first)
L0012=migrations/0012_dimensions.sql
breaks "a unit may move under itself or below" $M \
  '  if pg_catalog.starts_with(target.path, moved.path) then' '  if false then'
breaks "the root may move" $M \
  '  if moved.parent_id is null then' '  if false then'
# M8: kernel.close_unit is replaced by 0088; its breaks point there
L0088=migrations/0088_closed_shops.sql
breaks "the root may close" $L0088 \
  '  if closing.parent_id is null then' '  if false then'
breaks "a unit with open documents may close" $L0088 \
  '  if open_documents > 0 then' '  if false then'
breaks "a unit with open units under it may close" $L0088 \
  '  if open_children > 0 then' '  if false then'
# M8 task 2a: kernel.write_entry, post_entry and create_document are replaced by 0055; their breaks point there
L0055=migrations/0055_documents.sql
breaks "a closed unit takes a new document" $L0055 \
  "  if the_unit.status = 'closed' then" '  if false then'
breaks "a location of a closed unit takes a new document" $L0072 \
  "    if loc.status = 'closed' then" '    if false then'
breaks "a line may name another unit" $L0072 \
  "    if line ->> 'unit' is not null and pg_catalog.upper(line ->> 'unit') <> chosen.code then" '    if false then'
breaks "a unit given need not hold the locations" $L0072 \
  '    if not pg_catalog.starts_with(loc.path, chosen.path) then' '    if false then'
breaks "the farthest unit instead of the nearest" $L0072 \
  '   order by pg_catalog.length(u.path) desc' '   order by pg_catalog.length(u.path) asc'
breaks "a move leaves what is under the unit behind" $M \
  '   where u.business_id = b and pg_catalog.starts_with(u.path, moved.path);' '   where u.business_id = b and u.id = moved.id;'
breaks "a line forgets its document's unit" $L0012 \
  "  new.org_unit_id := e.org_unit_id;" "  new.org_unit_id := kernel.root_unit(new.business_id);"
breaks "the access epoch is not raised" $M \
  'as $$ update foundation.access_epoch set value = value + 1 where business_id = foundation.current_business() $$;' 'as $$ update foundation.access_epoch set value = value where business_id = foundation.current_business() $$;'
breaks "money may belong to a unit" $M \
  "    elsif record ->> 'unit' is not null then" '    elsif false then'

if run_tests | grep -qE '^(test .* \.\.\. FAILED$|NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks caught: $caught; missed: $missed"
echo "ran $asked of $all breaks"
[ "$missed" -eq 0 ] || exit 2
exit 1
