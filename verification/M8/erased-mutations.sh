#!/usr/bin/env bash
# Erased means erased (milestone M8), tested: each line below breaks, on purpose, a promise of it. A file's rows go when they
# are done; a person who is erased is blanked wherever they stand, in requests, follow-ups, refusals, tasks and reasons;
# another person of the same name keeps everything; what must stay is said; and an erasure opens nothing else. Every break
# must make at least one of the tests named in run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/erased-mutations.sh
# or only the breaks whose description matches a pattern (grep -E):
#   ONLY="follow-up" verification/M8/erased-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
M=migrations/0080_erased_means_erased.sql
# what 0081 replaced or added: which texts may name somebody, and who else holds a value
T=migrations/0081_erased_twice_told.sql
# 0082 replaced kernel.event_reason_goes: the salts go with it
L0082=migrations/0082_the_chain_whole.sql
N=crates/ledger-mod-customers/migrations/0004_erased_words.sql
G=crates/ledger-gate/src/lib.rs
P=crates/ledger-gate/src/handlers/privacy.rs
I=crates/ledger-gate/src/handlers/imports.rs
J=crates/ledger-gate/src/jobs.rs
S=crates/ledgerd/tests/support/mod.rs
A=docs/ARCHITECTURE.md
files="$M $T $L0082 $N $G $P $I $J $S $A"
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
     || ! scripts/capped cargo test -q -p ledgerd --test erased --test shop_from_nothing --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-gate --lib --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  { scripts/capped cargo test -p ledgerd --test erased --no-fail-fast
    scripts/capped cargo test -p ledgerd --test shop_from_nothing -- the_examples_of_the_architecture
    scripts/capped cargo test -p ledger-gate --lib; } 2>&1 \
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
  # ONLY=<pattern>: run only the breaks whose description matches it (grep -E)
  if [ -n "${ONLY-}" ] && ! printf '%s\n' "$what" | grep -qE -- "$ONLY"; then return; fi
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

breaks 'the cells of a row stay when it is applied' $M \
  '           cells = case when outcome <> '\''applied'\'' then x.cells end' \
  '           cells = x.cells'
breaks 'the row that repeats another stays when the file is applied whole' $M \
  '    if batch.state = '\''applied'\'' then' \
  '    if false then'
breaks 'the other rows go while the file is open' $M \
  '    if batch.state = '\''applied'\'' then' \
  '    if true then'
breaks 'the cells stay when the batch is cancelled' $M \
  'set cells = null -- cancelled' \
  'set cells = x.cells -- cancelled'
breaks 'a row'\''s key goes with its cells' $M \
  '           key = case when x.cells is null then x.key else one ->> '\''key'\'' end,' \
  '           key = null,'
breaks 'the upgrade leaves the rows of files that are over' $M \
  '   and (k.state in ('\''applied'\'', '\''cancelled'\'') or' \
  '   and (k.state in ('\''cancelled'\'') or'
breaks 'the upgrade takes the rows that are not done' $M \
  '(k.state = '\''partly_applied'\'' and x.outcome = '\''applied'\''));' \
  '(k.state = '\''partly_applied'\''));'
breaks 'a file left alone goes after 29 days' $J \
  'UNFINISHED_IMPORT_DAYS: i32 = 30' \
  'UNFINISHED_IMPORT_DAYS: i32 = 29'
breaks 'a file left alone goes after 31 days' $J \
  'UNFINISHED_IMPORT_DAYS: i32 = 30' \
  'UNFINISHED_IMPORT_DAYS: i32 = 31'
breaks 'the file'\''s name is in the upload'\''s event' $I \
  '["batch", "kind", "file_digest", "total_rows"]' \
  '["batch", "kind", "file_name", "file_digest", "total_rows"]'
breaks 'the file'\''s name stays' $M \
  'update control.import_batch i set file_name = '\''[redacted]'\''' \
  'update control.import_batch i set file_name = i.file_name'
breaks 'the rows of an open file keep them' $M \
  'update control.import_row x set cells = control.without_them(x.cells, who)' \
  'update control.import_row x set cells = x.cells'
breaks 'a decided request keeps them' $M \
  'set inputs = control.without_them(p.inputs, who), reason' \
  'set inputs = p.inputs, reason'
