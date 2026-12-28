//! The list reads (milestone M7, task 8b; design `m7-shared-services.md`, "Task 8b: what reading the code settled"):
//! the accounts within sight and the records as they stand, each in the caller's session, so row-level security and
//! the views of the field classes decide what a list holds. `export.records` is made of the same rows.

use super::*;
use sqlx::Row;
use std::collections::BTreeSet;

/// A party's own fields that are personal (migration 0017).
const PARTY_PERSONAL: [&str; 3] = ["name", "phone", "email"];

impl Gate {
    /// The most rows a list gives: one more is asked for, so a longer list is refused, never cut.
    fn listed_within(&self, found: usize, what: &str) -> Result<(), ErrorBody> {
        if found > self.export_max_rows {
            return Err(ErrorBody::new(
                ErrorCode::Invalid,
                format!(
                    "more than {} {what}: the most a list or a file holds is {} (LEDGER_EXPORT_MAX_ROWS); nothing was cut",
                    self.export_max_rows, self.export_max_rows
                ),
            ));
        }
        Ok(())
    }

    /// `account.list`: each account within sight, empty ones too. A location is seen when its unit is; the whole
    /// business's money and boundary accounts have no unit and every reader sees them. `unit` keeps the locations at
    /// that unit or under it, within sight: it never widens what the caller sees.
    pub(crate) async fn account_rows(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        inputs: &Map<String, Value>,
    ) -> Result<Value, ErrorBody> {
        let given = |name: &str| inputs.get(name).and_then(Value::as_str);
        let mut path: Option<String> = None;
        if let Some(unit) = given("unit") {
            path = sqlx::query_scalar(
                "select path from foundation.org_unit where business_id = $1::uuid and upper(code) = upper($2)",
            )
            .bind(&self.business)
            .bind(unit)
            .fetch_optional(&mut **tx)
            .await
            .map_err(database)?;
            if path.is_none() {
                return Err(ErrorBody::new(
                    ErrorCode::Invalid,
                    format!("there is no unit {unit}"),
                ));
            }
        }
        let rows = sqlx::query(
            "select a.code, a.name, a.kind, a.currency, u.code, a.allow_negative \
               from kernel.account a \
               left join foundation.org_unit u on u.business_id = a.business_id and u.id = a.org_unit_id \
              where a.business_id = $1::uuid \
                and (a.org_unit_id is null or foundation.sees_unit(a.org_unit_id)) \
                and ($2::text is null or a.kind = $2) \
                and ($3::text is null or starts_with(u.path, $3)) \
              order by a.code \
              limit $4",
        )
        .bind(&self.business)
        .bind(given("kind"))
        .bind(path)
        .bind(self.export_max_rows as i64 + 1)
        .fetch_all(&mut **tx)
        .await
        .map_err(database)?;
        self.listed_within(rows.len(), "accounts")?;
        let accounts: Vec<Value> = rows
            .iter()
            .map(|row| {
                json!({"code": row.get::<String, _>(0), "name": row.get::<String, _>(1),
                       "kind": row.get::<String, _>(2), "currency": row.get::<Option<String>, _>(3),
                       "unit": row.get::<Option<String>, _>(4), "allow_negative": row.get::<bool, _>(5)})
            })
            .collect();
        Ok(json!({"accounts": accounts}))
    }

    /// The fields of a record type the caller's classes keep out, each with its class, by name.
    async fn withheld(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        kind: &str,
    ) -> Result<Vec<(String, String)>, ErrorBody> {
        let classes: String =
            sqlx::query_scalar("select coalesce(current_setting('ledger.classes', true), '')")
                .fetch_one(&mut **tx)
                .await
                .map_err(database)?;
        let held: BTreeSet<&str> = classes.split(',').filter(|c| !c.is_empty()).collect();
        let fields = sqlx::query(
            "select name, field_class from foundation.field_def \
              where business_id = $1::uuid and record_type = $2 and status <> 'retired'",
        )
        .bind(&self.business)
        .bind(kind)
        .fetch_all(&mut **tx)
        .await
        .map_err(database)?;
        let mut withheld: Vec<(String, String)> = fields
            .iter()
            .map(|row| (row.get::<String, _>(0), row.get::<String, _>(1)))
            .filter(|(_, class)| !held.contains(class.as_str()))
            .collect();
        if kind == "party" && !held.contains("personal") {
            withheld
                .extend(PARTY_PERSONAL.map(|field| (field.to_string(), "personal".to_string())));
        }
        withheld.sort();
        withheld.dedup();
        Ok(withheld)
    }

    /// An item's fields and its variants' the caller's classes keep out: a variant's by the name a file's column has.
    async fn withheld_of_items(
        &self,
        tx: &mut Transaction<'_, Postgres>,
    ) -> Result<Vec<(String, String)>, ErrorBody> {
        let mut withheld = self.withheld(tx, "variant").await?;
        for (field, _) in &mut withheld {
            field.insert_str(0, "attribute.");
        }
        withheld.extend(self.withheld(tx, "item").await?);
        withheld.sort();
        Ok(withheld)
    }

    /// `record.list`: each party or item as it stands now, by code, with the fields the import takes and the
    /// business's own fields by name, within the caller's classes; `withheld` names what a class kept out. A read
    /// that gives a personal value is logged, one line a party (ACC-021).
    pub(crate) async fn record_rows(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        kind: &str,
    ) -> Result<Value, ErrorBody> {
        let withheld = match kind {
            "item" => self.withheld_of_items(tx).await?,
            _ => self.withheld(tx, kind).await?,
        };
        let records = match kind {
            "party" => self.party_rows(tx, &withheld).await?,
            "item" => self.item_rows(tx).await?,
            other => {
                return Err(ErrorBody::new(
                    ErrorCode::Invalid,
                    format!("type: there is no record type {other}; it is party or item"),
                ));
            }
        };
        let withheld: Vec<Value> = withheld
            .into_iter()
            .map(|(field, class)| json!({"field": field, "class": class}))
            .collect();
        Ok(json!({"type": kind, "records": records, "withheld": withheld}))
    }

