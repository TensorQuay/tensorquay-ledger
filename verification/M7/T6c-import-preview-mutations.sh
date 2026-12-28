#!/usr/bin/env bash
# The tests of M7's task 6c, tested: each line below breaks, on purpose, a promise of an import's preview (IMP-005).
# Then the pure part's tests, the gate's, tql's, and the preview through ledgerd and tql are run, with the test that
# every command is reached through tql (CLI-010).
# Every break must make at least one of them fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M7/T6c-import-preview-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
N=crates/ledger-control/src/imports.rs
G=crates/ledger-gate/src/imports.rs
H=crates/ledger-gate/src/handlers/imports.rs
K=migrations/0049_import_preview.sql
# control.import_page is replaced by M7's task 6d: its breaks are on the definition in force
A=migrations/0050_import_apply.sql
S=crates/ledger-services/src/imports.rs
V=crates/ledger-services/src/lib.rs
Q=crates/tql/src/main.rs
# these functions are replaced in 0080 (M8, erased means erased)
L0080=migrations/0080_erased_means_erased.sql
files="$N $G $H $K $A $S $V $Q $L0080"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p ledgerd -p tql >/dev/null 2>&1 || \
     ! scripts/capped cargo test -q -p ledger-control --lib --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-gate --test import_mapping --test import_preview --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test imports --test tql_service --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p tql --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-control --lib imports:: --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p tql --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledger-gate --test import_preview --test import_mapping --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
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

# the pure part: a row's key, and what a row is
breaks "the key of a row is the same for every mapping" $N \
  "        short(mapping_digest)" "        short(file_digest)"
breaks "the key of a row keeps the whole digest" $N \
  "    let short = |digest: &str| digest.chars().take(32).collect::<String>();" "    let short = |digest: &str| digest.chars().take(128).collect::<String>();"
breaks "an item's row is known by its code" $N \
  "        key_target: Some(\"sku\")," "        key_target: Some(\"code\"),"
breaks "an items mapping may say update" $N \
  "    if mapping.on_duplicate == \"update\" && kind.update.is_none() {" "    if false {"
breaks "a variant's own fields are not within its list" $N \
  "                        within: Some(spec.name.clone())," "                        within: None,"
breaks "an attribute is not within the variant" $N \
  "        within: Some(\"variants\".into())," "        within: None,"
breaks "a row done already is run again" $N \
  "        if situation.done {" "        if false {"
breaks "a duplicate of an earlier row is run" $N \
  "        if let Some(first) = situation.first_row {" "        if let Some(first) = situation.first_row.filter(|_| false) {"
breaks "a duplicate of the record is never updated" $N \
  "                Some(command) if self.mapping.on_duplicate == \"update\" => {" "                Some(command) if false => {"
breaks "a duplicate of the record is added again" $N \
  "                _ => RowPlan::DuplicateOfRecord(held.clone())," "                _ => self.add(cells),"
breaks "an empty cell gives an input" $N \
  "            .filter(|one| taken(&one.target) && !one.empty())" "            .filter(|one| taken(&one.target))"
breaks "a value is sent as the text it was" $N \
  "                let value = value_of(&one.target, &one.text).unwrap_or_else(|_| json!(one.text));" "                let value = json!(one.text);"
breaks "a required cell may be empty" $N \
  "                if required(&one.target) {" "                if false {"
breaks "a value its field does not take is let through" $N \
  "            } else if !(self.fits)(&one.target, &one.text) {" "            } else if false {"
breaks "a fault names the next column's header" $N \
  "        column.and_then(|column| self.headers.get(column - 1).cloned())" "        column.and_then(|column| self.headers.get(column).cloned())"
breaks "an update takes kind and roles" $N \
  "        let taken = |target: &Target| target.field != key && self.update.contains(&target.field);" "        let taken = |target: &Target| target.field != key;"
breaks "an update names the record as the file has it" $N \
  "        inputs.insert(key.into(), json!(held));" "        inputs.insert(key.into(), json!(held.to_uppercase()));"
breaks "an update requires what an add requires" $N \
  "        if let Some(fault) = self.fault(&given, &taken, &|_| false) {" "        if let Some(fault) = self.fault(&given, &taken, &|target| target.required) {"
breaks "a variant of a held item names it as the file has it" $N \
  "            inputs.insert(\"item\".into(), json!(item));" "            inputs.insert(\"item\".into(), json!(item.to_lowercase()));"
