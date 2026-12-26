#!/usr/bin/env bash
# The guided set-up, a shop's packs and a profile used together (milestone M8), tested: each line below breaks, on purpose,
# a promise of it. A plan looks at what the business has before its first step: the same is kept and said, what differs
# stops it with nothing made; a location stays one in a profile; the set-up makes what a pack adds, and takes back nothing.
# Every break must make at least one of the tests named in run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/fix-e2e-2-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="set-up" verification/M8/fix-e2e-2-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
K=migrations/0075_what_is_there.sql
N=crates/ledger-mod-stock/migrations/0004_locations_kept.sql
L=crates/ledger-services/src/packs/plan.rs
F=crates/ledger-services/src/profiles.rs
S=crates/ledger-control/src/setup.rs
G=crates/ledger-gate/src/lib.rs
U=crates/ledger-gate/src/setup.rs
# these functions are replaced in 0079 (M8, the value of a setting taken back)
L0079=migrations/0079_setting_unset.sql
files="$K $N $L $F $S $G $U $L0079"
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
     || ! scripts/capped cargo test -q -p ledgerd --test profiles --test shop_from_nothing --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  scripts/capped cargo test -p ledgerd --test shop_from_nothing --test profiles --no-fail-fast 2>&1 \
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

breaks 'what differs is kept too' $L \
  '            if !differs.is_empty() {' \
  '            if false {'
breaks 'what is there is made again' $L \
  '            gone.push((step.kind.clone(), step.code.clone()));' \
  '            gone.push((step.kind.clone(), step.code.clone())); steps.push(step);'
breaks 'nobody is told of a flag that differs' $L \
  '                    (wants != *has && !left_out).then(|| match (name.as_str(), has) {' \
  '                    (false && wants != *has && !left_out).then(|| match (name.as_str(), has) {'
breaks 'a profile writes over the permissions of the business' $L \
  '        "permission" | "setting_value" => for_profile,' \
  '        "permission" | "setting_value" => false && for_profile,'
breaks 'a location of a file of before stays an account' $F \
  '            !place' \
  '            true'
breaks 'the locations are among the accounts too' $G \
  '                    accounts.retain(|account| !has(&account["code"]));' \
  '                    accounts.retain(|account| !has(&account["code"]) || true);'
breaks 'the set-up does not see the sales pack' $U \
  '            sales: has("sales"),' \
  '            sales: false && has("sales"),'
breaks 'a key of any length' $G \
  '        if length > LONGEST_KEY {' \
  '        if false {'
breaks 'every pack in the key by its name' $U \
  '            format!("setup:{}:profile2:{short}", &plan.digest[..32])' \
  '            let _ = short; format!("setup:{}:profile:{}", &plan.digest[..32], packs.join("+"))'
breaks 'the next steps ask for what the answers settle' $S \
  '    let settled = |code: &str| found.sales && settles(answers, code);' \
  '    let settled = |code: &str| false && settles(answers, code);'
breaks 'with the stock pack a place is a plain account' $S \
  '    let (locations, mut accounts) = if found.stock {' \
  '    let (locations, mut accounts) = if false {' \
  '                ("kind", text(if found.stock { "shop" } else { "quantity" })),' \
  '                ("kind", text("quantity")),'
breaks 'opening stock by a journal, valued or not' $S \
  '        if found.stock {' \
  '        if false {'
breaks 'a location becomes the in-transit one' $N \
  '    if '\''in-transit'\'' in (m ->> '\''kind'\'', kind) then' \
  '    if false then'
breaks 'a setting with only its default is taken for set' $L0079 \
  '                     order by x.seq desc limit 1) v on v.value is not null' \
  '                     order by x.seq desc limit 1) v on false'

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
