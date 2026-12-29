//! The customer's record and the counts that keep its domain pack installed.

use ledger_gate::module::{
    Boxed, CommandInfo, Gate, InputKind, InputSpec, Principal, ReadHandler, database,
};
use serde_json::{Map, Value, json};

pub(crate) struct CustomerGet;

impl ReadHandler for CustomerGet {
    fn info(&self) -> CommandInfo {
        CommandInfo {
            name: "customer.get".into(),
            summary:
                "Read a customer's party, consent history by channel, notes, planned contacts, and purchase history: the last 20 documents and the totals"
                    .into(),
            inputs: vec![InputSpec::new(
                "party",
                InputKind::Code,
                true,
                "The party's code",
            )],
        }
    }

    fn group(&self) -> &'static str {
        "customers"
    }

    fn run<'a>(
        &'a self,
        gate: &'a Gate,
        principal: &'a Principal,
        inputs: &'a Map<String, Value>,
    ) -> Boxed<'a, Value> {
        Box::pin(async move {
            let mut tx = gate.session(principal).await?;
            Gate::module_installed_in(&mut tx, "customers").await?;
            let row: Option<(String, bool, Value)> = sqlx::query_as(CUSTOMER)
                .bind(inputs["party"].as_str().unwrap_or_default())
                .fetch_optional(&mut *tx)
                .await
                .map_err(database)?;
            // the purchase history (task 6b), from the subject's view as the caller may see it, in the same snapshot
            let row = match row {
                Some((code, personal, mut customer)) => {
                    let (history, totals): (Value, Value) = sqlx::query_as(PURCHASES)
                        .bind(inputs["party"].as_str().unwrap_or_default())
                        .fetch_one(&mut *tx)
                        .await
                        .map_err(database)?;
                    customer["history"] = history;
                    customer["totals"] = totals;
                    Some((code, personal, customer))
                }
                None => None,
            };
            // A name is required on every party and visible to exactly the class that may
            // read evidence and note bodies. Log the party actually read, even for a duplicate.
            if let Some((code, true, _)) = &row {
                sqlx::query("select control.log_read($1, 'personal')")
                    .bind(format!("party {code}"))
                    .execute(&mut *tx)
                    .await
                    .map_err(database)?;
            }
            tx.commit().await.map_err(database)?;
            Ok(row.map_or_else(|| json!({"found": false}), |(_, _, customer)| customer))
        })
    }
}

// The last 20 documents of the named party's survivor (and so of every duplicate merged into it), newest first, and
// the four measures over all of them: from `reporting.purchase`, which reads only the units the caller may see.
// Asked for their papers by id: by the party alone the view reads every paper of the shop.
const PURCHASES: &str = r#"
    with whose as (
        select mod_customers.survivor(p.id) as id from kernel.party p
         where foundation.session_business_is(p.business_id) and upper(p.code) = upper($1)
    ), papers as (
        select d.id from whose w
          join kernel.party p on foundation.session_business_is(p.business_id) and (p.id = w.id or p.merged_into_id = w.id)
          join kernel.document d on d.business_id = p.business_id and d.party_id = p.id
    ), rows as (
        select r.* from reporting.purchase r join whose w on r.party_id = w.id
         where r.document_id = any (array(select d.id from papers d))
    ), documents as (
        select r.document, r.day, r.doc_type, sum(r.total_minor) as total_minor, sum(r.tax_minor) as tax_minor,
               count(*) as lines
          from rows r group by r.document, r.day, r.doc_type
         order by r.day desc, r.document desc limit 20
    )
    select coalesce((select jsonb_agg(jsonb_build_object('number', d.document, 'day', d.day::text,
                                                         'doc_type', d.doc_type, 'total_minor', d.total_minor,
                                                         'tax_minor', d.tax_minor, 'lines', d.lines)
                                      order by d.day desc, d.document desc) from documents d), '[]'::jsonb),
           (select jsonb_build_object(
                'bought_qty', coalesce(sum(r.bought_qty), 0)::numeric(28, 4)::text,
                'returned_qty', coalesce(sum(r.returned_qty), 0)::numeric(28, 4)::text,
                'bought_net', coalesce(sum(r.net_minor), 0)::bigint,
                'visits', coalesce(sum(r.visit), 0)::bigint) from rows r)
"#;

// Read the survivor and its details in the same snapshot. A concurrent merge or
// redaction must never pair one party version with another version's notes or consent.
const CUSTOMER: &str = r#"
    with person as (
        select p.business_id, p.id, p.code, p.kind, p.redacted_at,
               v.name, v.phone, v.email, v.version, v.valid_from
          from kernel.party named
          join kernel.party p on p.business_id = named.business_id
           and p.id = mod_customers.survivor(named.id)
          join kernel.party_version_seen v on v.business_id = p.business_id
           and v.party_id = p.id and v.superseded_by_event_id is null
         where foundation.session_business_is(named.business_id) and upper(named.code) = upper($1)
    ), slots as (
        select p.business_id,
               coalesce((select r.custom from kernel.record_custom_seen r
                          where r.business_id = p.business_id and r.record_id = p.id
                            and r.kind = 'party' and r.version <= p.version
                          order by r.version desc limit 1), '{}') ||
               coalesce((select r.custom from kernel.record_custom_personal_seen r
                          where r.business_id = p.business_id and r.record_id = p.id
                            and r.kind = 'party' and r.version <= p.version
                          order by r.version desc limit 1), '{}') as visible
          from person p
    ), fields as (
        select jsonb_object_agg(f.name, kv.value) as given,
               jsonb_agg(f.name order by f.name) filter (where f.status = 'retired') as retired
          from slots s cross join lateral jsonb_each(s.visible) kv
          join foundation.field_def f on f.business_id = s.business_id
           and f.record_type = 'party' and f.slot = kv.key
    )
    select p.code, p.name is not null and p.redacted_at is null,
           mod_customers.customer_details(p.id) || jsonb_build_object(
               'found', true, 'party', jsonb_build_object(
                   'type', 'party', 'code', p.code, 'kind', p.kind, 'version', p.version,
                   'valid_from', p.valid_from::text, 'redacted', p.redacted_at is not null,
                   'name', p.name, 'phone', p.phone, 'email', p.email, 'merged_into', null,
                   'roles', (select coalesce(jsonb_agg(r.role order by r.role), '[]')
                               from kernel.party_role r
                              where r.business_id = p.business_id and r.party_id = p.id))
                    || jsonb_strip_nulls(jsonb_build_object('fields', f.given, 'retired_fields', f.retired)))
      from person p cross join fields f
"#;

/// Count history as well as open work. The installer needs counts only, never personal text.
pub(crate) fn held(gate: &Gate) -> Boxed<'_, Vec<String>> {
    Box::pin(async move {
        let mut tx = gate.session(&Principal::built_in("installer")).await?;
        let (consents, notes, contacts): (i64, i64, i64) = sqlx::query_as(
            "select (select count(*) from mod_customers.consent where foundation.session_business_is(business_id)), \
                    (select count(*) from mod_customers.note where foundation.session_business_is(business_id)), \
                    (select count(*) from mod_customers.contact where foundation.session_business_is(business_id))",
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(database)?;
        tx.commit().await.map_err(database)?;
        let mut counts = Vec::new();
        for (count, what) in [
            (consents, "consent record"),
            (notes, "note"),
            (contacts, "contact"),
        ] {
            if count > 0 {
                let plural = if count == 1 { "" } else { "s" };
                counts.push(format!("{count} {what}{plural}"));
            }
        }
        Ok(counts)
    })
}
