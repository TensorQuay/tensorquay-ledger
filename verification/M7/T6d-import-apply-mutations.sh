#!/usr/bin/env bash
# The tests of M7's task 6d, tested: each line below breaks, on purpose, a promise of an import's apply (IMP-006 to
# IMP-009, IMP-011). Then the pure part's tests, the gate's, tql's, and the apply through ledgerd and tql are run, with
# the test that every command is reached through tql (CLI-010).
# Every break must make at least one of them fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M7/T6d-import-apply-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
N=crates/ledger-control/src/imports.rs
G=crates/ledger-gate/src/imports.rs
H=crates/ledger-gate/src/handlers/imports.rs
A=migrations/0050_import_apply.sql
# control.apply_import is replaced by M7's task 6e (a batch applied takes apply again): its breaks are on the
# definition in force
B=migrations/0051_import_guards.sql
S=crates/ledger-services/src/imports.rs
V=crates/ledger-services/src/lib.rs
Q=crates/tql/src/main.rs
# these functions are replaced in 0080 (M8, erased means erased)
L0080=migrations/0080_erased_means_erased.sql
files="$N $G $H $A $B $S $V $Q $L0080"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p ledgerd -p tql >/dev/null 2>&1 || \
     ! scripts/capped cargo test -q -p ledger-control --lib --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-gate --test import_apply --test import_preview --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test import_apply --test tql_service --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p tql --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-control --lib imports:: --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p tql --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledger-gate --test import_apply --test import_preview --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledgerd --test import_apply --test tql_service --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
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

# the pure part: a row held for approval
breaks "a held row is run again" $N \
  "        if let Some(request) = &situation.held {" "        if let Some(request) = situation.held.as_ref().filter(|_| false) {"

# the gate: the plan, and the record of a page
breaks "a held row is not said by the plan" $G \
  "                held: one[\"held\"].as_str().map(str::to_string)," "                held: None,"
breaks "a row done is recorded as failed" $G \
  "                RowPlan::Done => \"applied\"," "                RowPlan::Done => \"failed\","
breaks "a held row is recorded as failed" $G \
  "                RowPlan::Held(_) => \"held\"," "                RowPlan::Held(_) => \"failed\","
breaks "a duplicate is recorded as failed" $G \
  "                | RowPlan::Skipped(_) => \"skipped\"," "                | RowPlan::Skipped(_) => \"failed\","
breaks "a row whose command did not commit is recorded as applied" $G \
  "                RowPlan::Fault(_) | RowPlan::Command(_) => \"failed\"," "                RowPlan::Fault(_) | RowPlan::Command(_) => \"applied\","
breaks "a batch cancelled is planned for apply" $G \
  "            \"import.apply\" => &[\"previewed\", \"partly_applied\", \"applied\"]," "            \"import.apply\" => &[\"previewed\", \"partly_applied\", \"applied\", \"cancelled\"],"
breaks "a batch mapped is not told to be previewed first" $G \
  "            \"mapped\" if step == \"import.apply\" => {" "            \"mapped\" if false => {"

# the command that records a page
breaks "apply has a dry run" $H \
  "            if step.preview {" "            if false {"
breaks "the record looks at no row" $H \
  "            let rows = crate::imports::outcomes_in(" "            let rows = Vec::<Value>::new(); let _ = crate::imports::outcomes_in("
breaks "the event of a page keeps its cells' count, not its rows" $H \
  "        json!({\"batch\": inputs[\"batch\"], \"from\": result[\"from\"], \"through\": result[\"through\"]," "        json!({\"batch\": inputs[\"batch\"], \"from\": result[\"from\"], \"through\": result[\"through\"], \"inputs\": inputs,"

# the database: the page found again, the record, and the mapping of a batch partly applied
breaks "a row's own event does not make it done" $L0080 \
  "           'done', coalesce(h.event_id, case when k.command <> 'approval.request' then k.id end," "           'done', coalesce(null::uuid, case when k.command <> 'approval.request' then k.id end,"
breaks "a request for approval makes a row done" $L0080 \
  "           'done', coalesce(h.event_id, case when k.command <> 'approval.request' then k.id end," "           'done', coalesce(h.event_id, k.id,"
breaks "an approved request does not make its row done" $L0080 \
  "                            case when p.status = 'committed' then p.decided_event_id end) is not null," "                            case when false then p.decided_event_id end) is not null,"
breaks "a row done by its own event is recorded without it" $L0080 \
  "           'event', coalesce(h.event_id, case when k.command <> 'approval.request' then k.id end," "           'event', coalesce(null::uuid, case when k.command <> 'approval.request' then k.id end,"
breaks "a pending request is not said" $L0080 \
  "           'held', case when p.status = 'pending' then p.number end," "           'held', null,"
