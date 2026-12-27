#!/usr/bin/env bash
# What a business decided on a permission outlives a pack's upgrade (milestone M8), tested: each line below breaks, on purpose, a
# promise of it. What somebody set or took away last stays, a profile's word is no decision, a group taken away doesn't come back in
# parts, and what stays wider than the pack's comes first and is asked about once. Every break must make at least one of the tests
# named in run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/kept-permissions-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="a group" verification/M8/kept-permissions-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
R=crates/ledger-services/src/packs/rights.rs
L=crates/ledger-services/src/packs/plan.rs
I=crates/ledger-services/src/packs/installer.rs
G=crates/ledger-gate/src/lib.rs
M=migrations/0099_kept_permissions.sql
files="$R $L $I $G $M"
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
     || ! scripts/capped cargo test -q -p ledger-services --lib --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test kept_permissions --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  { scripts/capped cargo test -p ledger-services --lib --no-fail-fast rights::
    scripts/capped cargo test -p ledgerd --test kept_permissions --no-fail-fast; } 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}
missed=0; caught=0; matched=0
once() { # the text is in the file exactly once (it may span lines)
  [ "$(FROM="$2" perl -0ne 'print scalar(() = /\Q$ENV{FROM}\E/g)' "$1")" = 1 ]
}
# description, file, the text as it is, the text broken; and for a break in two places, the second text as it is and
# broken
breaks() {
  local what="$1" src="$2" from="$3" to="$4" from2="${5-}" to2="${6-}" out failed
  # ONLY=<words>: run only the breaks whose description holds them
  if [ -n "${ONLY-}" ] && [[ "$what" != *"$ONLY"* ]]; then return; fi
  matched=$((matched+1))
  if ! once "$src" "$from" || { [ -n "$from2" ] && ! once "$src" "$from2"; }; then
    echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return
  fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  [ -n "$from2" ] && FROM="$from2" TO="$to2" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  if git diff --quiet -- "$src"; then echo "NOT RUN  $what (the break changed nothing)"; missed=$((missed+1)); return; fi
  out="$(run_tests)"
  restore
  if grep -qE '^(NOBUILD|error: could not compile)' <<<"$out"; then echo "NOT RUN  $what (the broken code does not build)"; missed=$((missed+1)); return; fi
  failed="$(printf '%s\n' "$out" | grep -E '^FAIL ' | sed -E 's/^FAIL +//' | sort -u)"
  if [ -n "$failed" ]; then
    caught=$((caught+1)); echo "CAUGHT   $what: $(printf '%s\n' "$failed" | wc -l) test(s) fail"; printf '%s\n' "$failed" | sed 's/^/           /'
  else
    missed=$((missed+1)); echo "MISSED   $what: no test fails"
  fi
}

breaks 'an upgrade asks nobody' $L \
  '"permission" => laid != Laid::Install,' \
  '"permission" => laid == Laid::Profile,'
breaks 'a profile writes over a permission that stands' $L \
  '"permission" => laid != Laid::Install,' \
  '"permission" => laid == Laid::Upgrade,'
breaks 'a profile gives back what was taken away' $L \
  'if !found["decided"].is_null() && (laid == Laid::Upgrade || found["own"].is_null()) {' \
  'if !found["decided"].is_null() && (laid == Laid::Upgrade) {'
breaks 'a profile'\''s word is a decision' $G \
  ' and l.source is distinct from '\''profile'\'' \' \
  ' \'
breaks 'the installer'\''s word is a decision' $G \
  'where a.kind <> '\''installer'\'' and l.source' \
  'where l.source'
breaks 'who asked decided, not who approved' $G \
  'coalesce(y.code, a.code)' \
  'a.code'
breaks 'the first word counts, not the last' $G \
  'order by e.result ->> '\''role'\'', e.result ->> '\''resource'\'', e.seq desc) l' \
  'order by e.result ->> '\''role'\'', e.result ->> '\''resource'\'', e.seq) l'
breaks 'what the pack has no longer goes, whoever set it' $L \
  '.filter(|step| step.kind == "permission" || !step.key.contains(":remove:"))' \
  '.filter(|step| !step.key.contains(":remove:"))'
