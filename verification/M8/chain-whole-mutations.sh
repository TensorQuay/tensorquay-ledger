#!/usr/bin/env bash
# The audit chain covers the whole event and what it wrote (milestone M8), tested: each line below breaks, on purpose, a
# promise of it. A row changed, gone, put in, or belonging to no event is found; so is any part of an event; an erasure leaves
# nothing to try a guess against, and nothing else goes without one; nothing is written after the event. Every break must make
# at least one of the tests named in run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/chain-whole-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="erasure" verification/M8/chain-whole-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
M=migrations/0082_the_chain_whole.sql
I=migrations/0111_tax_invoice_of_a_receipt.sql
G=crates/ledger-gate/src/lib.rs
J=crates/ledger-gate/src/jobs.rs
files="$M $I $G $J"
for f in $files; do
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p ledgerd >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test chain_whole --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-gate --test crypto_agility --test verify_parts --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  { scripts/capped cargo test -p ledgerd --test chain_whole --no-fail-fast
    scripts/capped cargo test -p ledger-gate --test crypto_agility --test verify_parts --no-fail-fast; } 2>&1 \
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

breaks 'the phase of an entry is not covered' $I \
  ''\''phase'\'', e.phase, ' \
  ''
breaks 'the amount of a line is not covered' $I \
  ''\''amount_minor'\'', l.amount_minor, ' \
  ''
breaks 'the day of an entry is not covered' $I \
  ''\''effective_at'\'', kernel.moment(e.effective_at)' \
  ''\''effective_at'\'', null'
breaks 'a line'\''s own field is not covered' $I \
  ''\''custom'\'', c.custom' \
  ''\''custom'\'', null'
breaks 'the total of a document is not covered' $I \
  ''\''total_minor'\'', d.total_minor, ' \
  ''
breaks 'the kind of a link is not covered' $I \
  ''\''kind'\'', k.kind' \
  ''\''kind'\'', null'
breaks 'the statuses of a document are not covered' $I \
  ''\''status'\'', s.status' \
  ''\''status'\'', null'
breaks 'the time of an event is not covered' $M \
  'kernel.part('\''recorded_at'\'', kernel.moment(e.recorded_at)::text)' \
  'kernel.part('\''recorded_at'\'', null)'
breaks 'the source of an event is not covered' $M \
  'kernel.part('\''source'\'', e.source::text)' \
  'kernel.part('\''source'\'', null)'
breaks 'the correlation id is not covered' $M \
  'kernel.part('\''correlation_id'\'', e.correlation_id)' \
  'kernel.part('\''correlation_id'\'', null)'
breaks 'the business is not covered' $M \
  'kernel.part('\''business_id'\'', e.business_id::text)' \
  'kernel.part('\''business_id'\'', null)'
breaks 'the algorithm'\''s label is not covered' $M \
  'kernel.part('\''hash_alg'\'', e.hash_alg)' \
  'kernel.part('\''hash_alg'\'', null)'
breaks 'the key is not covered' $M \
  'kernel.part('\''idempotency_key'\'', e.idempotency_key)' \
  'kernel.part('\''idempotency_key'\'', null)'
breaks 'what an event reverses is not covered' $M \
  'kernel.part('\''reverses_event_id'\'', e.reverses_event_id::text)' \
  'kernel.part('\''reverses_event_id'\'', null)'
breaks 'the digest of the inputs is not covered' $M \
  'kernel.part('\''inputs_digest'\'', e.inputs_digest)' \
  'kernel.part('\''inputs_digest'\'', null)'
breaks 'a part does not say how long it is' $M \
  'pg_catalog.octet_length(value) || '\'':'\'' || value, '\''-'\'')' \
  'value, '\''-'\'')'
breaks 'a part that is missing reads as an empty one' $M \
  'pg_catalog.octet_length(value) || '\'':'\'' || value, '\''-'\'')' \
  'pg_catalog.octet_length(value) || '\'':'\'' || value, '\''0:'\'')'
breaks 'a moment hangs on the time zone' $M \
  '(extract(epoch from at) * 1000000)::bigint' \
  '(extract(epoch from at::timestamp) * 1000000)::bigint'
breaks 'one salt for everybody' $M \
  '  select pg_catalog.sha256(pg_catalog.uuid_send(pg_catalog.gen_random_uuid()) || pg_catalog.uuid_send(pg_catalog.gen_random_uuid()))' \
  '  select pg_catalog.sha256('\''salt'\''::bytea)'
breaks 'something may be written after the event' $M \
  '    perform kernel.refuse('\''event.written-last'\'', pg_catalog.jsonb_build_object('\''event_id'\'', id),' \
  '    perform pg_catalog.format('\''%s %s'\'', pg_catalog.jsonb_build_object('\''event_id'\'', id),'
breaks 'the digest kept beside is believed' $M \
  '  if wrote is distinct from e.wrote_digest then' \
  '  if false then'
breaks 'a reason that is not the one given passes' $M \
  '    if e.reason_digest is distinct from kernel.salted(e.reason_salt, e.reason) then' \
  '    if false then'
breaks 'a reason that is gone needs no erasure' $M \
  '  elsif e.reason_digest is not null and (e.reason_salt is not null or not kernel.emptied(e.business_id, e.seq, '\''reasons_blanked'\'')) then' \
  '  elsif false then'
