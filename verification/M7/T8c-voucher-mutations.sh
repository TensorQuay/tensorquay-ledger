#!/usr/bin/env bash
# The tests of M7's task 8c tested: each line below breaks, on purpose, a promise of the licence check, the PDF, the
# voucher, document.get's additions, document.render or the install's fonts folder (design m7-shared-services.md,
# "Task 8c: what reading the code settled"; EXD-006, EXD-007, EXD-012, BLD-017). A break of the licence check is tested
# by the tools' tests; of the PDF and the voucher by ledger-services' unit tests; of document.get by the gate's
# documents tests; of the seam and tql by the vouchers tests through the real service; of the install by the install's
# tests. Every break must make at least one of them fail. The files are restored after each.
#
# Run from the root of the repository, with Docker and the development database up, and nothing unstaged in the files
# it changes:
#   CARGO_INCREMENTAL=0 verification/M7/T8c-voucher-mutations.sh
# or only the breaks whose description matches a pattern: ONLY="^the fonts" verification/M7/T8c-voucher-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
C=scripts/check-licences
P=crates/ledger-services/src/exports/pdf.rs
V=crates/ledger-services/src/exports/voucher.rs
Y=crates/ledger-services/src/exports/layout.rs
G=crates/ledger-gate/src/lib.rs
L=crates/ledger-services/src/lib.rs
T=crates/tql/src/main.rs
I=scripts/install
files="$C $P $V $Y $G $L $T $I"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tools() { scripts/tests/tools_test.sh 2>&1 | sed -nE 's/^FAIL +(BLD-017.*)$/FAIL \1/p'; }
run_unit() {
  if ! scripts/capped cargo test -q -p ledger-services --lib --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-services --lib --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}
run_gate() {
  if ! scripts/capped cargo test -q -p ledger-gate --test documents --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-gate --test documents --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}
run_service() {
  if ! scripts/capped cargo test -q -p ledgerd --test vouchers --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  if ! scripts/capped cargo build -q -p tql >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledgerd --test vouchers --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}
run_install() {
  if ! scripts/capped cargo build --release --quiet -p ledgerd -p tql >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/tests/install_test.sh 2>&1 | sed -nE 's/^FAIL +(.*)$/FAIL \1/p' | cut -c1-160
}