breaks 'a request that waits and names them waits on' $M \
  'where p.business_id = b and p.status = '\''pending'\'' and (' \
  'where p.business_id = b and false and ('
breaks 'a follow-up keeps them' $M \
  'set inputs = control.without_them(f.inputs, who), reason' \
  'set inputs = f.inputs, reason'
breaks 'a follow-up that waits and names them is run' $M \
  'where f.business_id = b and f.status = '\''waiting'\'' and (' \
  'where f.business_id = b and false and ('
breaks 'a refusal keeps what it quotes' $M \
  'set refusal = control.without_them(r.refusal, who)' \
  'set refusal = r.refusal'
breaks 'a refusal'\''s own key keeps the phone' $M \
  'delete from control.refused_key r where r.business_id = b and (' \
  'delete from control.refused_key r where false and ('
breaks 'a task keeps them' $M \
  'set subject = control.without_them(t.subject, who), sentence' \
  'set subject = t.subject, sentence'
breaks 'the reason of an event stays' $M \
  'where e.business_id = b and e.reason is not null and (' \
  'where e.business_id = b and false and ('
breaks 'the notes are not looked for elsewhere' $N \
  'n.body is not null' \
  'false'
breaks 'the proofs of consent are not looked for elsewhere' $N \
  'c.evidence is not null' \
  'false'
breaks 'a name alone names them' $M \
  'union all select x, control.alone(x), false, true from pg_catalog.unnest(names) x)' \
  'union all select x, control.alone(x), true, true from pg_catalog.unnest(names) x)'
breaks 'a phone is looked for as it was written' $M \
  'select x, control.phone_pattern(x) as p, x = any (sure) as sure' \
  'select x, control.alone(x) as p, x = any (sure) as sure'
breaks 'a phone is found inside a longer number' $M \
  'else '\''(?<![0-9]|[0-9][.,])(?:' \
  'else '\''(?:' \
  '|| '\''(?![0-9]|[.,][0-9])'\'' end' \
  '|| '\'''\'' end'
breaks 'an amount is taken for a phone' $M \
  '|| '\''(?![0-9]|[.,][0-9])'\'' end' \
  '|| '\''(?![0-9])'\'' end'
breaks 'what must stay is not said' $M \
  ''\''reasons_blanked'\'', seqs, '\''stays'\'', stays)' \
  ''\''reasons_blanked'\'', seqs, '\''stays'\'', '\''[]'\''::jsonb)'
breaks 'the events that lost their reason are not named' $M \
  ''\''reasons_blanked'\'', seqs, '\''stays'\'', stays)' \
  ''\''reasons_blanked'\'', '\''[]'\''::jsonb, '\''stays'\'', stays)'
breaks 'the erasure'\''s own reason may name them' $M \
  '  if theirs is not null and exists (select 1' \
  '  if false and exists (select 1'
breaks 'an erasure may change another part of an event' $L0082 \
  '         = pg_catalog.to_jsonb(old) - '\''{reason,reason_salt,inputs_salt,inputs_digest}'\''::text[] then' \
  '         is not null then'
breaks 'a reason may be exchanged' $L0082 \
  '     and (new.reason is null or new.reason = old.reason)' \
  '     and true'
# an event's reason without an erasure: two triggers refuse it, one of 0080 and one of 0082, so no single break opens it. The
# test an_erasure_takes_only_reasons_and_salts (chain_whole) tries both
breaks 'an erasure may change what a request asked' $M \
  '     and pg_catalog.to_jsonb(new) - '\''inputs'\'' - '\''reason'\'' = pg_catalog.to_jsonb(old) - '\''inputs'\'' - '\''reason'\'' then' \
  '     then'
breaks 'an erased party takes a name again' $M \
  'p.id = one and p.redacted_at is not null;' \
  'p.id = one and false;'
breaks 'the events are named to whoever erases' $P \
  'if personal && events.as_array()' \
  'if (personal || true) && events.as_array()'
breaks 'nobody is warned of a phone in a reason' $P \
  '    if said.into_iter().any(looks_like_contact) {' \
  '    if said.into_iter().any(|_| false) {'
breaks 'the search leaves out the documents in json' $S \
  '('\''uuid'\''::regtype, '\''bytea'\''::regtype,' \
  '('\''uuid'\''::regtype, '\''jsonb'\''::regtype, '\''bytea'\''::regtype,'
breaks 'the search leaves out the modules'\'' schemas' $S \
  'n.nspname !~ '\''^pg_'\''' \
  'n.nspname !~ '\''^(pg_|mod_)'\'''
breaks 'an example of the architecture names an option that is not there' $A \
  'tql report query --measures units_sold --group-by' \
  'tql report query --measures units_sold --by'
breaks 'a phone that another has too names one of them' $T \
  'or control.phone_digits(h.x) = control.phone_digits(g)' \
  'or false'
breaks 'a phone another had before is not theirs' $T \
  'where v.business_id = b and v.phone ~ (select p from hint)' \
  'where v.business_id = b and v.phone ~ (select p from hint) and v.superseded_by_event_id is null'
breaks 'an e-mail that another has too names one of them' $T \
  'where v.business_id = b and v.email ~* (select p from hint)' \
  'where v.business_id = b and false'
breaks 'a personal field that another has too names one of them' $T \
  'where c.business_id = b and c.kind = '\''party'\'' and f.value ~* (select p from hint)' \
  'where c.business_id = b and false'
breaks 'the same person entered twice is another' $T \
  'where p.business_id = b and p.id <> all (ids)' \
  'where p.business_id = b and p.id <> ids[1]'
breaks 'a choice names a person' $M \
  '(where f.data_type = '\''text'\'' and control.may_name_alone(x.value))' \
  '(where control.may_name_alone(x.value))'
breaks 'any text of a personal field names a person' $M \
  '(where f.data_type = '\''text'\'' and control.may_name_alone(x.value))' \
  '(where f.data_type = '\''text'\'')'
breaks 'a text without five digits names a person' $T \
  ''\''[^0-9]'\'', '\'''\'', '\''g'\'')) >= 5)' \
  ''\''[^0-9]'\'', '\'''\'', '\''g'\'')) >= 0)'
