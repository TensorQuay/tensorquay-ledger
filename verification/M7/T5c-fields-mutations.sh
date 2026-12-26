#!/usr/bin/env bash
# The tests of M7's task 5c, tested: each line below breaks, on purpose, a promise of a record's fields as groupings
# (RPT-002, and RPT-006 for a grouping). Then the builder's tests, the gate's field tests and the office's year through
# ledgerd and tql are run. Every break must make at least one of them fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M7/T5c-fields-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
# control.record_fields_on as it is now: M8's task 8b-3 replaced it, with a variant's fields
V=migrations/0069_variant_groupings.sql
B=crates/ledger-control/src/reports.rs
R=crates/ledger-gate/src/reports.rs
# the core's subject as it is shipped now: task 5e replaced the function, with the column of a line's fields, and M8's
# task 8b-3 again, with the variant column and the grouping item_code
S=migrations/0069_variant_groupings.sql
files="$V $B $R $S"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p ledgerd -p tql -p ledger-sim >/dev/null 2>&1 || \
     ! scripts/capped cargo test -q -p ledger-control --test reports --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-gate --test report_fields --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test reports --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-control --test reports --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledger-gate --test report_fields --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledgerd --test reports --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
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

breaks "a version that takes effect tomorrow is read today" $V \
  "  until := ((on_day + 1)::timestamp at time zone zone);" "  until := ((on_day + 2)::timestamp at time zone zone);"
breaks "a version that takes effect on the day is not read that day" $V \
  "  until := ((on_day + 1)::timestamp at time zone zone);" "  until := ((on_day + 0)::timestamp at time zone zone);"
breaks "a fact is read as of the day, not as the latest known" $V \
  "                            f.name, case when f.time_kind = 'fact' then c.latest_custom -> f.slot else c.then_custom -> f.slot end)" "                            f.name, case when f.time_kind = 'none' then c.latest_custom -> f.slot else c.then_custom -> f.slot end)"
breaks "a field of a class the session does not hold is given" $V \
  "                      and f.slot is not null and foundation.holds_class(f.field_class)" "                      and f.slot is not null and true"
breaks "a record that did not exist yet has its facts" $V \
  "     where x.then_version is not null)" "     where true)"
breaks "a new business's subject does not name its party and item columns" $S \
  "  values (b, 'journal_line', 'journal_line', 'day', 'units', 'dims', 'journal-read', 'core', 'party_id', 'item_id', 'line_fields'," "  values (b, 'journal_line', 'journal_line', 'day', 'units', 'dims', 'journal-read', 'core', null, null, 'line_fields',"
breaks "a field's class is not needed to group by it" $B \
  "                    needs.push((code.clone(), field.class.clone()));" "                    let _ = field;"
breaks "a field's class is not needed to filter on it" $B \
  "            needs.push((filter.grouping.clone(), field.class.clone()));" "            let _ = field;"
breaks "a personal field is said to be unknown, not personal" $B \
  "        if field.class == \"personal\" {" "        if false {"
breaks "a record's fields are read as of today whatever the period" $B \
  "                    let day = binds.add(&last_day);" "                    let day = binds.add(today);"
breaks "a record's fields are joined again for every field named" $B \
  "                if !joins.iter().any(|join| join.contains(&joined)) {" "                if true {"
breaks "a class the asker does not hold is let through" $R \
  "                .filter(|(_, class)| class != \"public\" && !held.contains(&class.as_str()))" "                .filter(|(_, class)| class.is_empty())"
breaks "the answer does not say the day its fields were read" $R \
  "            \"fields_as_of\": statement.fields_on," "            \"fields_as_of\": Value::Null,"
breaks "a retired field is still a grouping" $R \
  "       and f.status = 'active'), '[]'::jsonb))\";" "       and true), '[]'::jsonb))\";"
breaks "today is the server's day, not the business's" $R \
  "select to_char(now() at time zone b.time_zone, 'YYYY-MM-DD') from" "select to_char((now() at time zone 'Pacific/Kiritimati') + interval '2 days', 'YYYY-MM-DD') from"

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