breaks 'what is wider comes last' $L \
  '    kept.insert(wider.len(), line);' \
  '    kept.push(line);'
breaks 'nobody is asked about what is wider' $I \
  'finishing(&code, &plan),' \
  'json!({"code": code}),'
breaks 'a group taken away comes back in parts' $G \
  '.and_then(|group| decision(&group))' \
  '.and_then(|group| decision(&group[1..]))'
breaks 'everything taken away comes back as a group' $G \
  '.or_else(|| decision("group:*"))' \
  '.or_else(|| decision("group:none"))'
breaks 'a group made narrower is widened by its parts' $R \
  'if !wider(theirs, whole) {' \
  'if whole.word.is_some() || !wider(theirs, whole) {'
breaks 'a group brings a command back unsaid' $G \
  'resource == "group:*" || group == resource' \
  'resource == "group:*" && group == resource'
breaks 'a group widens a narrowed command unsaid' $R \
  'lifts(theirs, own).then(|| {' \
  'own.word.is_none().then(|| {'
breaks 'a lower limit that holds beside the group is not said' $R \
  '!wider(own, whole) && (lifts(whole, own) || !wider(whole, own))' \
  '!wider(own, whole)'
breaks 'a lower limit that holds beside the group is asked about' $R \
  'let given = whole.unwrap_or(theirs);' \
  'let given = theirs;'
breaks 'a lower limit that holds beside the group is passed over' $R \
  'if !more && !wider(given, own) {' \
  'if !more && !wider(theirs, own) {'
breaks 'a group is said to lift a lower limit' $R \
  'word.remove("limits");' \
  'word.remove("nothing");'
breaks 'the group the pack gives instead is not named' $L \
  'groups.iter().find(of).map(|(group, _)| group)' \
  'groups.iter().find(of).map(|(group, _)| group).filter(|_| false)'
breaks 'after a stop nobody hears what a group brought back' $L \
  'if made.contains(&step.key) {' \
  'if made.is_empty() {'
breaks 'an answered question is asked again' $M \
  'where t.business_id = b and t.subject = asked and a.kind <> '\''installer'\'');' \
  'where t.business_id = b and t.subject = asked and a.kind = '\''installer'\'');'
breaks 'a later version'\''s word answers a question' $M \
  'where t.business_id = b and t.subject = asked and a.kind <> '\''installer'\'');' \
  'where t.business_id = b and t.subject = asked);'
breaks 'an older question stays open' $M \
  't.subject ->> '\''permission'\'' = asked ->> '\''permission'\'' and t.subject <> asked;' \
  't.subject ->> '\''permission'\'' = asked ->> '\''permission'\'' and false;'
breaks 'a question outlives its reason' $M \
  'and not t.subject ->> '\''permission'\'' = any (open_now)' \
  'and false'
breaks 'what is wider still is asked about no more' $M \
  'and not coalesce(r -> '\''still'\'', '\''[]'\''::jsonb) ? (t.subject ->> '\''permission'\'');' \
  'and true;'
breaks 'who sees one shop sees what a role may do' $M \
  ' and t.subject ->> '\''permission'\'' is null)' \
  ')'
breaks 'own on a command is narrow' $R \
  '        ("own", _) => 2,' \
  '        ("own", _) => 0,'
breaks 'numbers are compared as letters' $R \
  '(Some(one), Some(other)) => one > other,' \
  '(Some(one), Some(other)) => one.to_string() > other.to_string(),'
breaks 'no limit is not wider' $R \
  '        None => true,' \
  '        None => false,'
breaks 'a currency is not looked at' $R \
  'Some(own) if name == "currency" => own != most,' \
  'Some(own) if name == "currency" => own != own,'
breaks 'one that runs is as one that proposes' $R \
  '(proposes(other) && !proposes(one))' \
  '(proposes(one) && !proposes(one))'
breaks 'everywhere is as wide as one unit' $R \
  '("all", _) => 2,' \
  '("all", _) => 1,'
breaks 'one word more is not wider' $R \
  'list(own).iter().any(|word| !allowed.contains(word))' \
  'list(own).iter().all(|word| !allowed.contains(word))'

[ "$matched" -gt 0 ] || { echo "no break holds ONLY=$ONLY" >&2; exit 64; }
if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