breaks 'an address with an @ names nobody' $T \
  '  select (value ~ '\''@'\'' or pg_catalog' \
  '  select (false or pg_catalog'
breaks 'a member'\''s number names nobody' $T \
  ''\''[^0-9]'\'', '\'''\'', '\''g'\'')) >= 5)' \
  ''\''[^0-9]'\'', '\'''\'', '\''g'\'')) >= 50)'
breaks 'a personal field is not blanked beside something sure' $M \
  '    emails || fields || array(' \
  '    emails || array('
breaks 'a shared phone is not blanked beside the code' $M \
  '                where not sure and pg_catalog.btrim(x) <> '\'''\''),' \
  '                where not sure and x !~ '\''[0-9]'\'' and pg_catalog.btrim(x) <> '\'''\''),'
breaks 'a shared phone may stand in the erasure'\''s own reason' $M \
  'from one where contact and pg_catalog' \
  'from one where (sure or not contact) and pg_catalog'
breaks 'a name is found with one blank only' $M \
  ''\''[[:space:]\u00a0]+'\'', '\''(?:[[:space:]\\u00a0]|\\\\[nrt])+'\'', '\''g'\'')' \
  ''\''[[:space:]\u00a0]+'\'', '\'' '\'', '\''g'\'')'
breaks 'a dry run does not say the key or the reason is refused' $P \
  '            let said: Vec<&str> = step.reason.into_iter().chain([step.key]).collect();' \
  '            let said: Vec<&str> = step.reason.into_iter().chain([step.key]).filter(|_| !step.preview).collect();'
breaks 'a word that begins like a month is one' $T \
  '\m(jan(uary)?|feb(ruary)?|mar(ch)?|apr(il)?|may|june?|july?|aug(ust)?|sept?(ember)?|oct(ober)?|nov(ember)?|dec(ember)?)\M.{0,8}' \
  '\m(jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)[a-z]*\M.{0,8}'
breaks 'the first digits of a postcode are a year like one' $T \
  '.{0,8}\m[0-9]{4}\M|' \
  '.{0,8}\m[0-9]{4}|'
breaks 'a year before the month is no date' $T \
  '|\m[0-9]{4}\M.{0,3}\m' \
  '|\m[0-9]{4}\Mnever\m'
breaks 'an e-mail with a month in it is a date' $T \
  '     and (value ~ '\''@'\'' or value !~* '\''' \
  '     and (value !~* '\'''
breaks 'nobody is told who has the same phone or e-mail' $P \
  'same_contact(same, personal)' \
  'same_contact(&same[..0], personal)'
breaks 'who has the same phone is said to whoever erases' $P \
  'same_contact(same, personal)' \
  'same_contact(same, personal || true)'
breaks 'the answer counts nobody' $P \
  'done.result["same_contact"] = json!(same.len());' \
  'done.result["same_contact"] = json!(0);'
breaks 'the event ties the two together' $P \
  'done.result["same_contact"] = json!(same.len());' \
  'done.result["same_contact"] = json!(same);'
breaks 'a party merged into another is said by its old code' $T \
  'q.id = coalesce(p.merged_into_id, p.id)' \
  'q.id = p.id'
breaks 'their own merged party is another' $T \
  '(p.id = one.root or p.merged_into_id = one.root)' \
  '(p.id = one.root)'
breaks 'the same e-mail is not said' $T \
  'control.others_holding(had.b, had.ids, had.emails) o' \
  'control.others_holding(had.b, had.ids, '\''{}'\'') o'
breaks 'the same phone is not said' $T \
  'control.others_holding(had.b, had.ids, had.phones) o' \
  'control.others_holding(had.b, had.ids, '\''{}'\'') o'

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ $((caught+missed)) -gt 0 ] || { echo "no break matches: nothing is proved"; exit 2; }
[ "$missed" -eq 0 ] && exit 1 || exit 2
