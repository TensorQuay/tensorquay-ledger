//! A customers file (section 19.2.5). Each row becomes one customer.add with a
//! consent record for each mapped channel, checked by the command itself.

use crate::Customers;
use ledger_gate::module::{
    Boxed, ImportColumns, ImportKind, ImportMapping, ImportTarget, InputKind, database,
};
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;

pub(crate) const KIND: ImportKind = ImportKind {
    kind: "customers",
    command: "customer.add",
    record: "party",
    key_target: Some("code"),
    update: None,
    synonyms: &[
        ("email.consent", &["marketing email"]),
        ("sms.consent", &["SMS opt-in"]),
        ("consent.date", &["date"]),
    ],
    group_by: None,
    outside_by: &[],
    open: None,
    keyed: false,
    personal: true,
};

fn column(field: String, kind: InputKind) -> ImportTarget {
    ImportTarget {
        field,
        kind,
        required: false,
        choices: Vec::new(),
        custom: false,
        within: None,
    }
}

impl ImportColumns for Customers {
    fn targets<'a>(
        &'a self,
        tx: &'a mut sqlx::Transaction<'_, sqlx::Postgres>,
        business: &'a str,
        targets: &'a mut Vec<ImportTarget>,
    ) -> Boxed<'a, ()> {
        Box::pin(async move {
            // The pack defines the channels. The file cannot supply the nested
            // record's fields directly, in particular the source of a statement.
            targets.retain(|target| target.within.as_deref() != Some("consent"));
            let channels: Vec<String> = sqlx::query_scalar(
                "select code from mod_customers.channel where business_id = $1::uuid order by code",
            )
            .bind(business)
            .fetch_all(&mut **tx)
            .await
            .map_err(database)?;
            for channel in channels {
                // Even a value outside the status vocabulary means unknown
                // without evidence. Only customer.add checks a backed statement.
                targets.push(column(format!("{channel}.consent"), InputKind::Text));
                targets.push(column(format!("{channel}.evidence"), InputKind::Text));
            }
            targets.push(column("consent.date".into(), InputKind::Date));
            Ok(())
        })
    }

    fn column_only(&self, field: &str) -> bool {
        field.ends_with(".evidence")
    }

    fn row(
        &self,
        mapping: &ImportMapping,
        uploaded_at: &str,
        inputs: &mut Map<String, Value>,
        warnings: &mut BTreeSet<String>,
    ) {
        let at = match inputs.remove("consent.date") {
            Some(Value::String(day)) => format!("{day}T00:00:00Z"),
            _ => uploaded_at.to_string(),
        };
        let mut consent = Vec::new();
        for field in mapping.columns.values().chain(mapping.fixed.keys()) {
            let Some(channel) = field.strip_suffix(".consent") else {
                continue;
            };
            // The planner omits empty cells, including whitespace-only ones.
            let evidence = inputs.remove(&format!("{channel}.evidence"));
            let mut status = inputs.remove(field).unwrap_or_else(|| json!("unknown"));
            if evidence.is_none() {
                status = json!("unknown");
                warnings.insert(format!(
                    "{channel} consent is unknown wherever {channel} evidence is blank or unmapped"
                ));
            }
            let mut record = json!({
                "channel": channel, "status": status, "source": "import", "at": at,
            });
            if let Some(value) = evidence {
                record["evidence"] = value;
            }
            consent.push(record);
        }
        // An evidence column on its own makes no statement.
        inputs.retain(|field, _| !field.ends_with(".evidence"));
        if !consent.is_empty() {
            inputs.insert("consent".into(), Value::Array(consent));
        }
    }
}
