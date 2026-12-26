#!/usr/bin/env bash
# The tests of M7's task 6a, tested: each line below breaks, on purpose, a promise of an import's upload (IMP-001,
# IMP-012, IMP-011 as far as the rows). Then tql's own tests (the reader, and the upload against a service of the
# tests' own), the gate's imports, and the uploads through ledgerd and tql are run. Every break must make at least one
# of them fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M7/T6a-import-upload-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
C=crates/tql/src/csv.rs
Q=crates/tql/src/main.rs
K=migrations/0047_import_upload.sql
H=crates/ledger-gate/src/handlers/imports.rs
G=crates/ledger-gate/src/imports.rs
L=crates/ledger-gate/src/lib.rs
files="$C $Q $K $H $G $L"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p ledgerd -p tql >/dev/null 2>&1 || \
     ! scripts/capped cargo test -q -p ledger-gate --test imports --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test imports --test tql_service --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p tql --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p tql --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledger-gate --test imports --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledgerd --test imports --test tql_service --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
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

breaks "a byte-order mark becomes part of the first header" $C \
  "    let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);" "    let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbe]).unwrap_or(bytes);"
breaks "a UTF-16 file is not told apart" $C \
  "    if bytes.starts_with(&[0xff, 0xfe]) || bytes.starts_with(&[0xfe, 0xff]) {" "    if false {"
breaks "the separator is always a comma" $C \
  "                Some(at) => counts[at] += 1," "                Some(at) => counts[at] += 0,"
breaks "a separator inside a quoted header is counted" $C \
  "            _ if quoted => {}" "            _ if quoted && false => {}"
breaks "a quote written twice ends the value" $C \
  "                '\"' if chars.peek() == Some(&'\"') => {" "                '\"' if false => {"
breaks "a line break inside a value becomes a space" $C \
  "                    cell.push('\\n');" "                    cell.push(' ');"
breaks "a quote inside a value opens a quoted value" $C \
  "            '\"' if cell.trim().is_empty() => {" "            '\"' if true => {"
breaks "values are not trimmed" $C \
  "        let value = cell.trim().to_string();" "        let value = cell.to_string();"
breaks "a blank row is a row" $C \
  "        .filter(|(_, cells)| cells.iter().any(|cell| !cell.is_empty()));" "        .filter(|(_, cells)| !cells.is_empty());"
breaks "separators after the last header are columns" $C \
  "    while headers.last().is_some_and(String::is_empty) {" "    while false {"
breaks "a long row is cut, not refused" $C \
  "        if cells.len() > headers.len() {" "        if false {"
breaks "a short row is not filled" $C \
  "        cells.resize(headers.len(), String::new());" "        cells.resize(cells.len(), String::new());"
breaks "a file of any width is read" $C \
  "    if headers.len() > MAX_COLUMNS {" "    if false {"
breaks "a file of any length is read" $C \
  "        if rows.len() == MAX_ROWS {" "        if false {"
breaks "a quote never closed is read to the file's end" $C \
  "    if let Some(opened) = opened {" "    if let Some(opened) = opened.filter(|_| false) {"
breaks "a header alone is a file" $C \
  "    if rows.is_empty() {" "    if false {"
breaks "the file's folders are sent with its name" $Q \
  "        .map(|name| name.to_string_lossy().into_owned())" "        .map(|_| path.clone())"
breaks "the digest is not of the file's bytes" $Q \
  "        sha2::Sha512::digest(&bytes)" "        sha2::Sha512::digest(file_name.as_bytes())"
breaks "a part is as large as the file" $Q \
  "        if weight + bytes > PART_BYTES {" "        if false {"
breaks "the parts of an upload share one key" $Q \
  "            .header(IDEMPOTENCY_HEADER, format!(\"{key}:{}\", index + 1).as_str());" "            .header(IDEMPOTENCY_HEADER, format!(\"{key}:{}\", 1).as_str());"
breaks "an upload goes without the credential" $Q \
  "            Some(credential) => post.header(\"Authorization\", credential.as_str())," "            Some(_) => post,"
breaks "a part after the first does not name its batch" $Q \
  "            Some(batch) => serde_json::json!({\"batch\": batch, \"rows\": rows})," "            Some(batch) => serde_json::json!({\"rows\": rows, \"kind\": batch}),"
breaks "an upload in a file of commands is run" $Q \
  "    if is_import_upload(words) {" "    if false {"
breaks "the command's own --row is taken for a file's upload" $Q \
  "    \"--row\"," "    \"--no-row\","
