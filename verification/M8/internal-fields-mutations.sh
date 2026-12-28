#!/usr/bin/env bash
# What the owner marks as internal is told to nobody who may not read it (milestone M8), tested: each line below breaks, on purpose, a
# promise of it. Every break must make at least one of the tests named in run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/internal-fields-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="an event" verification/M8/internal-fields-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
W=migrations/0107_attributes_seen.sql
K=crates/ledger-mod-stock/migrations/0014_shelf_by_class.sql
D=crates/ledger-gate/src/dictionary.rs
L=crates/ledger-gate/src/lib.rs
N=crates/ledger-gate/src/lists.rs
R=crates/ledger-gate/src/reports.rs
Q=crates/ledger-gate/src/said.rs
I=crates/ledger-gate/src/imports.rs
P=crates/ledger-mod-sales/src/products.rs
S=crates/ledger-services/src/imports.rs
H=crates/ledger-gate/src/handlers/imports.rs
files="$W $K $D $L $N $R $Q $I $P $S $H"
for f in $files; do
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed (the module's migrations are built into it)
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo test -q -p ledgerd --test internal_fields --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledgerd --test internal_fields --no-fail-fast 2>&1 \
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

breaks 'a variant is read whole whoever asks' $W \
  'and not foundation.holds_class(f.field_class))' \
  'and false)'
breaks 'a retired field'\''s values are told' $W \
  'f.record_type = '\''variant'\'' and f.name = kv.key' \
  'f.record_type = '\''variant'\'' and f.status = '\''active'\'' and f.name = kv.key'
breaks 'an attribute that is no field goes too' $W \
  'where not exists (select 1 from foundation.field_def f' \
  'where exists (select 1 from foundation.field_def f' \
  'and not foundation.holds_class(f.field_class))' \
  'and foundation.holds_class(f.field_class))'
breaks 'the service role reads the bare column' $W \
  'revoke select on kernel.item_variant from ledger_app;' \
  ''
breaks 'the shelf gives every attribute' $K \
  'kernel.attributes_seen(b, v.attributes) as attributes,' \
  'v.attributes,'
breaks 'a report names an article by the bare column' $R \
  'cross join jsonb_each_text(s.attributes) a' \
  'cross join jsonb_each_text(x.attributes) a'
breaks 'a list does not say which of a variant'\''s fields it left out' $N \
  'let mut withheld = self.withheld(tx, "variant").await?;' \
  'let mut withheld: Vec<(String, String)> = Vec::new();'
breaks 'an event is shown whole' $L \
  '.map(|event| dictionary::event_for(self.modules(), event, &own, &classes))' \
  '.map(|event| Some(&own).map(|_| event).unwrap_or_default())'
breaks 'an event tells an item'\''s own field' $D \
  'Some(Target::Record { record_type, .. }) => leave_out(&[record_type], "", inputs),' \
  'Some(Target::Record { record_type, .. }) => leave_out(&[record_type; 0], "", inputs),'
breaks 'an event tells a line'\''s own field' $D \
  'leave_out(&["line"], "", line);' \
  'leave_out(&["nothing"], "", line);'
breaks 'an event tells what a new variant holds' $D \
  '"variant.add" => {' \
  '"variant.nothing" => {'
breaks 'an event tells what a new item'\''s variants hold' $D \
  '"item.add" => {' \
  '"item.nothing" => {'
breaks 'an event tells a mapping'\''s value for the whole file' $D \
  '"import.map" => {' \
  '"import.nothing" => {'
breaks 'an event tells the mapping that was kept' $D \
  'event["result"].get_mut("mapping")' \
  'event["result"].get_mut("nothing")'
breaks 'an event tells a size given to the whole file' $D \
  'kept.is_none()' \
  'kept.is_none() || true'
breaks 'an event under a field'\''s old name is shown whole' $D \
  '.find(|f| f.name == name || f.old_names.iter().any(|before| before == name))' \
  '.find(|f| f.name == name)'
breaks 'a held change in the events is shown whole' $D \
  'Some("approval.request") => &event["result"]["command"],' \
  'Some("approval.request") => &event["command"],'
breaks 'an agent reads a request whole' $Q \
  'if principal.kind == "agent" {' \
  'if false && principal.kind == "agent" {'
breaks 'a person who decides does not see what' $Q \
  'if principal.kind == "agent" {' \
  'if true || principal.kind == "agent" {'
breaks 'an agent is not told what was left out' $Q \
  'if !left_out.is_empty() {' \
  'if false && !left_out.is_empty() {'
breaks 'a file'\''s samples are shown' $I \
  '*samples = Value::Null;' \
  'let _ = &samples;'
breaks 'a column is judged by its header alone' $I \
  '.and_then(|mapped| mapped.columns.get(&column.column));' \
  '.and_then(|mapped| mapped.columns.get(&0));'
breaks 'a file'\''s mapping tells its value for every row' $I \
  'fixed.retain(|field, _| kept(field).is_none());' \
  'fixed.retain(|field, _| kept(field).is_none() || true);'
breaks 'a platform'\''s options are shown' $P \
  'OPTIONS.iter().any(|(_, value)| *value == field)' \
  'OPTIONS.iter().any(|(_, value)| *value == field && value.is_empty())'
breaks 'a refused mapping quotes the cell' $H \
  'Some(class) => Err(class.as_str()),' \
  'Some(_) => Ok(first.as_str()),'
breaks 'a refused mapping forgets what the column filled until now' $H \
  '.and_then(|mapping| mapping.columns.get(column));' \
  '.and_then(|mapping| mapping.columns.get(&0));'
breaks 'a refused mapping doesn'\''t go by the header' $H \
  'proposal[*column - 1].proposed.as_ref()' \
  'None::<&String>'
breaks 'a refused mapping doesn'\''t ask the class of a new field' $H \
  '.or_else(|| kept_as_new(inputs, field, &classes));' \
  '.or_else(|| kept_as_new(inputs, "", &classes));'
breaks 'a preview'\''s reasons quote the cells' $S \
  'let Some(class) = class else {' \
  'let Some(class) = class.filter(|class| class.is_empty()) else {'

[ "$matched" -gt 0 ] || { echo "no break holds ONLY=$ONLY" >&2; exit 64; }
if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
