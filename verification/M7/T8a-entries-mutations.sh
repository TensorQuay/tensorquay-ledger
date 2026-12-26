#!/usr/bin/env bash
# The tests of M7's task 8a tested: each line below breaks, on purpose, a promise of the accountant's file (design
# m7-shared-services.md, "Task 8 in detail"; the case file's section 10, EXD-001 to EXD-004, EXD-010's limit and EXD-011's
# digest). A break of the CSV writer, the file's answer, the currencies or tql's saving is tested by those crates' own
# unit tests; a break of the gate's rows, the seam or ledgerd by the exports tests through the real service and tql.
# Every break must make at least one of them fail. The files are restored after each.
#
# Run from the root of the repository, with Docker and the development database up, and nothing unstaged in the files
# it changes:
#   CARGO_INCREMENTAL=0 verification/M7/T8a-entries-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
C=crates/ledger-services/src/exports/csv.rs
M=crates/ledger-services/src/exports/mod.rs
L=crates/ledger-services/src/lib.rs
X=crates/ledger-gate/src/exports.rs
F=crates/ledger-api/src/file.rs
Y=crates/ledger-control/src/currencies.rs
T=crates/tql/src/main.rs
S=crates/ledgerd/src/serve.rs
R=crates/ledger-gate/src/handlers/reads.rs
files="$C $M $L $X $F $Y $T $S $R"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_unit() {
  scripts/capped cargo test -p ledger-services -p ledger-api -p ledger-control --lib --no-fail-fast 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p tql --bin tql --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}
run_service() {
  if ! scripts/capped cargo test -q -p ledgerd --test exports --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  if ! scripts/capped cargo build -q -p tql >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledgerd --test exports --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}

