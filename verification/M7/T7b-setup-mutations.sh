#!/usr/bin/env bash
# The tests of M7's task 7b, part 2, tested: each line below breaks, on purpose, a promise of the guided set-up's three
# reads (SET-022), `tql setup` (SET-012 to SET-017, SET-023), who may set up (SET-018), or the gate's read of the
# accounts an opening row names (SET-019, reached end to end by SET-013). Then the set-up's pure tests,
# the gate's reads test, and the set-up and skill tests through `tql` and the running service are run.
# Every break must make at least one of them fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M7/T7b-setup-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
S=crates/ledger-control/src/setup.rs
R=crates/ledger-gate/src/setup.rs
H=crates/ledger-gate/src/handlers/reads.rs
T=crates/tql/src/main.rs
I=crates/ledger-gate/src/imports.rs
files="$S $R $H $T $I"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1); the service's tests run the
# programs as built, so they are built first
run_tests() {
  if ! scripts/capped cargo build -q -p ledgerd -p tql >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  if ! scripts/capped cargo test -q -p ledger-control --lib --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-services --test setup_answers --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-gate --test setup_reads --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test agent_skill --test setup --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-control --lib --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledger-services --test setup_answers --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledger-gate --test setup_reads --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledgerd --test setup --test agent_skill --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}