missed=0; caught=0; matched=0
breaks() { # description, file, the text as it is (one line), the text broken; run by $runner
  local what="$1" src="$2" from="$3" to="$4" out failed
  # ONLY=<pattern>: run only the breaks whose description matches it
  if [ -n "${ONLY-}" ] && ! printf '%s\n' "$what" | grep -qE -- "$ONLY"; then return; fi
  matched=$((matched+1))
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

# --- the licence check (the tools' tests, BLD-017) --------------------------------------------------------------------
runner=tools
breaks "AND passes when one side is not accepted" $C \
  '            value = value and right' \
  '            value = value or right'
breaks "OR is taken as AND" $C \
  '            value = value or right' \
  '            value = value and right'
breaks "the root certificates' exception covers every package of its licence" $C \
  '    if name in EXCEPTIONS and EXCEPTIONS[name][0] == licence:' \
  '    if licence in [exception[0] for exception in EXCEPTIONS.values()]:'
breaks "a package with only a licence file passes" $C \
  '        return "no licence named; read its licence file"' \
  '        return None'
breaks "a graph that cannot be read passes" $C \
  '        sys.exit(1)' \
  '        sys.exit(0)'
breaks "only the first package not accepted is named" $C \
  "            named.append(f\"{package.get('name')} {package.get('version')}: {why}\")" \
  "            named.append(f\"{package.get('name')} {package.get('version')}: {why}\"); break"

# --- the PDF and the voucher (ledger-services' unit tests) ------------------------------------------------------------
runner=unit
breaks "the PDF's ID taken from the clock (two renders differ)" $P \
  '            .document_id(id.to_string()),' \
  '            .document_id(format!("{:?}", std::time::SystemTime::now())),'
breaks "the fonts tried in another order than the folder's" $P \
  '        Ok(Fonts { faces })' \
  '        faces.reverse(); Ok(Fonts { faces })'
breaks "a run drawn by a font that lacks one of its characters" $P \
  '            let Some(at) = self.faces.iter().position(|face| face.has(c)) else {' \
  '            let Some(at) = self.faces.iter().position(|_| true) else {'
breaks "a character no font has drawn, not refused" $P \
  '            let Some(at) = self.faces.iter().position(|face| face.has(c)) else {' \
  '            let Some(at) = self.faces.iter().position(|face| face.has(c)).or(Some(0)) else {'
breaks "a width that ignores the size" $P \
  '        advance * size / units' \
  '        advance / units'
breaks "the page drawn upside down (the height not counted from the top)" $P \
  'PAGE_HEIGHT - line.y' \
  'line.y'
breaks "a collection's face chosen by a part of a word" $P \
  '                .position(|name| name.split_whitespace().any(|word| word == prefer))' \
  '                .position(|name| name.contains(prefer))'
breaks "a voucher's number taken from elsewhere in the document" $V \
  '    let number = text(&document["number"]);' \
  '    let number = text(&document["unit"]);'
breaks "the totals not the lines' sum" $V \
  '                totals[at].1 += minor;' \
  '                totals[at].1 = minor;'
breaks "a debit set under Credit" $V \
  '                (shown(minor, &currency), String::new(), currency)' \
  '                (String::new(), shown(minor, &currency), currency)'
breaks "a party left off its line" $V \
  '        let detail = [text(&line["sku"]), text(&line["party"])]' \
  '        let detail = [text(&line["sku"]), text(&line["party_name"])]'
breaks "a key cut like a name" $Y \
  '        Fit::Smaller => line(x, cell_size, text.to_string()),' \
  '        Fit::Smaller => line(x, size, fit(fonts, text, size, room)?),'
breaks "a posted hold shows its hold's lines" $V \
  '    let phase = if lines.iter().any(|l| l["phase"] == "posted") {' \
  '    let phase = if lines.iter().any(|l| l["phase"] == "posted-never") {'
breaks "a continued page without the table's head" $V \
  '            placed_head = false;' \
  '            placed_head = true;'
breaks "the pages numbered wrong" $V \
  '            format!("{number} · page {} of {count}", i + 1),' \
  '            format!("{number} · page {} of {count}", i + 2),'
breaks "the day as the database writes it, not the business's" $V \
  '    page.push(line(m, y, size, format!("Day: {}", text(&document["day"]))));' \
  '    page.push(line(m, y, size, format!("Day: {}", text(&document["effective_at"]))));'
breaks "only the first reason" $V \
  '    for reason in document["reasons"].as_array().into_iter().flatten() {' \
  '    for reason in document["reasons"].as_array().into_iter().flatten().take(1) {'
breaks "a long reason cut inside a word" $Y \
  "            let at = current.trim_end().rfind(' ').filter(|at| *at > 0);" \
  "            let at: Option<usize> = None;"

# --- document.get's additions (the gate's documents tests) ------------------------------------------------------------
runner=gate
breaks "a line's account named by its code" $G \
  "'account', a.code, 'account_name', a.name," \
  "'account', a.code, 'account_name', a.code,"
breaks "the reasons in the wrong order" $G \
  "jsonb_agg(v.reason order by v.seq)" \
  "jsonb_agg(v.reason order by v.seq desc)"
breaks "the day in UTC, not the business's zone" $G \
  "(d.effective_at at time zone b.time_zone)::date::text" \
  "(d.effective_at at time zone 'UTC')::date::text"

# --- the seam and tql (the vouchers tests, through the real service) --------------------------------------------------
runner=service
breaks "document.render sent to the gate" $L \
  '        "document.render" => exports::document(gate, principal, inputs).await,' \
  '        "document.render.not" => exports::document(gate, principal, inputs).await,'
breaks "tql takes no number word" $T \
  '        && words[..2] == ["document", "render"]' \
  '        && words[..2] == ["document", "rendered"]'

# --- the install's fonts folder (the install's tests: each run builds and installs) -----------------------------------
runner=install
breaks "the fonts folder not given to the service" $I \
  '-v "$fonts:/fonts:ro"' \
  '-v "$fonts:/fonts-elsewhere:ro"'
breaks "the fonts copied again over what is there" $I \
  'if ! has_font; then' \
  'if true; then'

echo
[ "$matched" -gt 0 ] || { echo "no break matches ONLY=$ONLY" >&2; exit 64; }
echo "$caught caught, $missed missed or not run"
[ "$missed" = 0 ] && exit 1 || exit 2
