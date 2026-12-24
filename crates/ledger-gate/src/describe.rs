//! `business.describe` (milestone M7, task 9f; design `m7-shared-services.md`, "Task 9f in detail: what the first scored
//! runs taught"): one answer an agent starts from, in place of about eight probes. Made of what the other reads give:
//! the business (`status.get`'s), the organisation tree (`unit.list`'s), the accounts within sight by kind
//! (`account.list`'s, in the caller's session), the first fifty items with their open SKUs, the live rules that hold a
//! command (`rule.list`'s), and what the caller may use (`ledger_control::may_run`). Where the sales pack is installed,
//! how a sale is paid and taxed too (M8): `sale.record` asks for both codes, and nobody should guess one. No table of
//! its own.
use super::*;
use sqlx::Row;

/// How many items the answer lists; past it, `more_items` says how many there are and the read for the rest.
const ITEMS: i64 = 50;

impl Gate {
    pub(crate) async fn business_described(
        &self,
        principal: &Principal,
    ) -> Result<Value, ErrorBody> {
        let status = self.status().await?;
        let units = self.units().await?;
        let mut tx = self.session(principal).await?;
        let listed = self.account_rows(&mut tx, &Map::new()).await?;
        let rows = sqlx::query(
            "select i.code, v.name, \
                    coalesce((select jsonb_agg(x.sku order by x.sku) from kernel.item_variant x \
                               where x.business_id = i.business_id and x.item_id = i.id and x.status = 'open'), '[]'), \
                    count(*) over () \
               from kernel.item i \
               join kernel.item_version v on v.business_id = i.business_id and v.item_id = i.id \
                and v.superseded_by_event_id is null \
              where i.business_id = $1::uuid \
              order by i.code \
              limit $2",
        )
        .bind(&self.business)
        .bind(ITEMS)
        .fetch_all(&mut *tx)
        .await
        .map_err(database)?;
        // the ways to pay are the settings `sales.method.<code>` that name an account today; a tax code of sales is one
        // a line sold may carry, with its rate today (none: no tax). No such setting at all: the sales pack is not
        // here, and the answer says nothing of sales; settings and no account: the sales are not set up yet
        let sales: Option<Value> = sqlx::query_scalar(
            "select jsonb_strip_nulls(jsonb_build_object( \
                      'ways_to_pay', coalesce(jsonb_agg(substr(m.code, 14) order by m.code) \
                                              filter (where m.today ->> 'value' is not null), '[]'), \
                      'note', case when count(*) filter (where m.today ->> 'value' is not null) = 0 \
                                   then 'no way to pay is set' end, \
                      'tax_codes', (select coalesce(jsonb_agg(jsonb_strip_nulls(jsonb_build_object( \
                                             'code', t.code, 'name', t.name, \
                                             'rate', case when t.rate_table is not null \
                                                          then control.find_rate_row(jsonb_build_object('table', t.rate_table, 'keys', t.rate_keys, \
                                                                                          'on', min(m.day))) -> 'values' ->> t.rate_value end)) \
                                                      order by t.code), '[]') \
                                      from kernel.tax_code t \
                                     where t.business_id = $1::uuid and t.applies_to in ('sale', 'both')))) \
               from (select s.code, d.day, control.setting_on(s.code, d.day) as today \
                       from control.setting_def s join foundation.business b on b.id = s.business_id \
                      cross join lateral (select (now() at time zone b.time_zone)::date as day) d \
                      where s.business_id = $1::uuid and starts_with(s.code, 'sales.method.')) m \
             having count(*) > 0",
        )
        .bind(&self.business)
        .fetch_optional(&mut *tx)
        .await
        .map_err(database)?;
        // the business's own day, and how far its clock is from Greenwich's: nobody should count on their own idea of either
        let today: Value = sqlx::query_scalar(
            "select jsonb_build_object( \
                      'date', t.here::date::text, 'weekday', to_char(t.here, 'FMDay'), \
                      'offset', case when t.here < t.there then '-' else '+' end \
                                || to_char(greatest(t.here - t.there, t.there - t.here), 'HH24:MI')) \
               from foundation.business b \
              cross join lateral (select now() at time zone b.time_zone as here, now() at time zone 'UTC' as there) t \
              where b.id = $1::uuid",
        )
        .bind(&self.business)
        .fetch_one(&mut *tx)
        .await
        .map_err(database)?;
        tx.commit().await.map_err(database)?;

        let mut accounts = json!({"quantity": [], "money": [], "boundary": []});
        for account in listed["accounts"].as_array().into_iter().flatten() {
            let kind = account["kind"].as_str().unwrap_or_default();
            if let Some(list) = accounts.get_mut(kind).and_then(Value::as_array_mut) {
                list.push(json!({"code": account["code"], "name": account["name"],
                                 "unit": account["unit"], "currency": account["currency"]}));
            }
        }
        let count = rows.first().map_or(0, |row| row.get::<i64, _>(3));
        let items: Vec<Value> = rows
            .iter()
            .map(|row| {
                json!({"code": row.get::<String, _>(0), "name": row.get::<String, _>(1),
                       "skus": row.get::<Value, _>(2)})
            })
            .collect();
        let more_items = if count > ITEMS {
            json!({"count": count, "read": "record list --type item"})
        } else {
            Value::Null
        };

        // a rule that warns or refuses holds nothing: only those whose effect is approval
        let mut held_by: Vec<Value> = self.rules().await?["rules"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|rule| rules::holds(rule["effect"].as_str().unwrap_or_default()))
            .map(|rule| {
                json!({"code": rule["code"], "applies_to": rule["applies_to"], "unit": rule["unit"],
                       "words": rule["words"]})
            })
            .collect();
        // the gate's own, which no rule list has: an agent should know it before it names a day
        if principal.kind == "agent" {
            held_by.push(
                json!({"code": rules::OTHER_DAY, "applies_to": "*", "unit": null,
                                "words": rules::own_words(rules::OTHER_DAY)}),
            );
        }

        // every command and read, but the job's and the installer's own for anyone else: run_as refuses them before
        // any grant is asked
        let theirs = |name: &str| {
            ((jobs::JOB_ONLY.contains(&name)
                || self
                    .catalogue()
                    .command(name)
                    .is_some_and(|handler| handler.job_only()))
                && principal.kind != "job")
                || (packs::INSTALLER_ONLY.contains(&name) && principal.kind != "installer")
        };
        let catalogue = self.catalogue();
        let asked: Vec<(String, String)> = catalogue
            .command_names()
            .into_iter()
            .chain(catalogue.read_names())
            .filter(|name| !theirs(name))
            .map(|name| {
                let group = catalogue.group(&name).to_string();
                (name, group)
            })
            .collect();
        let (holdings, now) = self.holdings(principal).await?;
        let may: Vec<Value> = ledger_control::may_run(&holdings, now, principal, &asked)
            .into_iter()
            .map(|one| {
                let mut said = json!({"name": one.name});
                if let Some(only) = one.only {
                    said["only"] = only;
                }
                if one.propose {
                    said["propose"] = json!(true);
                }
                said
            })
            .collect();

        let mut described = json!({
            "business": {"name": status["business"]["name"], "time_zone": status["business"]["time_zone"]},
            "today": today,
            "units": units["units"],
            "accounts": accounts,
            "items": items,
            "more_items": more_items,
            "held_by": held_by,
            "may": may,
        });
        if let Some(sales) = sales {
            described["sales"] = sales;
        }
        self.waiting_for(principal, &mut described, waiting::MOST_LOOKED_AT)
            .await?;
        Ok(described)
    }
}
