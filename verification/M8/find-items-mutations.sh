#!/usr/bin/env bash
# Which article a line of an order is (milestone M8, design section 31), tested: each line below breaks a promise of it, on purpose.
# Every break must make at least one of the tests named in run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/find-items-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="several" verification/M8/find-items-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
F=crates/ledger-mod-sales/migrations/0011_find_items.sql
O=crates/ledger-mod-sales/src/orders.rs
E=migrations/0092_external_id_again.sql
S=crates/ledger-services/src/imports.rs
C=crates/tql/src/main.rs
G=crates/ledger-gate/src/imports.rs
P=packs/domain/sales-1.5.toml
Y=crates/ledger-mod-sales/migrations/0012_products.sql
Z=migrations/0093_products.sql
MANY=crates/ledger-mod-sales/migrations/0017_many_articles.sql
files="$Y $Z $F $O $E $S $C $G $P $MANY"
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
     || ! scripts/capped cargo test -q -p ledgerd --test orders --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  { scripts/capped cargo test -p ledgerd --test orders --no-fail-fast 2>&1; } \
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

breaks 'the platform'\''s id is not looked for' $MANY \
  'mod_sales.answered(m ->> '\''source'\'', t.item_id) x' \
  'mod_sales.answered(m ->> '\''source'\'', null) x'
breaks 'a SKU of theirs is not looked for' $MANY \
  'mod_sales.answered((m ->> '\''source'\'') || '\''.sku'\'', pg_catalog.upper(t.sku)) x' \
  'mod_sales.answered((m ->> '\''source'\'') || '\''.sku'\'', null) x'
breaks 'our SKU goes before what a person said' $MANY \
  'select 4, v.sku, '\''sku'\'', null' \
  'select 0, v.sku, '\''sku'\'', null'
breaks 'a SKU of several things is an article'\''s' $MANY \
  'where not t.sku_many and v.business_id' \
  'where v.business_id'
breaks 'two ids under one SKU are not seen' $MANY \
  'pg_catalog.count(distinct l.item_id) + pg_catalog.count(distinct l.words) filter (where l.item_id is null) > 1' \
  'pg_catalog.count(distinct l.words) filter (where l.item_id is null) > 1'
breaks 'two words under one SKU are not seen' $MANY \
  'pg_catalog.count(distinct l.item_id) + pg_catalog.count(distinct l.words) filter (where l.item_id is null) > 1' \
  'pg_catalog.count(distinct l.item_id) > 1'
breaks 'what stood for several is forgotten once it is booked' $O \
  '.filter_map(|order| order["many"].as_array())' \
  '.filter_map(|order| order["none"].as_array())'
breaks 'a SKU remembered as several'\''s is taken again' $MANY \
  'or mod_sales.word_digest(l.sku) in (select r.digest from remembered r where r.what = '\''sku'\'') as many' \
  'as many'
breaks 'words remembered as several'\''s are taken again' $MANY \
  'or mod_sales.word_digest(l.words) in (select r.digest from remembered r where r.what = '\''words'\'') as many' \
  'as many'
breaks 'an id nobody answered goes by words that two ids have' $MANY \
  'where not (t.item_id is not null and t.words_many)' \
  'where true'
breaks 'two products of one name are one by their words' $F \
  'select mod_sales.words_key(case when sku is null or words is null then words else pg_catalog.upper(sku) || '\'' | '\'' || words end)' \
  'select mod_sales.words_key(words)'
breaks 'a no-break space makes another article' $Z \
  '[\s\u00a0\u2007\u202f]+' \
  '[ ]+'
breaks 'the orders that wait are not counted' $F \
  'pg_catalog.count(distinct pg_catalog.upper(l.order_name)) as orders,' \
  '1::bigint as orders,'
breaks 'the prices are not said' $F \
  ''\''prices'\'', pg_catalog.to_jsonb(r.prices),' \
  ''\''prices'\'', null,'
breaks 'what waits in most orders is not first' $F \
  'order by t.orders desc, t.ask_id) as place' \
  'order by t.orders, t.ask_id) as place'
breaks 'one SKU for one article can'\''t be said' $F \
  ''\''or'\'', case when r.several and r.item_id is null and r.words is not null' \
  ''\''or'\'', case when false'
breaks 'the answers a file is read by are not said' $O \
  '("answers_used", "used")' \
  '("answers_used", "none")'
breaks 'an answer put right asks about each order booked before' $O \
  'if answered && self.of("total").and_then(cents) == Some(whole) {' \
  'if false {'
breaks 'an unknown article keeps the file'\''s SKU' $O \
  'UNKNOWN.into(),' \
  '"known article".into(),'
breaks 'the preview asks nothing' $S \
  'answer[*name] = asks.clone();' \
  'let _ = (name, asks);'
breaks 'a mapping without any of the three is taken' $O \
  'if !["sku", "item_id", "item_words"].into_iter().any(has) {' \
  'if false {'
breaks 'a source of two words is taken' $O \
  'if !source.is_empty() && !shaped {' \
  'if false && !shaped {'
breaks 'the words are told to who may not see them' $G \
  '(name, json!({"count": all["count"]}))' \
  '(name, all)'
breaks 'what a file asks is not said between two applies' $G \
  '["mapped", "previewed", "partly_applied"].contains(&state.as_str())' \
  '["mapped", "previewed"].contains(&state.as_str())'
breaks 'tql doesn'\''t show what the file asks' $C \
  'if last.get(name).is_some() {' \
  'if false {'
breaks 'an agent replaces an answer alone' $P \
  'condition = "replaces_answer > 0" # an answer replaced' \
  'condition = "replaces_answer > 1" # an answer replaced'
breaks 'a wrong answer stays for ever' $E \
  'if coalesce((mapping ->> '\''replace'\'')::boolean, false) then' \
  'if false then'
breaks 'an answer is replaced without a word' $E \
  'if coalesce((mapping ->> '\''replace'\'')::boolean, false) then' \
  'if true then'
breaks 'an answer becomes another kind of thing' $E \
  'if there.record_type <> rtype then' \
  'if false then'
breaks 'what it was before is not said' $E \
  ''\''was'\'', pg_catalog.jsonb_build_object('\''type'\'', there.record_type, '\''code'\'', there.record_code));' \
  ''\''was'\'', null);'
if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
