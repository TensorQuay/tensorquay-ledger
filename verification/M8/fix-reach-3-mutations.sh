#!/usr/bin/env bash
# Where a command lands is asked before it runs (milestone M8, after fix-reach-2), tested: each line below breaks, on
# purpose, a promise of it. A command that names another shop's location is refused for where it lands before anything
# there is looked at, in a preview and in an approval too; the early check never looks at a document named; a request is
# found by its people, on the page as by a command; a task by who sees the location it names and reaches its cause; a
# variant that is still held names a location in sight or none. Every break must make at least one of the tests named in
# run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/fix-reach-3-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="request" verification/M8/fix-reach-3-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
K=migrations/0072_lands_first.sql
N=migrations/0099_kept_permissions.sql
G=crates/ledger-gate/src/lib.rs
H=crates/ledger-gate/src/handlers
S=crates/ledger-mod-stock/src/lib.rs
X=crates/ledger-mod-sales/src/lib.rs
files="$K $N $G $H/mod.rs $H/journal.rs $H/calculations.rs $H/approvals.rs $S $X"
for f in $files; do
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed (the module's migrations are built into it)
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p ledgerd -p tql >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test approval_page --test reach --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-gate --test calculations --test recheck --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  { scripts/capped cargo test -p ledgerd --test reach --test approval_page --no-fail-fast 2>&1
    scripts/capped cargo test -p ledger-gate --test calculations --test recheck --no-fail-fast 2>&1; } \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}

missed=0; caught=0
once() { # the text is in the file exactly once (it may span lines)
  [ "$(FROM="$2" perl -0ne 'print scalar(() = /\Q$ENV{FROM}\E/g)' "$1")" = 1 ]
}
# description, file, the text as it is, the text broken; and for a break in two places, the second text as it is and
# broken
breaks() {
  local what="$1" src="$2" from="$3" to="$4" from2="${5-}" to2="${6-}" out failed
  # ONLY=<words>: run only the breaks whose description holds them
  if [ -n "${ONLY-}" ] && [[ "$what" != *"$ONLY"* ]]; then return; fi
  if ! once "$src" "$from" || { [ -n "$from2" ] && ! once "$src" "$from2"; }; then
    echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return
  fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  [ -n "$from2" ] && FROM="$from2" TO="$to2" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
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

breaks 'the early check removed' $G \
  '            if named.iter().any(|unit| !reach.covers(unit)) {' \
  '            if false && named.iter().any(|unit| !reach.covers(unit)) {'
breaks 'a preview not checked early' $G \
  '            if named.iter().any(|unit| !reach.covers(unit)) {' \
  '            if !dry_run && named.iter().any(|unit| !reach.covers(unit)) {'
breaks 'a held command not checked early when it is approved' $G \
  '            if named.iter().any(|unit| !reach.covers(unit)) {' \
  '            if approval.is_none() && named.iter().any(|unit| !reach.covers(unit)) {'
breaks 'the stock module names no location first' $S \
  '                for name in ["location", "from"] {' \
  '                for name in ["none", "none"] {'
breaks 'where a stock move leaves not looked at' $S \
  '                for name in ["location", "from"] {' \
  '                for name in ["location", "location"] {'
breaks 'the sale named looked at first too' $X \
  '    sqlx::query_scalar("select unnest(mod_sales.landing($1))")' \
  '    sqlx::query_scalar("select unnest(mod_sales.lands('\''refund.record'\'', $1))")'
breaks 'a journal'\''s accounts not looked at' $H/journal.rs \
  '            .filter_map(|line| line["account"].as_str())' \
  '            .filter_map(|line| line["none"].as_str())'
breaks 'a calculation'\''s accounts not looked at' $H/calculations.rs \
  '        let accounts = ["from", "to"]' \
  '        let accounts = ["none", "none"]'
breaks 'an entry lands at the root whatever it names' $K \
  '              when exists (select 1 from named n where n.path is not null)' \
  '              when false'
breaks 'the farthest unit over an entry'\''s locations' $K \
  '   order by pg_catalog.length(u.path) desc' \
  '   order by pg_catalog.length(u.path) asc'
breaks 'an account that does not exist passed over' $K \
  '     and not exists (select 1 from named n where n.id is null)' \
  '     and true'
breaks 'approval.get gives a request to who may not find it' $H/approvals.rs \
  '            if !gate.finds(principal, "approval.get", number).await? {' \
  '            if false && !gate.finds(principal, "approval.get", number).await? {'
breaks 'a request'\''s state told before whose it is' $G \
  '        if !self.finds(principal, name, number).await? {' \
  '        if false && !self.finds(principal, name, number).await? {'
breaks 'one unit in reach is enough for a request' $G \
  'whose.units.iter().all(|unit| permit.reach.covers(unit))' \
  'whose.units.is_empty() || whose.units.iter().any(|unit| permit.reach.covers(unit))'
breaks 'its proposer does not find a request' $G \
  '        if whose.made_by(principal) {' \
  '        if false && whose.made_by(principal) {'
breaks 'the page tells everyone that the request exists' $G \
  '        if !self.finds(&person, "approval.get", number).await?' \
  '        if false && !self.finds(&person, "approval.get", number).await?'
breaks 'a task'\''s location not looked at' $N \
  '              and not coalesce(foundation.sees_unit(a.org_unit_id), false))' \
  '              and false)'
breaks 'a task'\''s cause not looked at' $N \
  '     and (t.subject ->> '\''cause_event'\'' is null' \
  '     and (true or t.subject ->> '\''cause_event'\'' is null'
breaks 'a task'\''s document not looked at' $N \
  '                      where d.business_id = t.business_id and d.number = t.subject ->> '\''document'\'' and not kernel.in_reach(d))' \
  '                      where false)'
breaks 'a recheck'\''s posting not looked at' $N \
  '                        and not coalesce(kernel.event_in_reach(x.created_event_id), false))' \
  '                        and false)'
breaks 'task.close finds any task' $K \
  '  if not found or not control.task_in_reach(t) then' \
  '  if not found then'
breaks 'variant.close names the first location there is' $K \
  '   order by seen desc, a.code limit 1;' \
  '   order by a.code limit 1;'
breaks 'variant.close names a location out of sight' $K \
  '  if held.seen is false then' \
  '  if false then'

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
