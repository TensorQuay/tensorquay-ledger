#!/usr/bin/env bash
# The tests of M2's second task, tested: each line below breaks items, variants or outside ids (the migration or the gate) in one
# way, on purpose, and the tests of the gate and of the service are run. Every break must make at least one
# test fail. The file is restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   . .dev/local.env && scripts/dev-db up && verification/M2/T2-items-mutations.sh
# or only the breaks whose description matches a pattern (grep -E), the others said to be NOT ASKED:
#   ONLY="..." verification/M2/T2-items-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
# 30 November 2026 (scripts/check-break-anchors, case BLD-012): the breaks whose text later work had changed point at
# the same faults in the code as it is now.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
files="migrations/0092_external_id_again.sql migrations/0072_lands_first.sql migrations/0005_items.sql crates/ledger-gate/src/lib.rs migrations/0034_versions_carried.sql"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# The migrations are built into the kernel crate: touch it so that a broken migration is really the one tested.
run_tests() {
  touch crates/ledger-kernel/src/lib.rs
  scripts/capped cargo test -p ledger-gate --test items --no-fail-fast 2>&1
}

missed=0; caught=0
all=0; asked=0
if [ -n "${ONLY-}" ]; then echo "only the breaks that match: $ONLY"; else echo "every break is run: no ONLY is given"; fi
breaks() { # description, file, the text as it is, the text broken
  local what="$1" src="$2" from="$3" to="$4" out failed
  all=$((all+1))
  if [ -n "${ONLY-}" ] && ! printf '%s\n' "$what" | grep -qE -- "$ONLY"; then echo "NOT ASKED $what"; return; fi
  asked=$((asked+1))
  if [ "$(grep -cF -- "$from" "$src")" != 1 ]; then echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return; fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  out="$(run_tests)"
  restore
  # a break that does not build proves nothing
  if grep -qE '^(NOBUILD|error: could not compile)' <<<"$out"; then echo "NOT RUN  $what (the broken code does not build)"; missed=$((missed+1)); return; fi
  failed="$(printf '%s\n' "$out" | grep -E '^test .* \.\.\. FAILED$' | sed -E 's/^test (.*) \.\.\. FAILED$/\1/' | sort -u)"
  if [ -n "$failed" ]; then
    caught=$((caught+1)); echo "CAUGHT   $what: $(printf '%s\n' "$failed" | wc -l) test(s) fail"; printf '%s\n' "$failed" | sed 's/^/           /'
  else
    missed=$((missed+1)); echo "MISSED   $what: no test fails"
  fi
}

# A break must be written on one line: the check that it is there exactly once reads each line as its own pattern.

M=migrations/0005_items.sql
E=migrations/0092_external_id_again.sql
V=migrations/0034_versions_carried.sql
# M8, after fix-reach-2: kernel.close_variant is replaced in 0072
L0072=migrations/0072_lands_first.sql
breaks "a closed variant may still be named" $M \
  'if closed_sku is not null then' 'if false then'
breaks "a variant that holds stock may be closed" $L0072 \
  "where bal.business_id = b and bal.variant_id = vid and a.kind <> 'boundary' and bal.quantity_posted <> 0" "where bal.business_id = b and bal.variant_id = vid and false"
breaks "what the boundary holds blocks closing" $L0072 \
  "where bal.business_id = b and bal.variant_id = vid and a.kind <> 'boundary' and bal.quantity_posted <> 0" "where bal.business_id = b and bal.variant_id = vid and bal.quantity_posted <> 0"
# (the refusal spans two lines; the first becomes a call that does nothing, so the migration stays valid)
breaks "a barcode used twice is not refused by a rule" $M \
  "perform kernel.refuse('record.code-unique', pg_catalog.jsonb_build_object('kind', 'variant', 'barcode', variant ->> 'barcode')," 'perform pg_catalog.concat('
breaks "an outside id may map to another record" $E \
  'if there.record_type = rtype and there.record_id = rid then' 'if true then'
breaks "the same mapping again is a conflict" $E \
  'if there.record_type = rtype and there.record_id = rid then' 'if false then'
breaks "a conflict comes back as a refusal" $M \
  "raise exception using errcode = 'LG006', message = message," "raise exception using errcode = 'LG002', message = message,"
breaks "an item update loses the unit it does not give" $V \
  "case when change ? 'unit' then nullif(change ->> 'unit', '') else base.unit end, v_from, ev);" "nullif(change ->> 'unit', ''), v_from, ev);"
G=crates/ledger-gate/src/lib.rs
breaks "a kernel conflict is not read as a conflict" $G \
  'let kind = if code == "LG006" {' 'let kind = if code == "LG006-never" {'
breaks "attributes are not checked" $G \
  '.all(|(name, text)| is_code(name) && text.is_string())' '.all(|_| true)'

if run_tests | grep -qE '^(test .* \.\.\. FAILED$|NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks caught: $caught; missed: $missed"
echo "ran $asked of $all breaks"
[ "$missed" -eq 0 ] || exit 2
exit 1