missed=0; caught=0
breaks() { # description, file, the text as it is (one line), the text broken; run by $runner
  local what="$1" src="$2" from="$3" to="$4" out failed
  # ONLY=<words>: run only the breaks whose description holds them
  if [ -n "${ONLY-}" ] && [[ "$what" != *"$ONLY"* ]]; then return; fi
  if [ "$(grep -cF -- "$from" "$src")" != 1 ]; then echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return; fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  if git diff --quiet -- "$src"; then echo "NOT RUN  $what (the break changed nothing)"; missed=$((missed+1)); return; fi
  out="$(run_$runner)"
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

# --- the CSV writer and the formula guard (their unit tests: ledger-services, ledger-api) -----------------------------
runner=unit
breaks "the formula guard is off" $F \
  '    if looks_like_a_formula(text) {' \
  '    if false {'
breaks "a number is guarded as text is" $C \
  '        Cell::Number(text) => text.clone(),' \
  '        Cell::Number(text) => ledger_api::file::guarded(text).into_owned(),'
breaks "a value that starts with an apostrophe before a formula is not guarded again" $F \
  "    text.trim_start_matches('\\'').starts_with(FORMULA_STARTS)" \
  '    text.starts_with(FORMULA_STARTS)'
breaks "a line break is not quoted" $C \
  "    if text.contains([',', '\"', '\\r', '\\n']) {" \
  "    if text.contains([',', '\"']) {"
breaks "a quote inside a field is not doubled" $C \
  '        format!("\"{}\"", text.replace('"'"'"'"'"', "\"\""))' \
  '        format!("\"{}\"", text)'
breaks "a line ends with LF alone" $C \
  '    out.push_str("\r\n");' \
  '    out.push('"'"'\n'"'"');'
breaks "the import takes off any leading quote" $F \
  '        Some(rest) if looks_like_a_formula(rest) => rest,' \
  '        Some(rest) => rest,'

# --- the entries file and its tripwire (ledger-services' unit tests) ------------------------------------------------
breaks "a credit is written as a debit" $M \
  '        let (debit, credit) = if amount >= 0 {' \
  '        let (debit, credit) = if amount <= 0 {'
breaks "the tripwire sums the whole file, not each entry" $M \
  '        *sums.entry((entry, currency.clone())).or_default() += i128::from(amount);' \
  '        *sums.entry((0, currency.clone())).or_default() += i128::from(amount);'
breaks "the tripwire is off" $M \
  '    if let Some(((entry, currency), off)) = sums.iter().find(|(_, sum)| **sum != 0) {' \
  '    if let Some(((entry, currency), off)) = sums.iter().find(|(_, sum)| **sum != 0 && false) {'

# --- a currency's places (ledger-control's unit tests) ----------------------------------------------------------------
breaks "a currency the tables do not name has no places" $Y \
  '        .unwrap_or(2)' \
  '        .unwrap_or(0)'
breaks "BHD has two places" $Y \
  '    ("BHD", 3),' \
  '    ("BHD", 2),'
breaks "the fraction loses its leading zeros" $Y \
  '        "{}.{:0width$}",' \
  '        "{}.{:width$}",'

# --- the file's answer and tql's saving (ledger-api's and tql's unit tests) -----------------------------------------
breaks "the digest is not checked" $F \
  '        if hex_sha512(&bytes) != self.digest {' \
  '        if false {'
breaks "a digest of another algorithm is taken" $F \
  '        if self.hash_alg != FILE_HASH_ALG {' \
  '        if false {'
breaks "tql writes over a file that is there" $T \
  '        .create_new(true)' \
  '        .create(true).truncate(true)'

# --- the gate's rows, the seam, ledgerd (the exports tests) ---------------------------------------------------------
runner=service
breaks "pending entries are in the file" $X \
  "              where e.business_id = \$1::uuid and e.kind = 'money' and e.phase = 'posted' \\" \
  "              where e.business_id = \$1::uuid and e.kind = 'money' and e.phase <> 'void' \\"
breaks "quantity entries are in the file" $X \
  "              where e.business_id = \$1::uuid and e.kind = 'money' and e.phase = 'posted' \\" \
  "              where e.business_id = \$1::uuid and e.phase = 'posted' \\"
breaks "the date is UTC's day, not the business's" $X \
  '            "select (e.effective_at at time zone b.time_zone)::date::text, d.number, l.line_no, \' \
  "            \"select (e.effective_at at time zone 'UTC')::date::text, d.number, l.line_no, \\"
breaks "the last day is left out" $X \
  '                and ($3::date is null or (e.effective_at at time zone b.time_zone)::date <= $3::date) \' \
  '                and ($3::date is null or (e.effective_at at time zone b.time_zone)::date < $3::date) \'
breaks "the description is the account's name, not the reason" $X \
  '                    a.code, a.name, ev.reason, l.amount_minor, l.currency, u.code, p.code, ev.seq \' \
  '                    a.code, a.name, a.name, l.amount_minor, l.currency, u.code, p.code, ev.seq \'
breaks "more lines than the limit are cut, not refused" $X \
  '        if rows.len() > limit {' \
  '        if false {'
breaks "the limit is read one row short" $X \
  '        .bind(i64::try_from(limit).unwrap_or(i64::MAX).saturating_add(1))' \
  '        .bind(i64::try_from(limit).unwrap_or(i64::MAX))'
breaks "the account narrows nothing" $X \
  '                and ($4::text is null or upper(a.code) = upper($4) or ($8 and exists ( \' \
  '                and (true or ($8 and exists ( \'
breaks "the file narrowed to an account keeps the account's lines alone" $R \
  '                gate.entry_rows(&mut tx, inputs, true).await' \
  '                gate.entry_rows(&mut tx, inputs, false).await'
breaks "the list narrowed to an account keeps whole entries" $R \
  '                gate.entry_rows(&mut tx, inputs, false).await' \
  '                gate.entry_rows(&mut tx, inputs, true).await'
breaks "the unit narrows nothing" $X \
  '                and ($5::text is null or upper(u.code) = upper($5)) \' \
  '                and ($5::text is null or true) \'
breaks "the document narrows nothing" $X \
  '                and ($6::text is null or d.number = $6) \' \
  '                and ($6::text is null or true) \'
breaks "a code that names nothing gives an empty list" $X \
  '            if found.is_none() {' \
  '            if found.is_some() && false {'
breaks "the seam does not make the file" $L \
  '        "export.entries" => exports::entries(gate, principal, inputs).await,' \
  '        "export.entries.not" => exports::entries(gate, principal, inputs).await,'
breaks "ledgerd's HTTP reads go past the seam" $S \
  '    let done = answer(ledger_services::read_as(&service.gate, &principal, &name, &inputs).await);' \
  '    let done = answer(service.gate.read_as(&principal, &name, &inputs).await);'
breaks "LEDGER_EXPORT_MAX_ROWS is not given to the gate" $S \
  '            let gate = gate.with_export_max_rows(export_rows);' \
  '            let gate = gate.with_export_max_rows(ledger_gate::DEFAULT_EXPORT_MAX_ROWS);'
breaks "any LEDGER_EXPORT_MAX_ROWS is taken" $S \
  '        .filter(|rows| (1..=1_000_000).contains(rows))' \
  '        .filter(|_| true)'

echo
echo "$caught caught, $missed missed or not run"
[ "$missed" = 0 ] && exit 1 || exit 2
