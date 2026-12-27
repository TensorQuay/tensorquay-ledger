#!/usr/bin/env bash
# The tests of M7's task 5, tested: each line below breaks, on purpose, a promise of the reporting model (RPT-001,
# RPT-003, RPT-004, RPT-005, RPT-009, RPT-010, RPT-011, RPT-013). Then the builder's tests, the gate's report tests and
# the shop's four weeks through ledgerd and tql are run. Every break must make at least one of them fail. The files are
# restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M7/T5-reporting-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
M=migrations/0041_reporting.sql
# the journal's view as it is now: task 5e's migration replaced it again, with a line's fields, and M8's task 8b-3
# again, with the line's variant and its item's code
# and again by 0085 (M8, a line of a place goes by the place): what a session sees is stated there now, in two halves. These
# break the half of money and the boundaries; the goods' half has its own in verification/M8/stock-by-place-mutations.sh
V=migrations/0085_stock_by_place.sql
N=migrations/0089_tax_lines.sql
B=crates/ledger-control/src/reports.rs
R=crates/ledger-gate/src/reports.rs
D0095=migrations/0095_reports_by_day.sql
files="$M $V $N $B $R $D0095"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p ledgerd -p tql -p ledger-sim >/dev/null 2>&1 || \
     ! scripts/capped cargo test -q -p ledger-control --test reports --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-gate --test reports --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test reports --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-control --test reports --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledger-gate --test reports --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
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

breaks "a hold is counted as posted" $D0095 \
  "   where e.phase = 'posted'" "   where e.phase <> 'void'"
breaks "a day is the server's, not the business's" $D0095 \
  "         (l.effective_at at time zone b.time_zone)::date as day," "         (l.effective_at at time zone 'UTC')::date as day,"
breaks "a session of one unit sees every unit's lines" $D0095 \
  "              or e.org_unit_id::text = any (" "              or true or e.org_unit_id::text = any ("
breaks "a session sees the units it does not reach" $D0095 \
  "              or e.org_unit_id::text = any ((select pg_catalog.string_to_array(coalesce(pg_catalog.current_setting('ledger.units', true), ''), ','))::text[])" "              or e.org_unit_id::text <> all ((select pg_catalog.string_to_array(coalesce(pg_catalog.current_setting('ledger.units', true), ''), ','))::text[])"
breaks "a session that sees its own records sees none" $D0095 \
  "                  and foundation.sees_own_event(e.business_id, e.event_id)))" "                  and false))"
breaks "a session of another business sees these lines" $D0095 \
  "     and e.business_id::text = (select coalesce(pg_catalog.current_setting('ledger.business_id', true), ''))" "     and e.business_id::text <> ''"
breaks "a unit's codes come from the unit up, not from the root down" $D0095 \
  "                  order by length(up.path)) as codes" "                  order by length(up.path) desc) as codes"
breaks "a measure's column may be any text" $M \
  "  column_name       text check (column_name ~ '^[a-z][a-z0-9_]{0,62}\$')," "  column_name       text,"
breaks "a new business gets no model" $N \
  "  perform control.ship_report_model(new.id);" "  null;"
breaks "a value is written into the statement" $B \
  "        format!(\"\${}\", self.0.len())" "        format!(\"'{value}'\")"
breaks "a name that is not a plain word is taken" $B \
  "    if plain(name) {" "    if true {"
breaks "an unknown grouping is let through" $B \
  "            None => faults.push(format!(\"there is no grouping {code}\"))," "            None => drop(code),"
breaks "a money measure comes without its currency" $B \
  "    if money" "    if false"
breaks "the period leaves out its last day" $B \
  "        conditions.push(format!(\"{day} <= {}::date\", binds.add(to)));" "        conditions.push(format!(\"{day} < {}::date\", binds.add(to)));"
breaks "a unit's filter takes the unit alone" $B \
  "                .map(|code| format!(\"{} = any(l.\\\"{column}\\\")\", binds.add(code)))" "                .map(|code| format!(\"{} = l.\\\"{column}\\\"[cardinality(l.\\\"{column}\\\")]\", binds.add(code)))"
breaks "units roll up one level off" $B \
  "                            format!(\"{column}[least({}, cardinality({column}))]\", depth + 1)" "                            format!(\"{column}[least({}, cardinality({column}))]\", depth + 2)"
breaks "the statement asks for more rows than the limit and one" $B \
  "    sql.push_str(&format!(\" limit {}\", question.limit + 1));" "    sql.push_str(&format!(\" limit {}\", question.limit + 100));"
breaks "lines a measure says nothing of are in the answer" $B \
  "    if !values.is_empty() && values.iter().all(Option::is_some) {" "    if false {"
breaks "a sum below zero is given below zero" $B \
  "                format!(\"-{aggregate}\")" "                aggregate.clone()"
breaks "a report's transaction may write" $R \
  "        sqlx::query(\"set transaction read only\")" "        sqlx::query(\"select 1\")"
breaks "a question the limit stops is answered as any failure" $R \
  "    matches!(error, sqlx::Error::Database(db) if db.code().as_deref() == Some(\"57014\"))" "    matches!(error, sqlx::Error::Database(db) if db.code().as_deref() == Some(\"no such code\"))"
breaks "an answer cut at the limit does not say so" $R \
  "        let more = found.len() > statement.limit;" "        let more = false;"
breaks "a report is run as the owner, whoever asks" $R \
  "        let mut tx = self.session(principal).await?;" "        let mut tx = self.session(&Principal::built_in(\"owner\")).await?;"

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
