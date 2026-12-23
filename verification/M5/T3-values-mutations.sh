#!/usr/bin/env bash
# The tests of M5's task 3, tested: each line below breaks, on purpose, the types, the exact numbers or evaluation:
# rounding, overflow, scales, steps, currencies, unknown facts, text, dates, lines, lookups, division, the guard and
# the words. Then the tests of the crate are run. Every break must make at least one of them fail. The files are
# restored after each.
#
# Run from the root of the repository, with nothing unstaged in the files it changes:
#   verification/M5/T3-values-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
D=crates/ledger-expr/src/decimal.rs
A=crates/ledger-expr/src/date.rs
C=crates/ledger-expr/src/check.rs
E=crates/ledger-expr/src/eval.rs
S=crates/ledger-expr/tests/steps.rs
files="$D $A $C $E $S"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q --tests -p ledger-expr >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-expr --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}

missed=0; caught=0
breaks() { # description, file, the text as it is, the text broken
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

breaks "division rounds half up, not half to even" $D \
  'Ordering::Equal => quotient.low & 1 == 1,' 'Ordering::Equal => true,'
breaks "a product past 18 places is cut, not rounded" $D \
  'product.divide_rounded(ten_to(scale - MAX_SCALE)),' 'product.divide(ten_to(scale - MAX_SCALE)).0,'
# each break's text is on one line, as check-break-anchors reads it; rustfmt split the addition's line (see the report)
breaks "an addition wraps" $D \
  '.checked_add(b.units)' '.checked_add(b.units).or(Some(a.units.wrapping_add(b.units)))'
breaks "a product wraps" $D \
  'let magnitude = product.fits().ok_or(NumberError::OutOfRange)?;' 'let magnitude = product.low & MAX_UNITS;'
breaks "scales are compared without being brought together" $D \
  'let by_size = self.wide_at(scale).cmp(&other.wide_at(scale));' 'let by_size = { let _ = scale; self.magnitude().cmp(&other.magnitude()) };'
breaks "division by zero gives zero" $D \
  'return Err(NumberError::DivisionByZero);' 'return Ok(Decimal::zero(MAX_SCALE));'
breaks "years are counted in blocks of 365 days" $A \
  'to_year - from_year - i64::from(short)' '{ let _ = (to_year, from_year, short); self.days_until(other) / 365 }'
breaks "two currencies meet in +" $C \
  '(Type::Money(x), Type::Money(y)) if x == y => a.ty.clone(),' '(Type::Money(_), Type::Money(_)) => a.ty.clone(),'
breaks "a number written beside money is not held to its places" $C \
  'if scale > currency.places {' 'if false {'
breaks "an unknown fact is allowed when saved" $C \
  'fault(node, format!("`{name}` is not a fact here; {facts}"))' '{ let _ = facts; Ok(typed(TOp::Fact(name.to_string()), Type::Number, node)) }'
breaks "the words leave out the currency" $C \
  'format!("{} {amount}", currency.code),' 'format!("{amount}"),'
breaks "a step is not counted for a visited line" $E \
  'let inner = Scope {' 'self.steps -= 1; let inner = Scope {'
breaks "text is in a list whatever its case" $E \
  '(Value::Text(x), Value::Text(y)) => x == y,' '(Value::Text(x), Value::Text(y)) => x.eq_ignore_ascii_case(y),'
breaks "the smallest over no lines is 0" $E \
  'Fold::Min | Fold::Max => best.ok_or_else(|| {' 'Fold::Min | Fold::Max => best.or(Some(Value::Number(Decimal::zero(0)))).ok_or_else(|| {'
breaks "a lookup with no row gives the first row" $E \
  '.unwrap_or_default();' '.unwrap_or_default(); let matching: Vec<&Row> = if matching.is_empty() { self.rows.get(table).map(|rows| rows.iter().take(1).collect()).unwrap_or_default() } else { matching };'
breaks "&& runs its right side when the left decides" $E \
  'let value = self.boolean(left, scope)? && self.boolean(right, scope)?;' 'let (a, b) = (self.boolean(left, scope)?, self.boolean(right, scope)?); let value = a && b;'
breaks "a fact of the wrong type is taken" $E \
  'Some(value) if !conforms(value, ty) => {' 'Some(value) if false && !conforms(value, ty) => {'
breaks "the purity guard is blind to HashMap" $S \
  'if line.contains(name) {' 'if line.contains(name) && name != "HashMap" {'

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