missed=0; caught=0
breaks() { # description, file, the text as it is (one line), the text broken
  local what="$1" src="$2" from="$3" to="$4" out failed
  # ONLY=<pattern>: run only the breaks whose description matches it
  if [ -n "${ONLY-}" ] && ! printf '%s\n' "$what" | grep -qE -- "$ONLY"; then return; fi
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

# one line answers one question (SET-022)
breaks "a line answers another question" $S \
  "    let Some(asked) = QUESTIONS.iter().find(|asked| asked.code == question) else {" "    let Some(asked) = QUESTIONS.iter().find(|asked| asked.code != question) else {"
breaks "an empty line does not take the default" $S \
  "        (\"\", Given::Text(words)) => words.to_string()," "        (\"\", Given::Text(_)) => String::new(),"
breaks "the first day's empty line is not tomorrow" $S \
  "        (\"\", Given::Tomorrow) => tomorrow.to_string()," "        (\"\", Given::Tomorrow) => String::new(),"
breaks "codes are split on commas only" $S \
  "        line.split(|c: char| c == ',' || c.is_whitespace())" "        line.split(',')"
breaks "a place's name is its code" $S \
  "                    entry.insert(\"name\".into(), Value::String(name.trim().to_string()));" "                    entry.insert(\"name\".into(), Value::String(code.to_string()));"
breaks "one amount is never the one place's" $S \
  "                    [amount] if money.len() == 1 => (money[0].clone(), amount)," "                    [amount] if false => (money[0].clone(), amount),"
breaks "the amounts are put in [setup]" $S \
  "    if matches!(asked.shape, Shape::Places | Shape::Amounts) {" "    if matches!(asked.shape, Shape::Places) {"
breaks "a line's own faults are not told" $S \
  "            .filter(|fault| fault.section == question)" "            .filter(|_| false)"
breaks "the questions not answered yet are judged" $S \
  "        if !own.is_empty() {" "        if !own.is_empty() || true {"

# what whole answers come to (SET-022)
breaks "the plan has no openings" $S \
  "        openings: openings_of(&answers, offset)," "        openings: Vec::new(),"
breaks "the openings take effect on the first day itself" $S \
  "    format!(\"{}T00:00:00{offset}\", day_before(&answers.first_day))" "    format!(\"{}T00:00:00{offset}\", answers.first_day)"
breaks "whoever sells is granted everywhere" $S \
  "            (format!(\"{} at {place}\", role.who), place)" "            (format!(\"{} at {place}\", role.who), \"ROOT\")"

# the three reads (SET-022) and who may (SET-018)
breaks "the first day's default is today" $R \
  "                    Given::Tomorrow => json!(clock.tomorrow)," "                    Given::Tomorrow => json!(clock.today),"
breaks "tomorrow is the day after" $R \
  "                    (((pg_catalog.now() at time zone b.time_zone)::date) + 1)::text, \\" "                    (((pg_catalog.now() at time zone b.time_zone)::date) + 2)::text, \\"
breaks "the plan is at UTC, not the business's offset" $R \
  "plan_in(whole, &clock.name, &clock.utc_offset, &found)" "plan_in(whole, &clock.name, \"+00:00\", &found)"
breaks "a line is read as its question" $R \
  "        let question = text(inputs, \"question\");" "        let question = text(inputs, \"line\");"
breaks "the answers so far are dropped" $R \
  "            text(inputs, \"answers\")," "            \"\","
breaks "an opening has no key" $R \
  "            .map(|opening| json!({\"key\": opening.key, \"command\": \"journal.post\", \"inputs\": opening.inputs}))" "            .map(|opening| json!({\"key\": null, \"command\": \"journal.post\", \"inputs\": opening.inputs}))"
breaks "a fault is a refusal, not a bad input" $R \
  "    ErrorBody::new(ErrorCode::Invalid, words.join(\"; \"))" "    ErrorBody::new(ErrorCode::Refused, words.join(\"; \"))"
breaks "staff may set up" $H \
  "const SETUP_GROUP: &str = \"configuration\";" "const SETUP_GROUP: &str = \"master-data-read\";"

# the opening stock through the service (SET-019 end to end, in SET-013): the gate reads the business's accounts
breaks "an opening row is checked against no account" $I \
  "        \"select a.code, a.kind, a.currency from kernel.account a where a.business_id = \$1::uuid\"," "        \"select a.code, a.kind, a.currency from kernel.account a where false and a.business_id = \$1::uuid\","

# tql setup (SET-012 to SET-017, SET-023)
breaks "the set-up's reads are not reached by their words" $T \
  "        && arguments.get(1).is_none_or(|word| word.starts_with(\"--\"))" "        && true"
breaks "without a terminal, the questions are asked anyway" $T \
  "    if on_terminal && !std::io::stdin().is_terminal() {" "    if false {"
breaks "--ask writes over a file" $T \
  "            if std::path::Path::new(&path).exists() {" "            if false {"
breaks "the answers asked are not written" $T \
  "            std::fs::write(&path, &text).map_err(|problem| {" "            std::fs::write(\"/dev/null\", &text).map_err(|problem| {"
breaks "a dry run applies" $T \
  "    if dry_run || on_terminal {" "    if on_terminal {"
breaks "a dry run asks instead of answering" $T \
  "        if dry_run {" "        if false {"
breaks "the profile's key differs each run" $T \
  "                .map_or_else(|| format!(\"setup:{short}:profile\"), str::to_string)," "                .map(|key| format!(\"{key}:{}\", std::process::id())).unwrap_or_else(|| short.to_string()),"
breaks "an opening is posted as a dry run" $T \
  "            command_with(&session, url, \"journal.post\", inputs, Some(key.clone()))?;" "            command_with(&session, url, \"journal.post\", inputs, None)?;"
breaks "an opening is named by the account it comes from" $T \
  "            serde_json::json!({\"account\": opening[\"inputs\"][\"lines\"][1][\"account\"], \"key\": key," "            serde_json::json!({\"account\": opening[\"inputs\"][\"lines\"][0][\"account\"], \"key\": key,"
breaks "an opening replayed is not said" $T \
  "            .and_then(|reply| reply[\"replayed\"].as_bool())" "            .and_then(|_| Some(false))"
breaks "the default is not shown in brackets" $T \
  "                .map(|words| format!(\" [{words}]\"))" "                .map(|words| format!(\" {words}\"))"
breaks "the answers so far are not sent" $T \
  "                    (\"answers\", &answers)," "                    (\"answers\", \"\"),"
breaks "the answers kept are the answer alone" $T \
  "                answers = result_of(&answered)[\"answers\"]" "                answers = result_of(&answered)[\"answer\"]"
breaks "a refused answer stops the set-up" $T \
  "            if exit != ErrorCode::Invalid.exit_code() {" "            if exit != 99 {"

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
