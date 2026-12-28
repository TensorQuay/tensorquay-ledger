//! `business.describe` (milestone M7, task 9f; design `m7-shared-services.md`, "Task 9f in detail: what the first scored
//! runs taught"): one answer an agent starts from, in place of about eight probes. Made of what the other reads give:
//! the business (`status.get`'s), the organisation tree (`unit.list`'s), the accounts within sight by kind
//! (`account.list`'s, in the caller's session), the first fifty items with their open SKUs, the live rules that hold a
//! command (`rule.list`'s), and what the caller may use (`ledger_control::may_run`). Where the sales pack is installed,
//! how a sale is paid and taxed too (M8): `sale.record` asks for both codes, and nobody should guess one. No table of
//! its own.
use super::*;
use sqlx::Row;
use std::collections::BTreeMap;

/// How many items the answer lists; past it, `more_items` says how many there are and the read for the rest.
const ITEMS: i64 = 50;

impl Gate {
    /// What the rules that ask for approval come to for somebody nobody else may approve for, at the root: the words of a rule say
    /// "waits for approval", and theirs doesn't (M8).
    async fn held_where_alone(&self, principal: &Principal) -> Result<Option<String>, ErrorBody> {
        let person = match (principal.kind.as_str(), &principal.on_behalf_of) {
            ("person", _) => principal.actor.as_str(),
            ("agent", Some(person)) => person.as_str(),
            _ => return Ok(None),
        };
        let mut look = self.unsigned().await?;
        let others: bool = sqlx::query_scalar(
            "select jsonb_array_length(control.approvers(jsonb_build_object('proposer', $2::text, 'units', \
                      (select jsonb_agg(u.id::text) from foundation.org_unit u where u.business_id = $1::uuid and u.parent_id is null)))) > 0",
        )
        .bind(&self.business)
        .bind(person)
        .fetch_one(&mut *look)
        .await
        .map_err(database)?;
        look.rollback().await.map_err(database)?;
        Ok((!others).then(|| {
            if principal.kind == "agent" {
                format!("Nobody but {person} may approve here: what these rules hold of yours, {person} decides")
            } else {
                "Nobody else may approve here: what you do yourself goes through, with a warning, and what your agent asks is yours to decide"
                    .to_string()
            }
        }))
    }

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

        let may: Vec<Value> = self
            .may_use(principal)
            .await?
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
        if let Some(note) = self.held_where_alone(principal).await? {
            described["held_by_note"] = json!(note);
        }
        if let Some(sales) = sales {
            described["sales"] = sales;
        }
        self.waiting_for(principal, &mut described, waiting::MOST_LOOKED_AT)
            .await?;
        Ok(described)
    }

    /// What the principal may use now, in the contract's order: every command and read but the job's and the installer's own for
    /// anyone else, and what only a person does for an agent, which are refused whatever is granted; each asked of the grants, an
    /// agent's and its person's.
    async fn may_use(
        &self,
        principal: &Principal,
    ) -> Result<Vec<ledger_control::MayDo>, ErrorBody> {
        let (holdings, now) = self.holdings(principal).await?;
        let asked = self.asked_of(principal);
        Ok(ledger_control::may_run(&holdings, now, principal, &asked))
    }

    /// Every command and read that anybody of the principal's kind may ever be given, with its group.
    fn asked_of(&self, principal: &Principal) -> Vec<(String, String)> {
        let catalogue = self.catalogue();
        let theirs = |name: &str| {
            let handler = catalogue.command(name);
            ((jobs::JOB_ONLY.contains(&name) || handler.is_some_and(|handler| handler.job_only()))
                && principal.kind != "job")
                || ((packs::INSTALLER_ONLY.contains(&name)
                    || handler.is_some_and(|handler| handler.installer_only()))
                    && principal.kind != "installer")
                || (handler.is_some_and(|handler| handler.persons_only())
                    && principal.kind == "agent")
        };
        catalogue
            .command_names()
            .into_iter()
            .chain(catalogue.read_names())
            .filter(|name| !theirs(name))
            .map(|name| {
                let group = catalogue.group(&name).to_string();
                (name, group)
            })
            .collect()
    }

    /// What a door for programs shows to whoever signed in (M8, task T14a): what they may use, and what they may do with a
    /// request of their own without a permission: read it, find it, take it back. It is a courtesy and no guard: what isn't shown
    /// is refused as ever when it is called. Nor does it know places: what is shown may be refused at a shop out of reach.
    pub async fn shown_to(
        &self,
        principal: &Principal,
    ) -> Result<Vec<ledger_control::MayDo>, ErrorBody> {
        let catalogue = self.catalogue();
        let mut may: BTreeMap<String, ledger_control::MayDo> = self
            .may_use(principal)
            .await?
            .into_iter()
            .map(|one| (one.name.clone(), one))
            .collect();
        Ok(catalogue
            .command_names()
            .into_iter()
            .chain(catalogue.read_names())
            .filter_map(|name| {
                let handler = catalogue.command(&name);
                let own = handler
                    .is_some_and(|handler| handler.decision() == Some(Decision::Reject))
                    || catalogue.read(&name).is_some_and(|read| read.has_own());
                may.remove(&name).or_else(|| {
                    own.then_some(ledger_control::MayDo {
                        name,
                        only: None,
                        propose: false,
                    })
                })
            })
            .collect())
    }

    /// Whether an agent and its person reach no shop together: a role at one, and the person's at another. All that lands at a shop
    /// is refused then, and it looks like an agent that works.
    pub async fn reaches_nowhere(&self, principal: &Principal) -> Result<bool, ErrorBody> {
        if principal.on_behalf_of.is_none() {
            return Ok(false);
        }
        let (holdings, now) = self.holdings(principal).await?;
        let asked = self.asked_of(principal);
        Ok(ledger_control::reaches_nowhere(
            &holdings, now, principal, &asked,
        ))
    }
}