breaks "a variant of an earlier row's item is checked as variant.add" $N \
  "            check_as: Some((\"item.add\".into(), item))," "            check_as: None,"
breaks "a variant does not say which row adds its item" $N \
  "            item_of_row: Some(*row)," "            item_of_row: None,"
breaks "a variant names its item as its own row has it" $N \
  "        inputs.insert(\"item\".into(), code);" "        inputs.insert(\"item\".into(), json!(cells[0]));"
breaks "the fault of the row that adds the item is not looked at" $N \
  "        let RowPlan::Command(adds) = self.add_item(item_cells) else {" "        let RowPlan::Command(adds) = self.add_item(cells) else {"
breaks "a variant's row is judged by the item's cells too" $N \
  "        let of_variant = |target: &Target| target.within.is_some();" "        let of_variant = |_: &Target| true;"
breaks "an item is added without its row's variant" $N \
  "        inputs.insert(\"variants\".into(), json!([Self::variant(&given)]));" "        inputs.insert(\"variants\".into(), json!([]));"
breaks "the item takes the variant's values as its own" $N \
  "        let mut inputs = Self::inputs(&given, &|target| target.within.is_none());" "        let mut inputs = Self::inputs(&given, &|_| true);"
breaks "a variant's attributes are left out" $N \
  "        if !attributes.is_empty() {" "        if false {"
breaks "an attribute is a field of the variant by its full name" $N \
  "            target.within.is_some() && !target.field.starts_with(\"attribute.\")" "            target.within.is_some()"

# the gate: the plan of a page
breaks "the inputs of a plan are not checked" $G \
  "            crate::validate(&handler.info().inputs, inputs, \"\").map_err(invalid)?;" "            crate::validate(&handler.info().inputs, inputs, \"\").ok();"
breaks "a page may begin before the first row" $G \
  "    if after < 0 {" "    if false {"
breaks "a page may be of any size" $G \
  "    if !(1..=1000).contains(&limit) {" "    if false {"
breaks "a plan is anyone's" $G \
  "        self.authorize(principal, step, inputs).await?;" "        self.authorize(principal, step, inputs).await.ok();"
breaks "a batch with no mapping is planned" $G \
  "            \"uploading\" | \"uploaded\" => {" "            \"uploading\" => {"
breaks "an applied or cancelled batch is planned" $G \
  "            \"import.preview\" => &[\"mapped\", \"previewed\"]," "            \"import.preview\" => &[\"mapped\", \"previewed\", \"applied\", \"cancelled\"],"
breaks "a page after the last row is a page of nothing" $G \
  "        if after >= total {" "        if after > total {"
breaks "a plan is made with a mapping the caller did not see" $G \
  "            && seen != mapping_digest" "            && seen == \"never\""
breaks "the keys of the rows are of no mapping" $G \
  "        .map(|row| key_of(page.kind, page.file_digest, page.mapping_digest, row))" "        .map(|row| key_of(page.kind, page.file_digest, \"\", row))"
breaks "a row is known by its name" $G \
  "        kind.key_target.unwrap_or(\"code\")," "        \"name\","
breaks "an items file's item code is not looked for" $G \
  "        asked.extend(place(mapping, \"code\", \"item_column\", \"item_fixed\"));" "        asked.extend(Map::new());"
breaks "a value set for every row is no place" $G \
  "    } else if let Some(value) = mapping.fixed.get(field) {" "    } else if let Some(value) = None::<&String> {"
breaks "an update takes nothing" $G \
  "            update: &update," "            update: &[],"
breaks "a row is never done" $G \
  "                done: one[\"done\"].as_bool().unwrap_or(false)," "                done: false,"
breaks "a row is never a duplicate of an earlier one" $G \
  "                first_row: one[\"first_row\"].as_i64()," "                first_row: None,"
breaks "a key the business holds is not said" $G \
  "                record: one[\"record\"].as_str().map(str::to_string)," "                record: None,"
breaks "an item the business holds is not said" $G \
  "                item_held: one[\"item_held\"].as_str().map(str::to_string)," "                item_held: None,"
breaks "the reasons of a parties file are given to anyone" $G \
  "        let shown = !known.personal || row.get::<bool, _>(7);" "        let shown = true;"
breaks "a plan that gives personal reasons is not logged" $G \
  "        if known.personal && shown {" "        if false {"
breaks "a page begins at its after" $G \
  "            from: after + 1," "            from: after,"
breaks "a page never says more" $G \
  "            more: through < total," "            more: false,"