breaks "a request is not found by its event" $L0080 \
  "                        where q.business_id = b and q.request_event_id = k.id and k.command = 'approval.request') p on true" "                        where q.business_id = b and q.request_event_id = k.id and false) p on true"
breaks "a batch partly applied takes no new mapping" $A \
  "  if batch.state not in ('uploaded', 'mapped', 'previewed', 'partly_applied') then" "  if batch.state not in ('uploaded', 'mapped', 'previewed') then"
breaks "a batch mapped is recorded as applied" $L0080 \
  "  if batch.state not in ('previewed', 'partly_applied', 'applied') then" "  if batch.state not in ('mapped', 'previewed', 'partly_applied', 'applied') then"
breaks "a batch mapped is not told to be previewed first (database)" $L0080 \
  "           when batch.state = 'mapped' then 'it is not previewed: preview it first'" "           when false then 'it is not previewed: preview it first'"
breaks "a page after the last row is recorded" $L0080 \
  "  if after >= batch.total_rows then" "  if false then"
breaks "a changed mapping is recorded all the same" $L0080 \
  "  if seen is not null and seen is distinct from batch.mapping_digest then" "  if false then"
breaks "every row is recorded as failed" $L0080 \
  "       set outcome = outcome," "       set outcome = 'failed',"
breaks "an applied row keeps no event" $L0080 \
  "           event_id = case when outcome = 'applied' then (one ->> 'event')::uuid end" "           event_id = null"
breaks "the page's counts are not counted" $L0080 \
  "    page := pg_catalog.jsonb_set(page, array[outcome], pg_catalog.to_jsonb((page ->> outcome)::integer + 1));" "    page := page;"
breaks "no page is the last" $L0080 \
  "  last := after + lim >= batch.total_rows;" "  last := false;"
breaks "a batch with a skipped row is partly applied" $L0080 \
  "                                            and x.outcome is distinct from 'skipped')" "                                           )"
breaks "the batch's counts are the last page's" $L0080 \
  "           applied_counts = whole," "           applied_counts = page,"
breaks "the batch does not keep the event of its apply" $L0080 \
  "           applied_event_id = ev" "           applied_event_id = null"

# the service's step: the rows run, the answer, the record
breaks "ledgerd gives the apply straight to the gate" $V \
  "        \"import.apply\" => imports::apply(gate, principal, request, key, dry_run).await," "        \"import.apply.off\" => imports::apply(gate, principal, request, key, dry_run).await,"
breaks "rows are run without a key, or as a dry run" $S \
  "    let Some(key) = key.filter(|key| !key.is_empty()).filter(|_| !dry_run) else {" "    let Some(key) = key.filter(|_| true) else {"
breaks "a dry run is refused as a request without a key" $S \
  "        let why = if dry_run {" "        let why = if false {"
breaks "a row is run under another key" $S \
  "                let own_key = plan.key(*row);" "                let own_key = plan.key(1);"
breaks "a held row is said to fail" $S \
  "                    Some(error) if error.code == ErrorCode::NeedsApproval => {" "                    Some(error) if false => {"
breaks "an applied row is called done" $S \
  "json!({\"row\": row, \"outcome\": \"applied\", \"command\": command.command});" "json!({\"row\": row, \"outcome\": \"done\", \"command\": command.command});"
breaks "a failed row names no code" $S \
  "                                          \"code\": error.code.as_str(), \"reason\": error.message," "                                          \"code\": \"error\", \"reason\": error.message,"
breaks "a failed row names no rule" $S \
  "                                          \"rule\": error.rule.as_ref().map(|rule| rule.id.as_str())})" "                                          \"rule\": None::<&str>})"
breaks "the record is given another mapping" $S \
  "    asked.insert(\"mapping_digest\".into(), json!(plan.mapping_digest));" "    asked.insert(\"mapping_digest\".into(), json!(\"0\".repeat(128)));"
breaks "the answer says the state before the record" $S \
  "    let mut answer = json!({\"batch\": plan.batch, \"kind\": plan.kind, \"state\": result[\"state\"]," "    let mut answer = json!({\"batch\": plan.batch, \"kind\": plan.kind, \"state\": plan.state,"
breaks "a replayed record is not said" $S \
  "    if recorded.is_replayed() {" "    if false {"
breaks "a row's source is not its row" $S \
  "        reference: format!(\"{batch}:{row}\")," "        reference: batch.to_string(),"

# tql import apply
breaks "tql pages a dry run of apply" $Q \
  "        \"apply\" if !arguments.iter().any(|word| word == \"--dry-run\") => \"apply\"," "        \"apply\" => \"apply\","
breaks "tql's apply keeps the rows applied out of view by another word" $Q \
  "        _ => (\"import.apply\", \"applied\")," "        _ => (\"import.apply\", \"would_be_done\"),"

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
