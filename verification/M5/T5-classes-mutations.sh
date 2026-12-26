#!/usr/bin/env bash
# The tests of M5's task 5, tested: each line below breaks, on purpose, the classes of the business's own fields and
# who may set them: personal values in the event or with the others, the views' filters, editable_by, an agent's
# person, the class bank, redaction, the manager's "fields only", the default class. Then the tests of task 5 and the
# access table are run. Every break must make at least one of them fail. The files are restored after each.
#
# Run from the root of the repository, with nothing unstaged in the files it changes:
#   verification/M5/T5-classes-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
D=crates/ledger-gate/src/dictionary.rs
G=crates/ledger-gate/src/lib.rs
C=crates/ledger-control/src/lib.rs
M=migrations/0025_field_access.sql
files="$D $G $C $M"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p tql >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-gate --test field_classes --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test access_table --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-gate --test field_classes --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledgerd --test access_table --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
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

breaks "a personal value is written into the event" $G \
  'dictionary::without_personal(*target, &mut recorded, fields);' 'let _ = (target, fields, &mut recorded);'
breaks "a personal value is sent with the others" $D \
  '.filter(|field| (field.field_class == "personal") == personal)' '.filter(|_| !personal)'
breaks "the table of the others takes a personal value" $M \
  "if exists (select 1 from pg_catalog.jsonb_object_keys(new.custom) k" "if false and exists (select 1 from pg_catalog.jsonb_object_keys(new.custom) k"
breaks "the personal view shows values without the class" $M \
  "case when foundation.holds_class('personal') then r.custom else '{}'::jsonb end as custom," "r.custom as custom,"
breaks "the views give every class" $M \
  "where foundation.holds_class(f.field_class)" "where true"
breaks "editable_by is not checked" $G \
  'if !may {' 'if false && !may {'
breaks "an agent passes on its own role alone" $G \
  'for actor in std::iter::once(&principal.actor).chain(principal.on_behalf_of.iter())' 'for actor in std::iter::once(&principal.actor)'
breaks "the owner's every class leaves out bank" $C \
  'None => classes.extend(["internal", "personal", "cost", "bank"].map(String::from)),' 'None => classes.extend(["internal", "personal", "cost"].map(String::from)),'
breaks "every group does not let the owner set a field" $M \
  "or exists (select 1 from control.permission p where p.business_id = g.business_id" "or false and exists (select 1 from control.permission p where p.business_id = g.business_id"
breaks "a redaction leaves the personal values" $M \
  "for each row when (old.redacted_at is null and new.redacted_at is not null)" "for each row when (false)"
breaks "the manager gets no field permissions" $M \
  "where exists (select 1 from control.role r where r.business_id = b and r.code = 'manager')" "where false"
breaks "a new field is internal unless it says otherwise" $M \
  "alter table foundation.field_def alter column field_class set default 'public';" "alter table foundation.field_def alter column field_class set default 'internal';"
breaks "an item's field may be personal" $M \
  "if d ->> 'field_class' = 'personal' and f.record_type <> 'party' then" "if false then"

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
