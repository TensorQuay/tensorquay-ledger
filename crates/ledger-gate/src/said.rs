//! The inputs of a held command as a person reads them (milestone M8; the approval page of M7, task 10b). A person decides by
//! what stands there: `amount_minor 123400` is S$1,234.00, and `2026-12-29T09:38:23Z` is 17:38 on their own clock. What is
//! said stands beside the input as it was sent, which stays the one that is run.
//!
//! The answer has the shape of the inputs: in place of each value that is said in words, `{"$said": "S$1,234.00"}`, or for a
//! code `{"$name": "Till at Bugis"}`. A value without either is as it was sent.
use super::*;

/// The decimal inputs that are money, in the business's one currency; any other decimal is in `AMOUNTS_OF_GOODS`. A test
/// over the registry asks of each new one which it is.
pub const MONEY: [&str; 9] = [
    "unit_price",
    "shipping",
    "tax_stated",
    "discount",
    "order_discount",
    "amount",
    "fee",
    "net",
    "unit_cost",
];
pub const AMOUNTS_OF_GOODS: [&str; 7] = [
    "quantity",
    "counted",
    "min_qty",
    "target_qty",
    "balance",
    "lines",
    "over",
];

/// The inputs that name an account or a location, and those that name a variant or an item.
const ACCOUNTS: [&str; 6] = ["account", "location", "from", "to", "cost_account", "under"];
const GOODS: [&str; 3] = ["sku", "item", "code"];

/// What the words need, read once for the whole request.
struct Known {
    /// The one currency of the business's money, if it has one: an amount without its currency is said in no other case.
    currency: Option<String>,
    accounts: Map<String, Value>,
    goods: Map<String, Value>,
    times: Map<String, Value>,
}

/// Every text in the inputs, for one look at the names and the times.
fn texts(value: &Value, found: &mut Vec<String>) {
    match value {
        Value::String(text) => found.push(text.clone()),
        Value::Array(items) => items.iter().for_each(|item| texts(item, found)),
        Value::Object(fields) => fields.values().for_each(|field| texts(field, found)),
        _ => {}
    }
}

fn said_of(name: &str, value: &Value, beside: &Map<String, Value>, known: &Known) -> Value {
    let money = |minor: i64, currency: &str| {
        ledger_control::currencies::read_aloud(minor, currency).map(|said| json!({"$said": said}))
    };
    let said = match value {
        Value::Array(items) => {
            let each: Vec<Value> = items
                .iter()
                .map(|item| match item {
                    Value::Object(fields) => said_all(fields, known),
                    other => said_of(name, other, beside, known),
                })
                .collect();
            return if each.iter().all(Value::is_null) {
                Value::Null
            } else {
                Value::Array(each)
            };
        }
        Value::Object(fields) => return said_all(fields, known),
        Value::Number(number) if name == "amount_minor" => {
            let currency = beside.get("currency").and_then(Value::as_str);
            number
                .as_i64()
                .zip(currency.or(known.currency.as_deref()))
                .and_then(|(minor, currency)| money(minor, currency))
        }
        Value::String(text) if MONEY.contains(&name) => {
            let currency = beside.get("currency").and_then(Value::as_str);
            currency.or(known.currency.as_deref()).and_then(|currency| {
                let (sign, amount) = text
                    .strip_prefix('-')
                    .map_or((1, text.as_str()), |rest| (-1, rest));
                let minor = ledger_control::currencies::minor_of(amount, currency).ok()?;
                money(sign * minor, currency)
            })
        }
        Value::String(text) => known
            .times
            .get(text)
            .map(|time| json!({"$said": time}))
            .or_else(|| {
                let names = if ACCOUNTS.contains(&name) {
                    &known.accounts
                } else if GOODS.contains(&name) {
                    &known.goods
                } else {
                    return None;
                };
                names
                    .get(&text.to_uppercase())
                    .map(|name| json!({"$name": name}))
            }),
        _ => None,
    };
    said.unwrap_or(Value::Null)
}

fn said_all(fields: &Map<String, Value>, known: &Known) -> Value {
    let all: Map<String, Value> = fields
        .iter()
        .map(|(name, value)| (name.clone(), said_of(name, value, fields, known)))
        .filter(|(_, said)| !said.is_null())
        .collect();
    if all.is_empty() {
        Value::Null
    } else {
        Value::Object(all)
    }
}