# the command that marks the batch
breaks "the page's form is not checked before the batch" $H \
  "    .checked(|request| crate::imports::page_of(&request.inputs).map(|_| ()))" "    .checked(|_| Ok(()))"
breaks "the preview's event keeps which rows were asked" $H \
  "        json!({\"batch\": inputs[\"batch\"], \"mapping_digest\": result[\"mapping_digest\"]," "        json!({\"batch\": inputs[\"batch\"], \"after\": inputs[\"after\"], \"mapping_digest\": result[\"mapping_digest\"],"

# the database: the page, and the mark
breaks "a key is compared with its case" $L0080 \
  "                else pg_catalog.upper(nullif(pg_catalog.btrim(coalesce(case when key_column is null then key_fixed" "                else (nullif(pg_catalog.btrim(coalesce(case when key_column is null then key_fixed"
breaks "a row is a duplicate of itself" $L0080 \
  "           'first_row', case when h.k is not null and h.first_of_key < h.row_no then h.first_of_key end," "           'first_row', case when h.k is not null and h.first_of_key <= h.row_no then h.first_of_key end,"
breaks "a party the business holds is not found" $L0080 \
  "                  then (select p.code from kernel.party p where p.business_id = b and pg_catalog.upper(p.code) = f.k)" "                  then (select p.code from kernel.party p where p.business_id = b and pg_catalog.upper(p.code) = f.k and false)"
breaks "a SKU the business holds is not found" $L0080 \
  "                         where v.business_id = b and pg_catalog.upper(v.sku) = f.k)" "                         where v.business_id = b and pg_catalog.upper(v.sku) = f.k and false)"
breaks "an items file's records are looked up on the page only" $L0080 \
  "           case when f.k is null or not (batch.kind = 'items' or (f.row_no > after and f.row_no <= after + lim))" "           case when f.k is null or not (false or (f.row_no > after and f.row_no <= after + lim))"
breaks "a duplicate row may add an item" $L0080 \
  "     where batch.kind = 'items' and h.i is not null and h.k is not null and h.first_of_key = h.row_no" "     where batch.kind = 'items' and h.i is not null and h.k is not null"
breaks "a row whose SKU is held may add an item" $L0080 \
  "       and h.record is null" "       and true"
breaks "the row that adds an item is its own variant" $L0080 \
  "           'item_row', case when a.item_row < h.row_no then a.item_row end," "           'item_row', case when a.item_row <= h.row_no then a.item_row end,"
breaks "the cells of the row that adds the item are the next row's" $L0080 \
  "                                     where y.business_id = b and y.batch_code = code and y.row_no = a.item_row) end)" "                                     where y.business_id = b and y.batch_code = code and y.row_no = a.item_row + 1) end)"
breaks "an item the business holds is not found" $L0080 \
  "                                    where it.business_id = b and pg_catalog.upper(it.code) = h.i) end," "                                    where it.business_id = b and pg_catalog.upper(it.code) = h.i and false) end,"
breaks "a row is done by the next row's key" $L0080 \
  "                        where ev.business_id = b and ev.idempotency_key = keys ->> (h.row_no - after - 1)) k on true" "                        where ev.business_id = b and ev.idempotency_key = keys ->> (h.row_no - after)) k on true"
breaks "a page holds every row after its first" $L0080 \
  "   where h.row_no > after and h.row_no <= after + lim;" "   where h.row_no > after;"
breaks "an applied or cancelled batch is marked" $K \
  "  if batch.state not in ('mapped', 'previewed') then" "  if batch.state not in ('mapped', 'previewed', 'applied', 'cancelled') then"
breaks "a batch with no mapping is not told to be mapped first" $K \
  "      case when batch.state in ('uploading', 'uploaded') then 'it has no mapping yet: map it first'" "      case when false then 'it has no mapping yet: map it first'"
breaks "a page after the last row marks the batch" $K \
  "  if after >= batch.total_rows then" "  if false then"
breaks "a page before the last row marks the batch" $K \
  "  if after + lim < batch.total_rows then" "  if false then"
breaks "a mapping that changed is marked all the same" $K \
  "  if seen is not null and seen is distinct from batch.mapping_digest then" "  if false then"
breaks "the batch is not called previewed" $K \
  "     set state = 'previewed'," "     set state = 'mapped',"
breaks "the batch does not keep the event of its preview" $K \
  "         previewed_event_id = ev" "         previewed_event_id = null"

