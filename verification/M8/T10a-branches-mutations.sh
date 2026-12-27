#!/usr/bin/env bash
# Two shops and a warehouse (milestone M8, task 10a, first part), tested: each line below breaks, on purpose, the world
# `shop-branches`, the key's reading of who works where, or the play with everybody's own credential. The breaks of the world are
# tested by ledger-sim's shop_branches tests, those of the play by ledgerd's branches_world. Every break must make at least one test
# fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/T10a-branches-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
W=crates/ledger-sim/src/world/shop_branches.rs
R=crates/ledger-sim/src/replay.rs
V=crates/ledger-sim/src/world.rs
S=migrations/0085_stock_by_place.sql
D0095=migrations/0095_reports_by_day.sql
files="$W $R $V $S $D0095"
for f in $files; do
  # restore is `git checkout`: a file git does not know would keep its break (found in task 1a)
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
failed_of() { sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'; }
run_world() {
  if ! scripts/capped cargo test -q -p ledger-sim --test shop_branches --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-sim --test shop_branches --no-fail-fast 2>&1 | failed_of
}
run_service() {
  if ! scripts/capped cargo build -q -p ledger-sim -p tql -p ledgerd >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledgerd --test branches_world 2>&1 | failed_of
}
missed=0; caught=0
breaks() { # description, file, the text as it is (one line), the text broken; run by $runner
  local what="$1" src="$2" from="$3" to="$4" out failed
  if [ "$(grep -cF -- "$from" "$src")" != 1 ]; then echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return; fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  if git diff --quiet -- "$src"; then echo "NOT RUN  $what (the break changed nothing)"; missed=$((missed+1)); return; fi
  out="$(run_$runner)"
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

runner=world
# the world
breaks 'a transfer arrives a day early' $W \
  'const ON_THE_WAY: u32 = 2;' \
  'const ON_THE_WAY: u32 = 1;'
breaks 'what is on its way is at the shop already' $W \
  '        let lands = if by_transit { TRANSIT } else { place };' \
  '        let lands = if by_transit && day == 0 { TRANSIT } else { place };'
breaks 'the staff of the other shop sell at their own' $W \
  '        let (theirs, other) = (0, 1);' \
  '        let (theirs, other) = (1, 1);'
breaks 'the count finds two pairs missing' $W \
  '                quantity("BND-ADJUST", &code, 1),' \
  '                quantity("BND-ADJUST", &code, 2),'
breaks 'the pair given back lies at its own shop' $W \
  '            (BRANCHES[1 - branch].place, "owner")' \
  '            (BRANCHES[branch].place, "owner")'
breaks 'a sale is its neighbour'"'"'s in the figures' $W \
  'of.unwrap_or(unit).to_string()' \
  'of.map_or("SHOP-BUGIS", |_| unit).to_string()'
breaks 'a place where nothing moved is left out' $W \
  '    let mut shelves: BTreeMap<&str, i64> = unit_of.values().map(|unit| (*unit, 0)).collect();' \
  '    let mut shelves: BTreeMap<&str, i64> = BTreeMap::new();'
breaks 'the cost is left out of the figures' $W \
  '                    "COGS" => entry.cost += line.amount(),' \
  '                    "COGS" => entry.cost += 0 * line.amount(),'
# the key's reading of who works where
breaks 'nobody is asked where they work' $V \
  '    if setup.profile != shop_branches::PROFILE {' \
  '    if setup.profile != "nowhere" {'
# the play through the service
runner=service
breaks 'everything is the owner'"'"'s again' $R \
  '            own.push(("LEDGER_CREDENTIAL".into(), key.clone()));' \
  '            let _ = key;'
breaks 'the supplier is not named in the books' $W \
  '            lines.push(money("RECEIVED-NOT-BILLED", -value).for_party("P-SUPPLY"));' \
  '            lines.push(money("RECEIVED-NOT-BILLED", -value));'
breaks 'a refusal of who asks passes for any refusal' $R \
  '                if *expected == rule && step.actor.is_some() => {}' \
  '                if *expected != rule && step.actor.is_some() => {}'
breaks 'a line of a place goes by its entry again, as before 0085' $D0095 \
  '       where p.org_unit_id is not null' \
  '       where p.org_unit_id is not null and p.org_unit_id = m.org_unit_id'

echo "caught $caught, missed $missed"
[ "$missed" -eq 0 ] && exit 1
exit 2
