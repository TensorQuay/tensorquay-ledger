#!/usr/bin/env bash
# M8 task 6a, section 19.4. Each change must fail every named test.
# Run with the development database up and the customer files staged.
# Exit 1 means every break was caught, 2 means a missed break.
set -eu
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ ! -f "$HOME/.cargo/env" ] || . "$HOME/.cargo/env"
[ ! -f .dev/local.env ] || . .dev/local.env
M=crates/ledger-mod-customers/migrations/0002_customers.sql
I=crates/ledger-mod-customers/src/import.rs
R=crates/ledger-mod-customers/src/reads.rs
for f in "$M" "$I" "$R"; do
  if ! git ls-files --error-unmatch "$f" >/dev/null || ! git diff --quiet -- "$f"; then
    echo "stage $f first" >&2; exit 64
  fi
done
changed=
restore() {
  if [ -n "$changed" ]; then git checkout -q -- "$changed"; changed=; fi
}
trap restore EXIT
trap 'exit 130' INT TERM HUP
caught=0; missed=0
breaks() {
  local what="$1" src="$2" from="$3" to="$4" out name
  shift 4
  if [ "$(grep -Fc -- "$from" "$src")" != 1 ]; then
    echo "NOT RUN  $what (anchor missing or repeated)"; missed=$((missed+1)); return
  fi
  changed="$src"
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  if git diff --quiet -- "$src"; then
    echo "NOT RUN  $what (no change)"; restore; missed=$((missed+1)); return
  fi
  out="$(scripts/capped cargo test -p ledgerd --test customers -- --exact "$@" 2>&1)" || true
  restore
  # a break that does not build proves nothing
  if grep -qE '^(NOBUILD|error: could not compile)' <<<"$out"; then echo "NOT RUN  $what (the broken code does not build)"; missed=$((missed+1)); return; fi
  # A build error, a migration failure or a failure to open the shop proves nothing.
  if ! grep -q '^test result: FAILED' <<<"$out" ||
     grep -Eq 'panicked at .*testing.rs:|panicked at .*customers.rs:([1-5]?[0-9]|6[0-9]):' <<<"$out"; then
    echo "MISSED   $what"; echo "$out"; missed=$((missed+1)); return
  fi
  for name in "$@"; do
    if ! grep -Fxq "test $name ... FAILED" <<<"$out"; then
      echo "MISSED   $what ($name)"; echo "$out"; missed=$((missed+1)); return
    fi
  done
  echo "CAUGHT   $what"
  printf '           %s\n' "$@"
  caught=$((caught+1))
}

breaks "completion skips the consent check" $M \
  "latest := mod_customers.consent_now(recipient.id, plan.channel);" "latest.status := 'given';" \
  cus_002_withdrawn_before_done
breaks "consent on any channel counts" $M \
  'and c.party_id = $1 and c.channel = $2' 'and c.party_id = $1' \
  cus_003_wrong_channel
breaks "missing evidence imports as given" $I \
  'status = json!("unknown");' 'status = json!("given");' \
  cus_005_import_with_no_evidence_column
breaks "the consent update guard is absent" $M \
  'create trigger consent_guarded before update' '-- create trigger consent_guarded before update' \
  cus_006_three_changes_three_rows
breaks "blanking allowed without erasure" $M \
  'and p.redacted_at is not null) then' 'and true) then' \
  append_only_except_redaction
breaks "a later grant beats a withdrawal on merge" $M \
  "(d.status = 'withdrawn' and s.status <> 'withdrawn')" "(d.status = 'withdrawn' and s.status <> 'withdrawn' and d.at > s.at)" \
  cus_007_merge_with_a_withdrawal
breaks "current consent ordered by event alone" $M \
  'order by c.at desc, c.event_id desc, c.id desc limit 1' 'order by c.event_id desc limit 1' \
  consent_entered_late_takes_its_place
breaks "redaction leaves evidence" $M \
  'and party_id = new.id and evidence is not null;' 'and party_id = new.id and false;' \
  cus_008_redaction
breaks "survivor stops after one hop" $M \
  'select id from chain where merged_into_id is null' 'select coalesce(merged_into_id, id) from chain where id = $1' \
  merge_chain
breaks "apply the consent check to service instead of marketing" $M \
  'if not service then' 'if service then' \
  cus_004_service_needs_no_consent cus_003_wrong_channel
breaks "ignore the age of the registry check" $M \
  'if on_day - checked >= lifetime::numeric then' 'if false then' \
  registry_checked_instead_of_consent
breaks "an unset lifetime permits any age" $M \
  'if lifetime is null then' 'if false then' \
  registry_checked_instead_of_consent
breaks "consent rows do not hold the pack" $R \
  '(consents, "consent record"),' '(0, "consent record"),' \
  pack_held_while_data

breaks "use a registry check even after withdrawal" $M \
  "if consent_status = 'withdrawn' or checked is null then" "if checked is null then" \
  withdrawn_beats_a_registry_check
breaks "allow task.close on a contact task" $M \
  'create trigger contact_task_guard before update' '-- create trigger contact_task_guard before update' \
  contact_task_closed_only_by_its_commands
breaks "check the planning day alone" $M \
  'foreach on_day in array array[today, due] loop' 'foreach on_day in array array[today] loop' \
  registry_check_must_last_until_due_on registry_check_uses_the_setting_effective_on_due_on
breaks "ignore expiry at completion" $M \
  'expired_on := mod_customers.registry_expiry(plan.registry_checked_on, lifetime, plan.channel);' 'expired_on := null;' \
  registry_check_expired_before_done
breaks "accept future statements" $M \
  'if said_at > recorded_at then' 'if false then' \
  consent_at_in_the_future_refused future_consent_is_refused_on_its_import_row

echo "customers: $caught caught, $missed missed"
[ "$missed" = 0 ] && [ "$caught" = 18 ] || exit 2
exit 1