impl Gate {
    /// A request's inputs in words, for this person: the names only of the accounts they may see.
    pub(crate) async fn said(
        &self,
        principal: &Principal,
        inputs: &Value,
    ) -> Result<Value, ErrorBody> {
        let mut written = Vec::new();
        texts(inputs, &mut written);
        let times: Vec<&String> = written
            .iter()
            .filter(|text| text.is_ascii() && (is_date(text) || is_time(text)))
            .collect();
        let codes: Vec<String> = written.iter().map(|text| text.to_uppercase()).collect();
        let mut look = self.session(principal).await?;
        let found: Value = sqlx::query_scalar(
            "select jsonb_build_object( \
                 'currency', (select case when count(distinct a.currency) = 1 then min(a.currency) end from kernel.account a \
                               where a.business_id = b.id and a.kind = 'money'), \
                 'accounts', (select coalesce(jsonb_object_agg(upper(a.code), a.name), '{}') from kernel.account a \
                               where a.business_id = b.id and upper(a.code) = any ($2) and a.name <> a.code \
                                 and (a.org_unit_id is null or coalesce(foundation.sees_unit(a.org_unit_id), false))), \
                 'goods', (select coalesce(jsonb_object_agg(g.code, g.name), '{}') from ( \
                             select upper(i.code) as code, v.name from kernel.item i \
                               join kernel.item_version v on v.business_id = i.business_id and v.item_id = i.id \
                                and v.superseded_by_event_id is null \
                              where i.business_id = b.id and upper(i.code) = any ($2) \
                             union \
                             select upper(x.sku), v.name from kernel.item_variant x \
                               join kernel.item_version v on v.business_id = x.business_id and v.item_id = x.item_id \
                                and v.superseded_by_event_id is null \
                              where x.business_id = b.id and upper(x.sku) = any ($2)) g), \
                 'times', (select coalesce(jsonb_object_agg(t.at, case when length(t.at) = 10 \
                               then to_char(t.at::date, 'FMDD FMMonth YYYY') \
                               else to_char(t.at::timestamptz at time zone b.time_zone, 'FMDD FMMonth YYYY, HH24:MI') end), '{}') \
                             from unnest($3) t(at) \
                            where pg_input_is_valid(t.at, case when length(t.at) = 10 then 'date' else 'timestamptz' end))) \
               from foundation.business b where b.id = $1::uuid",
        )
        .bind(&self.business)
        .bind(&codes)
        .bind(&times)
        .fetch_one(&mut *look)
        .await
        .map_err(database)?;
        look.rollback().await.map_err(database)?;
        let map = |name: &str| found[name].as_object().cloned().unwrap_or_default();
        let known = Known {
            currency: found["currency"].as_str().map(str::to_string),
            accounts: map("accounts"),
            goods: map("goods"),
            times: map("times"),
        };
        Ok(inputs
            .as_object()
            .map_or(Value::Null, |inputs| said_all(inputs, &known)))
    }

    /// A moment by the business's own clock: `29 December 2026, 17:38`.
    pub(crate) async fn on_its_clock(&self, moment: &Value) -> Result<Value, ErrorBody> {
        let Some(moment) = moment.as_str() else {
            return Ok(Value::Null);
        };
        sqlx::query_scalar(
            "select to_jsonb(to_char($2::timestamptz at time zone b.time_zone, 'FMDD FMMonth YYYY, HH24:MI')) \
               from foundation.business b where b.id = $1::uuid",
        )
        .bind(&self.business)
        .bind(moment)
        .fetch_one(&self.pool)
        .await
        .map_err(database)
    }

    /// A request, with its inputs and its moments said in words beside them.
    pub(crate) async fn request_said(
        &self,
        principal: &Principal,
        mut request: Value,
    ) -> Result<Value, ErrorBody> {
        // what the command would do that its inputs don't say, as far as this reader may read it (M8)
        let known = request
            .as_object_mut()
            .and_then(|request| request.remove(classed::KNOWN))
            .unwrap_or_default();
        if !known.is_null() {
            let words = classed::known_to(&known, &self.classes_of(principal).await);
            if !words.is_empty() {
                request[classed::KNOWN] = json!(words);
            }
        }
        request["said"] = self.said(principal, &request["inputs"]).await?;
        for moment in ["expires_at", "decided_at"] {
            request[format!("{moment}_said")] = self.on_its_clock(&request[moment]).await?;
        }
        Ok(request)
    }
}