breaks "a list of texts is sent as one text" $Q \
  "            text.split('|')" "            text.split('\\u{0}')"
breaks "a service without import.upload is sent the file" $Q \
  "    if session.registry.command(\"import.upload\").is_none() {" "    if false {"
breaks "a batch is uploaded with its first part" $K \
  "  if rows_held = batch.total_rows then" "  if true then"
breaks "a batch is never uploaded" $K \
  "  if rows_held = batch.total_rows then" "  if false then"
breaks "a row the batch holds is taken again" $K \
  "    perform kernel.invalid(pg_catalog.format('row %s is already in the batch %s', n, code));" "    null;"
breaks "a row beyond the file's rows is kept" $K \
  "   where x.n < 1 or x.n > batch.total_rows or x.width <> columns" "   where x.n < 1 or x.width <> columns"
breaks "a row of another width is kept" $K \
  "   where x.n < 1 or x.n > batch.total_rows or x.width <> columns" "   where x.n < 1 or x.n > batch.total_rows"
breaks "row 0 is kept" $K \
  "   where x.n < 1 or x.n > batch.total_rows or x.width <> columns" "   where x.n > batch.total_rows or x.width <> columns"
breaks "a row twice in one part is not seen" $K \
  "   group by 1 having pg_catalog.count(*) > 1 order by 1 limit 1;" "   group by 1 having pg_catalog.count(*) > 2 order by 1 limit 1;"
breaks "another person adds to a batch" $K \
  "    if batch.uploaded_by is distinct from actor then" "    if false then"
breaks "a part is taken after the batch is uploaded" $K \
  "    if batch.state <> 'uploading' then" "    if false then"
breaks "the first batch is not IMP-000001" $K \
  "    select coalesce(pg_catalog.max(pg_catalog.substr(i.code, 5)::bigint), 0) + 1 into n" "    select coalesce(pg_catalog.max(pg_catalog.substr(i.code, 5)::bigint), 0) + 2 into n"
breaks "a header row with no name is taken" $K \
  "       or not exists (select 1 from pg_catalog.jsonb_array_elements_text(r -> 'headers') h where pg_catalog.btrim(h) <> '') then" "       or false then"
breaks "the event of an upload keeps its cells" $H \
  "    .keeping(kept_of_upload)" "    .keeping(|inputs, _| inputs.clone())"
breaks "the event of an upload keeps its header row" $H \
  "        kept.insert(\"columns\".into(), json!(headers.len()));" "        kept.insert(\"columns\".into(), json!(headers));"
breaks "the event does not say which rows the part carried" $H \
  "        \"rows\".into()," "        \"rows_carried\".into(),"
breaks "a file's folders are taken with its name" $H \
  "        if name.contains(['/', '\\\\']) || name.chars().count() > 255 {" "        if false {"
breaks "a value of any length is taken" $H \
  "        (length > MAX_CELL).then(|| {" "        (length > usize::MAX - 1).then(|| {"
breaks "a value that is not text is sent to the database" $H \
  "        if cell.contains('\\0') {" "        if false {"
breaks "more than 200 columns are taken" $H \
  "        if headers.len() > MAX_COLUMNS {" "        if false {"
breaks "a file of any number of rows is taken" $H \
  "        if !(1..=MAX_ROWS).contains(&total) {" "        if false {"
breaks "a further part says the kind again" $H \
  "        if let Some(extra) = OF_THE_FIRST_PART.iter().find(|name| given(name)) {" "        if let Some(extra) = OF_THE_FIRST_PART.iter().find(|_| false) {"
breaks "a first part need not say its file" $H \
  "        if let Some(missing) = OF_THE_FIRST_PART.iter().find(|name| !given(name)) {" "        if let Some(missing) = OF_THE_FIRST_PART.iter().find(|_| false) {"
breaks "uploading is anyone's" $H \
  "const GROUP: &str = \"master-data\";" "const GROUP: &str = \"self\";"
breaks "the list shows the oldest batch first" $G \
  "                    order by substr(b.code, 5)::bigint desc), '[]'::jsonb) \\" "                    order by substr(b.code, 5)::bigint), '[]'::jsonb) \\"
breaks "the list counts every batch's rows as each batch's" $G \
  "                                     where r.business_id = b.business_id and r.batch_code = b.code), \\" "                                     where r.business_id = b.business_id), \\"
breaks "a list of texts may hold what is not text" $L \
  "                .is_some_and(|list| !list.is_empty() && list.iter().all(Value::is_string))," "                .is_some_and(|list| !list.is_empty()),"

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