breaks 'a salt that is gone needs no erasure' $M \
  '    if not kernel.emptied(e.business_id, e.seq, '\''digests_emptied'\'') then' \
  '    if false then'
breaks 'any erasure excuses any event' $M \
  '                    and r.result -> $3 @> pg_catalog.to_jsonb($2))' \
  '                    and r.result -> $3 is not null)'
breaks 'a form may be taken back' $M \
  '    if form < reached then' \
  '    if false then'
breaks 'an entry under no event is not looked for' $I \
  'and v.id = e.event_id) limit 1)' \
  'and v.id = e.event_id) and false limit 1)'
breaks 'a line under no entry is not looked for' $I \
  'and e.id = l.entry_id) limit 1)' \
  'and e.id = l.entry_id) and false limit 1)'
breaks 'a document under no event is not looked for' $I \
  'and v.id = d.created_event_id) limit 1)' \
  'and v.id = d.created_event_id) and false limit 1)'
breaks 'a line under no document is not looked for' $I \
  'and d.id = l.document_id) limit 1)' \
  'and d.id = l.document_id) and false limit 1)'
breaks 'a line'\''s own fields under no event are not looked for' $I \
  'and v.id = c.created_event_id)' \
  'or true)'
breaks 'a link under no event is not looked for' $I \
  'and v.id = k.event_id)' \
  'or true)'
breaks 'a status under no event is not looked for' $I \
  'and v.id = s.event_id)' \
  'or true)'
breaks 'a document'\''s status is not compared with its last' $I \
  '        and d.status is distinct from (select s.status from kernel.document_status s' \
  '        and false and d.status is distinct from (select s.status from kernel.document_status s'
breaks 'the answer does not say from where on' $I \
  ''\''ok'\'', true, '\''covered_from'\'', first_covered,' \
  ''\''ok'\'', true, '\''covered_from'\'', null,'
breaks 'the answer does not say what is not covered' $I \
  '    '\''note'\'', case when before > 0 then' \
  '    '\''note'\'', case when false then'
breaks 'the night does not look for rows without an event' $J \
  'sqlx::query_scalar("select kernel.verify_rows($1::uuid)")' \
  'sqlx::query_scalar("select jsonb_build_object('\''ok'\'', true, '\''covered_from'\'', 1, '\''b'\'', $1::uuid)")'
breaks 'an erasure leaves the salts of the inputs' $M \
  '     where e.business_id = b and e.id in (select a.id from about a)' \
  '     where e.business_id = b and false and e.id in (select a.id from about a)'
breaks 'an erasure forgets the requests about somebody never made' $M \
  'or pg_catalog.strpos(p.inputs::text, '\''[redacted]'\'') > 0)' \
  ')'
breaks 'an erasure leaves the digests of refusals' $M \
  'set inputs_digest = null where r.business_id = b and r.inputs_digest is not null;' \
  'set inputs_digest = null where false;'
breaks 'an erasure may take a digest that is covered' $M \
  'or (old.form is null and new.inputs_digest is null))' \
  'or new.inputs_digest is null)'
breaks 'a reason'\''s salt may be exchanged' $M \
  '     and (new.reason_salt is not distinct from old.reason_salt or (new.reason_salt is null and new.reason is null))' \
  '     and true'
breaks 'an event of an earlier release needs a salt it never had' $M \
  '     and (new.reason_salt is not distinct from old.reason_salt or (new.reason_salt is null and new.reason is null))' \
  '     and (new.reason_salt is not null or new.reason is null)'
breaks 'an event'\''s columns move under an erasure' $M \
  '         = pg_catalog.to_jsonb(old) - '\''{reason,reason_salt,inputs_salt,inputs_digest}'\''::text[] then' \
  '         is not null then'
breaks 'a key is not known any more after an erasure' $M \
  '              when kernel.emptied(e.business_id, e.seq, '\''digests_emptied'\'') then true' \
  '              when kernel.emptied(e.business_id, e.seq, '\''digests_emptied'\'') then false'
breaks 'a key with other inputs is taken for the same' $M \
  'then e.inputs_digest = kernel.salted(e.inputs_salt, $3)' \
  'then true'
breaks 'a refusal is not known any more after an erasure' $G \
  '(kept["inputs_digest"].is_null() || kept["inputs_digest"] == digest)' \
  '(kept["inputs_digest"] == digest)'
breaks 'two verifications go side by side' $J \
  '        let _alone = self.verifying.lock().await;' \
  '        let _ = self.verifying.lock().await;'
breaks 'a part is as big as the shop' $J \
  '.clamp(1, self.verify_part);' \
  '.max(1);'

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
