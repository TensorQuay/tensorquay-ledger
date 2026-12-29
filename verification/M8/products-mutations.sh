#!/usr/bin/env bash
# A platform's products by file (milestone M8, section 32), tested: each line below breaks a promise of it, on
# purpose. Every break must make at least one of the tests named in run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/products-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="a barcode" verification/M8/products-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
C=migrations/0093_products.sql
S=crates/ledger-mod-sales/migrations/0012_products.sql
K=crates/ledger-mod-stock/migrations/0010_shelf_without_skus.sql
R=crates/ledger-mod-sales/src/products.rs
F=crates/ledger-mod-stock/src/files.rs
MANY=crates/ledger-mod-sales/migrations/0017_many_articles.sql
files="$C $S $K $R $F $MANY"
for f in $files; do
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed (the module's migrations are built into it). One test program,
# and with it the ledgerd it starts: `--tests` would link every one of the package for each break
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo test -q -p ledgerd --test products --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  scripts/capped cargo test -p ledgerd --test products --no-fail-fast 2>&1 \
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

breaks 'a code we make takes a SKU of the file' $S \
  '(m ->> '\''sku'\'')::int - 1))) = c.code)' \
  '(m ->> '\''sku'\'')::int - 1))) = c.code || '\''?'\'')'
breaks 'one SKU on all sizes is each one'\''s own' $MANY \
  'a.skus > 1 or exists' \
  'false or exists'
breaks 'a SKU seen on several is forgotten' $R \
  '                    twice.push(json!({"what": what, "value": value}));' \
  '                    let _ = (what, value, &mut twice as &mut Vec<Value>);'
breaks 'the words of two products are one'\''s' $MANY \
  'a.alike > 1 or exists' \
  'false or exists'
breaks 'a barcode on all sizes is each one'\''s' $MANY \
  'a.barcodes > 1 or exists' \
  'false or exists'
breaks 'a further picture is an article' $S \
  'where t.tells or (not' \
  'where true or (not'
breaks 'a voucher is goods' $R \
  'if self.voucher() {' \
  'if self.voucher() && self.group.name.is_empty() {'
breaks 'a changed handle makes a second article' $R \
  '.find(|one| one.text("moved").is_some())' \
  '.find(|one| one.text("moved") == Some(""))'
breaks 'one size twice is not said' $R \
  'keys.insert(key, article.row) {' \
  'keys.insert(key, article.row).filter(|row| *row < 0) {'
breaks 'two names of one code' $R \
  'if whole && !taken.contains(&code) {' \
  'if whole {'
breaks 'a name that lost its signs is a code' $R \
  'if whole && !taken.contains(&code) {' \
  'if !taken.contains(&code) {'
breaks 'an order'\''s words are not kept' $R \
  'known.insert(format!("{source}.words"), json!(line));' \
  'let _ = line;'
breaks 'the platform'\''s name is not kept' $R \
  'known.insert(format!("{source}.variant"), json!(key));' \
  'let _ = key;'
breaks 'Color is not the field colour' $R \
  '["color", "colour"]' \
  '["colour"]'
breaks 'a product that gets sizes later is another one' $R \
  'find_map(|article| article.text("kin"))' \
  'find_map(|article| article.text("nobody"))'
breaks 'a person who confirms a name is not heard' $C \
  'if (done ->> '\''already'\'')::boolean then' \
  'if false then'
breaks 'an item of that code is not asked about' $R \
  'if item.is_none() && self.held.contains(&code) {' \
  'if item.is_none() && self.held.contains("") {'
breaks 'a new title is not said' $R \
  'named.filter(|named| *named != title)' \
  'named.filter(|named| named.is_empty())'
breaks 'an article that was here gets no name' $R \
  'known.push(json!({"sku": sku, "key": article.text("key"), "line": line}));' \
  'let _ = (sku, line, &mut known as &mut Vec<Value>);'
breaks 'variant.add takes nothing, or both' $C \
  'if (m ? '\''variants'\'') = (m ? '\''sku'\'') then' \
  'if false then'