    async fn party_rows(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        withheld: &[(String, String)],
    ) -> Result<Vec<Value>, ErrorBody> {
        let rows = sqlx::query(
            "select p.code, p.kind, v.name, v.phone, v.email, p.redacted_at is not null, \
                    (select m.code from kernel.party m where m.business_id = p.business_id and m.id = p.merged_into_id), \
                    (select coalesce(jsonb_agg(r.role order by r.role), '[]') from kernel.party_role r \
                      where r.business_id = p.business_id and r.party_id = p.id), \
                    (select coalesce(jsonb_object_agg(f.name, kv.value), '{}'::jsonb) \
                       from jsonb_each(coalesce(cp.custom, '{}'::jsonb) || coalesce(cq.custom, '{}'::jsonb)) kv \
                       join foundation.field_def f on f.business_id = p.business_id and f.record_type = 'party' \
                        and f.slot = kv.key and f.status <> 'retired'), \
                    coalesce(cq.custom, '{}'::jsonb) <> '{}'::jsonb \
               from kernel.party p \
               join kernel.party_version_seen v on v.business_id = p.business_id and v.party_id = p.id \
                and v.superseded_by_event_id is null \
               left join lateral (select r.custom from kernel.record_custom_seen r \
                                   where r.business_id = p.business_id and r.kind = 'party' and r.record_id = p.id \
                                   order by r.version desc limit 1) cp on true \
               left join lateral (select r.custom from kernel.record_custom_personal_seen r \
                                   where r.business_id = p.business_id and r.kind = 'party' and r.record_id = p.id \
                                   order by r.version desc limit 1) cq on true \
              where p.business_id = $1::uuid \
              order by p.code \
              limit $2",
        )
        .bind(&self.business)
        .bind(self.export_max_rows as i64 + 1)
        .fetch_all(&mut **tx)
        .await
        .map_err(database)?;
        self.listed_within(rows.len(), "parties")?;
        let kept_out = |field: &str| withheld.iter().any(|(name, _)| name == field);
        let mut records = Vec::with_capacity(rows.len());
        for row in &rows {
            let code: String = row.get(0);
            let (name, phone, email): (Option<String>, Option<String>, Option<String>) =
                (row.get(2), row.get(3), row.get(4));
            // an erased party's values are blanked: nothing personal is given
            let redacted: bool = row.get(5);
            let personal = !redacted
                && (name.is_some() || phone.is_some() || email.is_some() || row.get::<bool, _>(9));
            if personal {
                sqlx::query("select control.log_read($1, 'personal')")
                    .bind(format!("party {code}"))
                    .execute(&mut **tx)
                    .await
                    .map_err(database)?;
            }
            let mut record = json!({"code": code, "kind": row.get::<String, _>(1), "name": name,
                                    "roles": row.get::<Value, _>(7), "phone": phone, "email": email,
                                    "fields": row.get::<Value, _>(8),
                                    "merged_into": row.get::<Option<String>, _>(6),
                                    "redacted": redacted});
            if let Some(map) = record.as_object_mut() {
                map.retain(|key, _| !PARTY_PERSONAL.contains(&key.as_str()) || !kept_out(key));
            }
            records.push(record);
        }
        Ok(records)
    }

    async fn item_rows(&self, tx: &mut Transaction<'_, Postgres>) -> Result<Vec<Value>, ErrorBody> {
        let rows = sqlx::query(
            "select i.code, v.name, i.kind, v.unit, \
                    (select coalesce(jsonb_object_agg(f.name, kv.value), '{}'::jsonb) \
                       from jsonb_each(coalesce(ci.custom, '{}'::jsonb)) kv \
                       join foundation.field_def f on f.business_id = i.business_id and f.record_type = 'item' \
                        and f.slot = kv.key and f.status <> 'retired'), \
                    (select coalesce(jsonb_agg(jsonb_build_object('sku', x.sku, 'barcode', x.barcode, \
                            'attributes', (select s.attributes from kernel.variant_attributes_seen s \
                                            where s.business_id = x.business_id and s.variant_id = x.id), \
                            'status', x.status) order by x.sku), '[]') \
                       from kernel.item_variant x where x.business_id = i.business_id and x.item_id = i.id) \
               from kernel.item i \
               join kernel.item_version v on v.business_id = i.business_id and v.item_id = i.id \
                and v.superseded_by_event_id is null \
               left join lateral (select r.custom from kernel.record_custom_seen r \
                                   where r.business_id = i.business_id and r.kind = 'item' and r.record_id = i.id \
                                   order by r.version desc limit 1) ci on true \
              where i.business_id = $1::uuid \
              order by i.code \
              limit $2",
        )
        .bind(&self.business)
        .bind(self.export_max_rows as i64 + 1)
        .fetch_all(&mut **tx)
        .await
        .map_err(database)?;
        self.listed_within(rows.len(), "items")?;
        Ok(rows
            .iter()
            .map(|row| {
                json!({"code": row.get::<String, _>(0), "name": row.get::<String, _>(1),
                       "kind": row.get::<String, _>(2), "unit": row.get::<Option<String>, _>(3),
                       "fields": row.get::<Value, _>(4), "variants": row.get::<Value, _>(5)})
            })
            .collect())
    }
}
