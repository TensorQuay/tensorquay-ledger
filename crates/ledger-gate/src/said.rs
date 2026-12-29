//! The inputs of a held command as a person reads them (milestone M8; the approval page of M7, task 10b). A person decides by
//! what stands there: `amount_minor 123400` is S$1,234.00, and `2026-12-29T09:38:23Z` is 17:38 on their own clock. What is
//! said stands beside the input as it was sent, which stays the one that is run.
//!
//! The answer has the shape of the inputs: in place of each value that is said in words, `{"$said": "S$1,234.00"}`, or for a
//! code `{"$name": "Till at Bugis"}`. A value without either is as it was sent.
use super::*;

/// The decimal inputs that are money, in the business's one currency; any other decimal is in `AMOUNTS_OF_GOODS`. A test
/// over the registry asks of each new one which it is.
pub const MONEY: [&str; 10] = [
    "unit_price",
    "shipping",
    "tax_stated",
    "discount",
    "order_discount",
    "amount",
    "fee",
    "net",
    "unit_cost",
    "small",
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

/// The inputs that name a customer or a supplier: named on the approval page alone (`Gate::parties_said`).
const PARTIES: [&str; 2] = ["party", "supplier"];

/// A share as a person reads it, in whole percent; never 0 or 100 where that isn't so.
fn share(part: i128, whole: i128) -> Option<String> {
    if part <= 0 || whole <= 0 || part > whole {
        return None;
    }
    Some(match (part * 200 + whole) / (whole * 2) {
        0 => "under 1 %".to_string(),
        100 if part < whole => "over 99 %".to_string(),
        percent => format!("{percent} %"),
    })
}

/// A quantity as written, in ten-thousandths.
pub(crate) fn pieces(value: &Value) -> Option<i128> {
    let text = value.as_str()?;
    let (whole, places) = text.split_once('.').unwrap_or((text, ""));
    let digits = |text: &str| text.bytes().all(|b| b.is_ascii_digit());
    if whole.is_empty() || whole.len() > 12 || places.len() > 4 || !digits(whole) || !digits(places)
    {
        return None;
    }
    format!("{whole}{places:0<4}").parse().ok()
}

/// What goods priced line by line come to: what they are priced at, what is taken off, of each line and in all.
#[derive(Debug, PartialEq)]
struct Priced {
    before: i128,
    off: i128,
    /// Of each line: its price and what is off it.
    lines: Vec<(i128, i128)>,
    /// What is paid for shipping beside them.
    shipping: i128,
}

/// The sum of a sale's, an invoice's or a quote's lines; none where a line has no price, or where goods come back too: what is
/// paid then is another figure.
fn priced(inputs: &Map<String, Value>, currency: &str) -> Option<Priced> {
    if inputs.contains_key("returns") || inputs.contains_key("of") {
        return None;
    }
    let money = |value: Option<&Value>| match value {
        None | Some(Value::Null) => Some(0),
        Some(value) => ledger_control::currencies::minor_of(value.as_str()?, currency)
            .ok()
            .map(i128::from),
    };
    let lines: Vec<(i128, i128)> = inputs
        .get("lines")?
        .as_array()?
        .iter()
        .map(|line| {
            line.get("unit_price")?;
            let price = money(line.get("unit_price"))?;
            let value = (price * pieces(&line["quantity"])? + 5_000) / 10_000;
            Some((value, money(line.get("discount"))?))
        })
        .collect::<Option<_>>()?;
    if lines.is_empty() {
        return None;
    }
    let off = lines.iter().map(|(_, off)| off).sum::<i128>() + money(inputs.get("order_discount"))?;
    let before = lines.iter().map(|(value, _)| value).sum();
    let shipping = money(inputs.get("shipping"))?;
    (off <= before).then_some(Priced {
        before,
        off,
        lines,
        shipping,
    })
}

/// An amount as a person reads it.
fn aloud(minor: i128, currency: &str) -> Option<String> {
    i64::try_from(minor)
        .ok()
        .and_then(|minor| ledger_control::currencies::read_aloud(minor, currency))
}

/// What stands behind the total: " for goods of S$59.00: S$40.00 off, 68 %". Where tax is `added` to the prices the two figures
/// don't make the total, so the end says so; shipping is named for the same reason. Nothing where the total is the goods' price.
fn for_goods(total: i128, goods: &Priced, added: bool, currency: &str) -> String {
    let Some(before) = aloud(goods.before, currency) else {
        return String::new();
    };
    let less = match (aloud(goods.off, currency), share(goods.off, goods.before)) {
        (Some(off), Some(share)) if goods.off > 0 => format!(": {off} off, {share}"),
        _ => String::new(),
    };
    let shipping = match aloud(goods.shipping, currency) {
        Some(shipping) if goods.shipping > 0 => format!(", {shipping} for shipping"),
        _ => String::new(),
    };
    let tax = if added && total > goods.before - goods.off + goods.shipping {
        ", tax added"
    } else {
        ""
    };
    if less.is_empty() && total == goods.before {
        return String::new();
    }
    format!(" for goods of {before}{less}{shipping}{tax}")
}

/// The line with the largest share off, where there are several and it has more off than the whole: its place and its words.
fn most_off(goods: &Priced, currency: &str) -> Option<(usize, String)> {
    if goods.lines.len() < 2 {
        return None;
    }
    // compared as fractions, so that no rounding decides; the first of equals
    let (n, (value, off)) = goods
        .lines
        .iter()
        .enumerate()
        .filter(|(_, (value, off))| *value > 0 && *off > 0)
        .reduce(|most, one| {
            if one.1.1 * most.1.0 > most.1.1 * one.1.0 {
                one
            } else {
                most
            }
        })?;
    if off * goods.before <= goods.off * value {
        return None;
    }
    let (off, value, share) = (
        aloud(*off, currency)?,
        aloud(*value, currency)?,
        share(*off, *value)?,
    );
    Some((n, format!("{off} off {value}, {share}")))
}

/// Lines that cost nothing, by their place: a price of 0.00 is no discount, so nothing else speaks of them.
fn for_nothing(goods: &Priced, skus: &[&str]) -> Option<String> {
    let free: Vec<String> = goods
        .lines
        .iter()
        .enumerate()
        .filter(|(_, (value, _))| *value == 0)
        .map(|(n, _)| format!("line {}, {}", n + 1, skus.get(n).unwrap_or(&"")))
        .collect();
    match free.len() {
        0 => None,
        1..=3 => Some(format!("{}: for nothing", free.join("; "))),
        n => Some(format!(
            "{} and {} more: for nothing",
            free[..3].join("; "),
            n - 3
        )),
    }
}

/// Whether what it comes to may be another figure when it is approved: asked on an earlier day, with the tax and the prices of
/// then; a quote's tax is that of the day it is accepted; and a refund that names no lines is of what is left.
fn may_differ(command: &str, inputs: &Value, earlier: bool) -> bool {
    earlier
        || command == "quote.accept"
        || (command == "refund.record" && inputs["lines"].is_null())
}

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

    /// What a request comes to, in one sentence, for the top of the approval page (M8): "S$19.00 for goods of S$59.00: S$40.00
    /// off, 68 %". `moved` is what it would move, as kept when it was asked, where that is the amount of its paper and not what
    /// its goods cost. And beside a line's discount its share of the line.
    pub(crate) fn at_a_glance(&self, shown: &mut Value, moved: &Value, earlier: bool) {
        let [only] = moved.as_array().map_or(&[][..], Vec::as_slice) else {
            return;
        };
        let (Some(total), Some(currency)) =
            (only["amount_minor"].as_i64(), only["currency"].as_str())
        else {
            return;
        };
        let total = i128::from(total).abs();
        // where goods come back for others the figure is neither what is paid nor what is sold
        if !shown["inputs"]["returns"].is_null() {
            return;
        }
        let Some(mut said) = aloud(total, currency) else {
            return;
        };
        // money that goes out is not told as money that comes in
        if shown["command"] == "refund.record" {
            said.push_str(" given back");
        }
        let priced = shown["inputs"]
            .as_object()
            .and_then(|inputs| priced(inputs, currency));
        if let Some(goods) = &priced {
            let added = shown["inputs"]["prices_include_tax"] == json!(false);
            said.push_str(&for_goods(total, goods, added, currency));
            // of many lines the one to look at: it may be what the request waits for
            if let Some((n, words)) = most_off(goods, currency) {
                let sku = shown["inputs"]["lines"][n]["sku"]
                    .as_str()
                    .unwrap_or_default();
                shown["most_off"] = json!(format!("line {}, {sku}: {words}", n + 1));
            }
            let lines = shown["inputs"]["lines"].as_array().cloned();
            let skus: Vec<&str> = lines
                .iter()
                .flatten()
                .map(|line| line["sku"].as_str().unwrap_or_default())
                .collect();
            if let Some(words) = for_nothing(goods, &skus) {
                shown["for_nothing"] = json!(words);
            }
            for (n, (value, off)) in goods.lines.iter().enumerate() {
                if let Some(share) = share(*off, *value)
                    && shown["said"]["lines"][n]["discount"].is_object()
                {
                    shown["said"]["lines"][n]["discount"]["$share"] = json!(share);
                }
            }
        }
        shown["glance"] = json!(said);
        let command = shown["command"].as_str().unwrap_or_default();
        if may_differ(command, &shown["inputs"], earlier) {
            shown["glance_then"] = json!(true);
        }
    }

    /// The names of the customers and suppliers a request names, for a person who may read personal data; reading one is
    /// kept, as every read of it is. A name of who may not is not there, and nothing says so.
    pub(crate) async fn parties_said(
        &self,
        principal: &Principal,
        shown: &mut Value,
    ) -> Result<(), ErrorBody> {
        for name in PARTIES {
            let Some(code) = shown["inputs"][name].as_str().map(str::to_string) else {
                continue;
            };
            let mut tx = self.session(principal).await?;
            let found: Option<Option<String>> = sqlx::query_scalar(
                "select v.name from kernel.party p \
                   join kernel.party_version_seen v on v.business_id = p.business_id and v.party_id = p.id \
                    and v.superseded_by_event_id is null \
                  where p.business_id = $1::uuid and upper(p.code) = upper($2)",
            )
            .bind(&self.business)
            .bind(&code)
            .fetch_optional(&mut *tx)
            .await
            .map_err(database)?;
            let Some(called) = found.flatten().filter(|called| *called != code) else {
                tx.rollback().await.map_err(database)?;
                continue;
            };
            sqlx::query("select control.log_read($1, 'personal')")
                .bind(format!("party:{code}"))
                .execute(&mut *tx)
                .await
                .map_err(database)?;
            tx.commit().await.map_err(database)?;
            if !shown["said"].is_object() {
                shown["said"] = json!({});
            }
            shown["said"][name] = json!({"$name": called});
        }
        Ok(())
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
        // an agent decides nothing, so it is told no more of the business's own fields here than anywhere: what was left out is
        // named. A person who decides sees what they decide.
        if principal.kind == "agent" {
            let command = request["command"].as_str().unwrap_or_default().to_string();
            let left_out = crate::dictionary::without_kept(
                self.modules(),
                &command,
                self.catalogue().dictionary_target(&command),
                &mut request["inputs"],
                &*self.dictionary().await?,
                &self.classes_of(principal).await,
            );
            if !left_out.is_empty() {
                request["withheld"] = json!(left_out);
            }
        }
        request["said"] = self.said(principal, &request["inputs"]).await?;
        for moment in ["expires_at", "decided_at"] {
            request[format!("{moment}_said")] = self.on_its_clock(&request[moment]).await?;
        }
        Ok(request)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(inputs: Value) -> Option<Priced> {
        priced(inputs.as_object().unwrap(), "SGD")
    }

    #[test]
    fn goods_come_to_their_price_less_what_is_off() {
        let line = |quantity: &str, price: &str, discount: Option<&str>| {
            let mut line = json!({"sku": "A", "quantity": quantity, "unit_price": price});
            if let Some(discount) = discount {
                line["discount"] = json!(discount);
            }
            line
        };
        assert_eq!(
            of(json!({"lines": [line("1", "59.00", Some("40.00"))]})),
            Some(Priced {
                before: 5900,
                off: 4000,
                lines: vec![(5900, 4000)],
                shipping: 0
            })
        );
        assert_eq!(
            of(
                json!({"lines": [line("2", "109.00", None), line("1.5", "10.01", Some("1.00"))], "order_discount": "20.00"})
            ),
            Some(Priced {
                before: 21800 + 1502,
                off: 2100,
                lines: vec![(21800, 0), (1502, 100)],
                shipping: 0
            })
        );
        // a price that isn't there, goods that come back, more off than there is: no figure, never a guess
        for inputs in [
            json!({"lines": [{"sku": "A", "quantity": "1"}]}),
            json!({"of": "S-000001", "lines": [line("1", "59.00", None)]}),
            json!({"lines": [line("1", "59.00", Some("60.00"))]}),
            json!({"lines": [line("one", "59.00", None)]}),
            json!({"lines": []}),
            json!({}),
        ] {
            assert_eq!(of(inputs.clone()), None, "{inputs}");
        }
    }

    /// Shipping is no goods and no tax: without its name the figures would not add up.
    #[test]
    fn shipping_is_named_beside_the_goods() {
        let inputs = |shipping: &str| json!({"lines": [{"sku": "A", "quantity": "1", "unit_price": "59.00"}], "shipping": shipping});
        let goods = of(inputs("10.00")).unwrap();
        for (total, added, said) in [
            (6900, false, " for goods of S$59.00, S$10.00 for shipping"),
            // the total is the two: no tax was added
            (6900, true, " for goods of S$59.00, S$10.00 for shipping"),
            (
                7521,
                true,
                " for goods of S$59.00, S$10.00 for shipping, tax added",
            ),
        ] {
            assert_eq!(for_goods(total, &goods, added, "SGD"), said);
        }
        assert_eq!(of(inputs("ten")), None);
    }

    #[test]
    fn tax_on_top_is_said_where_the_figures_do_not_add_up() {
        let goods = |before: i128, off: i128| Priced {
            before,
            off,
            lines: vec![(before, off)],
            shipping: 0,
        };
        for (total, before, off, added, said) in [
            (
                1900,
                5900,
                4000,
                false,
                " for goods of S$59.00: S$40.00 off, 68 %",
            ),
            (
                2071,
                5900,
                4000,
                true,
                " for goods of S$59.00: S$40.00 off, 68 %, tax added",
            ),
            (6431, 5900, 0, true, " for goods of S$59.00, tax added"),
            // prices without tax, of goods that bear none: nothing was added
            (
                1900,
                5900,
                4000,
                true,
                " for goods of S$59.00: S$40.00 off, 68 %",
            ),
            (5900, 5900, 0, false, ""),
            (5900, 5900, 0, true, ""),
        ] {
            assert_eq!(
                for_goods(total, &goods(before, off), added, "SGD"),
                said,
                "{total}"
            );
        }
    }

    /// A coat at 0.00 has no discount, and is given away all the same.
    #[test]
    fn a_line_for_nothing_is_named() {
        let line =
            |sku: &str, price: &str| json!({"sku": sku, "quantity": "1", "unit_price": price});
        let said = |prices: &[&str]| {
            let lines: Vec<Value> = prices.iter().map(|price| line("CAP-1", price)).collect();
            for_nothing(
                &of(json!({"lines": lines})).unwrap(),
                &vec!["CAP-1"; prices.len()],
            )
        };
        assert_eq!(said(&["59.00", "0.01"]), None);
        assert_eq!(
            said(&["59.00", "0.00"]).unwrap(),
            "line 2, CAP-1: for nothing"
        );
        assert_eq!(
            said(&["0.00", "1.00", "0.00", "0.00", "0.00"]).unwrap(),
            "line 1, CAP-1; line 3, CAP-1; line 4, CAP-1 and 1 more: for nothing"
        );
    }

    /// The figure on top is the one of when it was asked: said so where the approval may book another.
    #[test]
    fn a_figure_that_may_be_another_today() {
        let lines = json!({"lines": []});
        assert!(!may_differ("sale.record", &lines, false));
        assert!(may_differ("sale.record", &lines, true));
        assert!(may_differ("quote.accept", &json!({}), false));
        assert!(may_differ(
            "refund.record",
            &json!({"of": "S-000001"}),
            false
        ));
        assert!(!may_differ("refund.record", &lines, false));
    }

    #[test]
    fn the_line_with_the_most_off_is_named_where_there_are_several() {
        let of = |lines: &[(i128, i128)], order: i128| {
            let goods = Priced {
                before: lines.iter().map(|(value, _)| value).sum(),
                off: lines.iter().map(|(_, off)| off).sum::<i128>() + order,
                lines: lines.to_vec(),
                shipping: 0,
            };
            most_off(&goods, "SGD")
        };
        let said = |n: usize, words: &str| Some((n, words.to_string()));
        // not the largest amount but the largest share; the first of two alike
        assert_eq!(
            of(&[(10900, 2000), (5900, 2000), (5900, 2000), (5900, 0)], 0),
            said(1, "S$20.00 off S$59.00, 34 %")
        );
        for (lines, order) in [
            (&[(5900, 4000)][..], 0),
            (&[(5900, 0), (5900, 0)], 1000),
            // every line alike: the whole says it
            (&[(5900, 590), (5900, 590)], 0),
            (&[(0, 0), (0, 0)], 0),
        ] {
            assert_eq!(of(lines, order), None, "{lines:?}");
        }
    }

    #[test]
    fn a_share_is_never_all_or_nothing_where_it_is_not() {
        for (part, whole, said) in [
            (4000, 5900, Some("68 %")),
            (1, 100_000, Some("under 1 %")),
            (99_999, 100_000, Some("over 99 %")),
            (500, 500, Some("100 %")),
            (0, 500, None),
            (600, 500, None),
        ] {
            assert_eq!(share(part, whole).as_deref(), said, "{part} of {whole}");
        }
    }
}