breaks 'item.add writes no names' $C \
  'jsonb_array_elements(item -> '\''variants'\'')' \
  'jsonb_array_elements(item -> '\''nothing'\'')'
breaks 'Default Title is a size' $C \
  '<> '\''default title'\''), '\'''\'')' \
  '<> '\''default'\''), '\'''\'')'
breaks 'a shelf'\''s rows are not named by handle' $C \
  'when named_by is not null then' \
  'when false then'
breaks 'one SKU on two sizes finds an article' $K \
  'having pg_catalog.count(*) = 1' \
  'having pg_catalog.count(*) >= 1'
breaks 'one SKU on several sizes is added up' $F \
  'if sizes.len() > 1 {' \
  'if sizes.len() > 100 {'
breaks 'a picture on the shelf is a fault' $F \
  'if group.rows.iter().all(|(_, values)| picture(values)) {' \
  'if group.rows.is_empty() {'
breaks 'nobody says whose handles they are' $F \
  'if outside_columns(&LEVELS, mapping).is_some() || has("sku") {' \
  'if outside_columns(&LEVELS, mapping).is_some() || has("sku") || has("handle") {'

breaks 'a name of the file'\''s stays an answer when a second product has it' $MANY \
  '                  or kernel.person_answered(x.seq))' \
  '                  or true)'
breaks 'a person'\''s answer goes the same way' $MANY \
  '                  or kernel.person_answered(x.seq))' \
  '                  or false)'
breaks 'an agent'\''s word is a person'\''s' $C \
  'and a.kind = '\''person'\'')' \
  ')'
breaks 'a new SKU of an old title sells the old article' $MANY \
  'and (kernel.person_answered(x.seq) or pg_catalog.upper(x.sku) = pg_catalog.upper(t.sku))) f' \
  ') f'
breaks 'our own code on the platform is asked about' $MANY \
  'and (kernel.person_answered(x.seq) or pg_catalog.upper(x.sku) = pg_catalog.upper(t.sku))) f' \
  'and kernel.person_answered(x.seq)) f'
breaks 'a code of ours is a SKU of a platform'\''s in an order' $MANY \
  'k.record_id = v.id and k.source like '\''%.made'\'')' \
  'k.record_id = v.id and k.source like '\''%.nowhere'\'')'
breaks 'a code of ours is a SKU of a platform'\''s on the shelf' $K \
  'k.source like '\''%.made'\'')))' \
  'k.source like '\''%.nowhere'\'')))'
breaks 'a size renamed is new goods' $R \
  '.find_map(|article| article.of["lost"].as_array())' \
  '.find_map(|article| article.of["nobody"].as_array())'
breaks 'two SKUs of the platform'\''s are asked about' $R \
  'article.is("lost_made") || article.text("sku").is_none()' \
  '!article.is("nobody")'
breaks 'nobody can say no to a size' $MANY \
  'where k.status <> '\''closed'\'' and coalesce(m ->> '\''renamed'\'', '\'''\'') <> '\''no'\''' \
  'where k.status <> '\''closed'\'''
breaks 'nobody can say no to a handle' $MANY \
  'not w.words_twice and coalesce(m ->> '\''renamed'\'', '\'''\'') <> '\''no'\''' \
  'not w.words_twice'
breaks 'each size of a changed handle is asked' $MANY \
  'case when w.gone and w.follows then w.by_words end' \
  'null'
breaks 'a small letter makes another size' $MANY \
  'pg_catalog.upper(x.external_id) = pg_catalog.upper(a.key)' \
  'x.external_id = a.key'
breaks 'a small letter makes another size on the shelf' $K \
  'pg_catalog.upper(x.external_id) = pg_catalog.upper(n.name)' \
  'x.external_id = n.name'
breaks 'a source typed differently is not said' $S \
  'where x.record_type = '\''variant'\'' and not exists' \
  'where false and not exists'
breaks 'a source that knows its articles is said to know none' $S \
  'where o.business_id = b.id' \
  'where false'
if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