# the service's step: the dry runs, the counts, the mark
breaks "ledgerd gives the preview straight to the gate" $V \
  "        \"import.preview\" => imports::preview(gate, principal, request, key, dry_run).await," "        \"import.preview.off\" => imports::preview(gate, principal, request, key, dry_run).await,"
breaks "a variant of an earlier row's item is run as it will be applied" $S \
  "            Some(check) => check.clone()," "            Some(_) => (command.command.clone(), command.inputs.clone()),"
breaks "a row's command is not run as a dry run" $S \
  "                let would = gate.run_as(principal, &checked, &step, None, true).await;" "                let would = gate.run_as(principal, &checked, &step, None, false).await;"
breaks "a refused row is called invalid" $S \
  "                        let mut one = json!({\"row\": row, \"outcome\": error.code.as_str()," "                        let mut one = json!({\"row\": row, \"outcome\": \"invalid\","
breaks "a refused row names the rule's layer" $S \
  "                            one[\"rule\"] = json!(rule.id);" "                            one[\"rule\"] = json!(rule.layer);"
breaks "a variant does not say the row of its item" $S \
  "                            one[\"item_of_row\"] = json!(of);" "                            one[\"item_of_row\"] = json!(0);"
breaks "each outcome is counted once" $S \
  "        counts.insert(name, json!(so_far + rows));" "        counts.insert(name, json!(1));"
breaks "the reasons of a parties file are given to anyone (service)" $S \
  "    if shown {" "    if true {"
breaks "a page before the last asks for the mark" $S \
  "    if plan.through == plan.total_rows && !dry_run {" "    if !dry_run {"
breaks "a dry run marks the batch" $S \
  "    if plan.through == plan.total_rows && !dry_run {" "    if plan.through == plan.total_rows {"
breaks "the mark is given another mapping" $S \
  "        inputs.insert(\"mapping_digest\".into(), json!(plan.mapping_digest));" "        inputs.insert(\"mapping_digest\".into(), json!(\"0\".repeat(128)));"
breaks "the answer says the state before the mark" $S \
  "        state = result[\"state\"].as_str().unwrap_or_default().to_string();" "        state = plan.state.clone();"
breaks "a replayed mark is not said" $S \
  "        replayed = marked.is_replayed();" "        replayed = false;"
breaks "a dry run answers as a commit" $S \
  "    Reply::preview(&correlation, answer)" "    Reply::result(&correlation, answer)"
breaks "the answer does not say its key" $S \
  "        reply = reply.with_key(key);" "        reply = reply.with_key(\"\");"

# tql import preview
breaks "tql's preview asks one page" $Q \
  "        if result[\"more\"] != Value::Bool(true) {" "        if true {"
breaks "tql asks the next page from the row before" $Q \
  "        after = through;" "        after = through - 1;"
breaks "tql's pages share one key" $Q \
  "            post.header(IDEMPOTENCY_HEADER, format!(\"{key}:{pages}\").as_str())" "            post.header(IDEMPOTENCY_HEADER, key.as_str())"
breaks "tql sends a dry run as a commit" $Q \
  "        post = if dry_run {" "        post = if false {"
breaks "tql does not see the mapping change" $Q \
  "            && first[\"mapping_digest\"] != result[\"mapping_digest\"]" "            && false"
breaks "tql keeps the last page's counts" $Q \
  "                Value::from(so_far + count.as_i64().unwrap_or(0))," "                Value::from(count.as_i64().unwrap_or(0)),"
breaks "tql lists every row" $Q \
  "                            || !matches!(row[\"outcome\"].as_str(), Some(o) if o == quiet || o == \"done\")" "                            || true"
breaks "a page asked with --after is tql's own words" $Q \
  "        .any(|word| OF_THE_PREVIEW_COMMAND.contains(&word.as_str())))" "        .any(|_| false))"
breaks "a service without the preview is asked all the same" $Q \
  "    if session.registry.command(command).is_none() {" "    if false {"
breaks "tql answers with the first page" $Q \
  "            break result;" "            break first.clone().unwrap_or_default();"
breaks "tql answers a service's refusal as its own" $Q \
  "                Reply::error(reply.correlation_id(), error).to_json()," "                Reply::error(&local_id(\"import\"), error).to_json(),"
breaks "tql's dry run answers as a commit" $Q \
  "        Reply::preview(&local_id(\"import\"), done)" "        Reply::result(&local_id(\"import\"), done)"

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
