//! Control of TensorQuay Ledger (ring 1C of `docs/design/DEPENDENCIES.md`; milestone M3).
//!
//! Who is asking: a credential, `tqk1_<id>_<secret>`, is turned into a [`Principal`] by the database's own check, or
//! refused. Every refusal is the same "not permitted", with no rule and no facts, so that a caller learns nothing
//! about why; every refusal is written to the access log. The actor of a command comes from its credential only.
//!
//! What they may do (roles, permissions, scope, limits) joins in task 4.

use ledger_api::{ErrorBody, ErrorCode};
use sqlx::{PgPool, Row};

pub mod calculations;
pub mod cells;
pub mod currencies;
pub mod expressions;
pub mod files;
pub mod imports;
pub mod permissions;
pub mod reports;
pub mod rules;
pub mod setup;
pub mod signin;
pub mod templates;

/// The prefix of every credential, and its version.
pub const PREFIX: &str = "tqk1_";

/// Who is asking: the actor a credential belongs to, and the person an agent works for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Principal {
    pub actor: String,
    pub kind: String,
    pub on_behalf_of: Option<String>,
}

impl Principal {
    /// One of the actors built into every business: `owner`, a person; `job`, the job worker; `installer`, who
    /// installs packs (M7, task 2). Only the service itself, `ledgerd`'s own commands and their tests act as them
    /// without a credential.
    pub fn built_in(actor: &str) -> Self {
        let kind = match actor {
            "job" => "job",
            "installer" => "installer",
            _ => "person",
        };
        Self {
            actor: actor.to_string(),
            kind: kind.to_string(),
            on_behalf_of: None,
        }
    }
}

/// A new secret: 256 random bits, as 64 hexadecimal digits.
pub fn new_secret() -> String {
    let mut bytes = [0_u8; 32];
    getrandom::fill(&mut bytes).expect("the operating system gives random bytes");
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The credential a holder is given: the prefix, the credential's id (32 hexadecimal digits) and the secret.
pub fn credential(id: &str, secret: &str) -> String {
    format!("{PREFIX}{id}_{secret}")
}

/// The id and the secret of a credential, if it has the form of one.
pub fn parse(credential: &str) -> Option<(&str, &str)> {
    let (id, secret) = credential.strip_prefix(PREFIX)?.split_once('_')?;
    let hex = |text: &str, length: usize| {
        text.len() == length && text.bytes().all(|b| b.is_ascii_hexdigit())
    };
    (hex(id, 32) && hex(secret, 64)).then_some((id, secret))
}

fn not_permitted() -> ErrorBody {
    ErrorBody::new(ErrorCode::Forbidden, "not permitted")
}

fn away(problem: sqlx::Error) -> ErrorBody {
    eprintln!("ledger: authentication: database error: {problem}");
    // asked before anything of the command runs
    ErrorBody::new(
        ErrorCode::Error,
        "the database does not answer, and nothing was done",
    )
    .retry()
}

/// Who a bearer credential belongs to in this business, or "not permitted". A failure is logged with what the attempt
/// named (the credential's id, never its secret) and when.
pub async fn authenticate(
    pool: &PgPool,
    business: &str,
    bearer: Option<&str>,
) -> Result<Principal, ErrorBody> {
    let parsed = bearer.and_then(parse);
    let mut tx = pool.begin().await.map_err(away)?;
    sqlx::query("select set_config('ledger.business_id', $1, true)")
        .bind(business)
        .execute(&mut *tx)
        .await
        .map_err(away)?;
    let found = match parsed {
        Some((id, secret)) => sqlx::query(
            "select actor, kind, on_behalf_of from foundation.verify_credential($1::uuid, $2)",
        )
        .bind(id)
        .bind(secret)
        .fetch_optional(&mut *tx)
        .await
        .map_err(away)?,
        None => None,
    };
    match found {
        Some(row) => {
            tx.commit().await.map_err(away)?;
            Ok(Principal {
                actor: row.get(0),
                kind: row.get(1),
                on_behalf_of: row.get(2),
            })
        }
        None => {
            let subject = match parsed {
                Some((id, _)) => format!("credential {id}"),
                None => "no credential, or not one".to_string(),
            };
            sqlx::query("select control.log_access('sign-in-failed', $1)")
                .bind(subject)
                .execute(&mut *tx)
                .await
                .map_err(away)?;
            tx.commit().await.map_err(away)?;
            Err(not_permitted())
        }
    }
}

/// What an actor holds, and for an agent its person too (M4, task 2): their ids, and every permission of their grants
/// that are not revoked, with the units each grant reaches (its units and everything under them, as the tree is now)
/// and the grant's dates. It is what `authorize` and `sight` read; the gate keeps it while the access epoch stays the
/// same, and checks the dates against the database's clock on every request.
#[derive(Debug, Clone, Default)]
pub struct Holdings {
    ids: std::collections::BTreeMap<String, String>,
    granted: Vec<Granted>,
}

/// One permission of one grant.
#[derive(Debug, Clone)]
struct Granted {
    actor: String,
    resource: String,
    allowed_inputs: Option<serde_json::Value>,
    scope_kind: String,
    units: Vec<String>,
    limits: Option<serde_json::Value>,
    /// The permission only proposes: what it allows is held for a person who may run it (M4, task 6).
    propose: bool,
    /// The grant's dates, in microseconds since 1970 by the database's clock.
    valid_from: Option<i64>,
    valid_to: Option<i64>,
}

impl Granted {
    /// Whether the grant counts at this moment of the database's clock.
    fn live(&self, now: i64) -> bool {
        self.valid_from.is_none_or(|from| from <= now) && self.valid_to.is_none_or(|to| to > now)
    }
}

/// The access epoch of the business and the database's clock (microseconds since 1970): one query, on every request.
pub async fn clock(pool: &PgPool, business: &str) -> Result<(i64, i64), ErrorBody> {
    let row = sqlx::query(
        "select value, (extract(epoch from clock_timestamp()) * 1000000)::bigint \
           from foundation.access_epoch where business_id = $1::uuid",
    )
    .bind(business)
    .fetch_one(pool)
    .await
    .map_err(away)?;
    Ok((row.get(0), row.get(1)))
}

impl Holdings {
    /// What the installer holds: leave for every command, everywhere (M7, task 2; decision 0012). It is not a role, so
    /// a business can neither grant it nor take from it. Only a gate opened as the installer's gives it.
    pub fn of_installer(actor_id: &str) -> Self {
        Self {
            ids: [("installer".to_string(), actor_id.to_string())]
                .into_iter()
                .collect(),
            granted: vec![Granted {
                actor: "installer".into(),
                resource: "group:*".into(),
                allowed_inputs: None,
                scope_kind: "all".into(),
                units: Vec::new(),
                limits: None,
                propose: false,
                valid_from: None,
                valid_to: None,
            }],
        }
    }

    /// What the principal (and its person) holds, as the record stands.
    pub async fn load(
        pool: &PgPool,
        business: &str,
        principal: &Principal,
    ) -> Result<Self, ErrorBody> {
        let mut who = vec![principal.actor.clone()];
        who.extend(principal.on_behalf_of.clone());
        let rows = sqlx::query(
            "select a.code, a.id::text, p.resource, p.allowed_inputs, p.scope_kind, \
                    coalesce(array_agg(distinct s.id::text) filter (where s.id is not null), '{}'), p.limits, \
                    (extract(epoch from g.valid_from) * 1000000)::bigint, \
                    (extract(epoch from g.valid_to) * 1000000)::bigint, coalesce(p.propose, false) \
               from foundation.actor a \
               left join control.role_grant g on g.business_id = a.business_id and g.actor_id = a.id \
                    and g.revoked_at is null \
               left join control.permission p on p.business_id = g.business_id and p.role_code = g.role_code \
               left join control.role_grant_unit gu on gu.business_id = g.business_id and gu.grant_id = g.id \
               left join foundation.org_unit gun on gun.business_id = gu.business_id and gun.id = gu.org_unit_id \
               left join foundation.org_unit s on s.business_id = a.business_id and starts_with(s.path, gun.path) \
              where a.business_id = $1::uuid and a.code = any($2) \
              group by a.code, a.id, g.id, g.valid_from, g.valid_to, p.resource, p.allowed_inputs, p.scope_kind, \
                       p.limits, p.propose",
        )
        .bind(business)
        .bind(&who)
        .fetch_all(pool)
        .await
        .map_err(away)?;
        let mut holdings = Self::default();
        for row in rows {
            let actor: String = row.get(0);
            holdings.ids.insert(actor.clone(), row.get(1));
            if let Some(resource) = row.get::<Option<String>, _>(2) {
                holdings.granted.push(Granted {
                    actor,
                    resource,
                    allowed_inputs: row.get(3),
                    scope_kind: row.get(4),
                    units: row.get(5),
                    limits: row.get(6),
                    valid_from: row.get(7),
                    valid_to: row.get(8),
                    propose: row.get(9),
                });
            }
        }
        Ok(holdings)
    }

    /// The permissions that count at this moment.
    fn live(&self, now: i64) -> impl Iterator<Item = &Granted> {
        self.granted.iter().filter(move |granted| granted.live(now))
    }
}

/// May the principal run this command or read? A permission of a live grant must name it (`command:<name>` or
/// `read:<name>`), its group (`group:<group>`) or everything (`group:*`), and allow the inputs where it narrows them.
/// An agent may do only what it and its person may both do. A refusal names the rule and says nothing of the inputs.
pub async fn authorize(
    pool: &PgPool,
    business: &str,
    principal: &Principal,
    name: &str,
    group: &str,
    inputs: &serde_json::Map<String, serde_json::Value>,
) -> Result<Permit, ErrorBody> {
    let (_, now) = clock(pool, business).await?;
    let holdings = Holdings::load(pool, business, principal).await?;
    authorize_on(&holdings, now, principal, name, group, inputs)
}

/// `authorize`, on what the principal holds, at this moment of the database's clock.
pub fn authorize_on(
    holdings: &Holdings,
    now: i64,
    principal: &Principal,
    name: &str,
    group: &str,
    inputs: &serde_json::Map<String, serde_json::Value>,
) -> Result<Permit, ErrorBody> {
    let mut who = vec![principal.actor.clone()];
    who.extend(principal.on_behalf_of.clone());
    let matches = |granted: &Granted| {
        names(&granted.resource, name, group)
            && granted
                .allowed_inputs
                .as_ref()
                .is_none_or(|allowed| inputs_allowed(allowed, inputs))
    };
    // where one actor's matching permissions reach (those that run only, or every one), or None when none matches
    let reach_of = |actor: &str, running: bool| {
        let mut reach: Option<Reach> = None;
        for granted in holdings
            .live(now)
            .filter(|g| g.actor == actor && matches(g) && !(running && g.propose))
        {
            let this = match granted.scope_kind.as_str() {
                // what an actor makes is its own: "own" limits what it reads, not where it may write
                "all" | "own" => Reach::everywhere(),
                _ => Reach {
                    all: false,
                    units: granted.units.iter().cloned().collect(),
                },
            };
            reach = Some(reach.map_or(this.clone(), |so_far| so_far.union(&this)));
        }
        reach
    };
    let both = |running: bool| match (
        reach_of(&principal.actor, running),
        principal.on_behalf_of.as_deref(),
    ) {
        (Some(own), None) => Some(own),
        // an agent reaches only where it and its person both reach, proposing included
        (Some(own), Some(person)) => reach_of(person, running).map(|theirs| own.intersect(&theirs)),
        (None, _) => None,
    };
    if let Some(reach) = both(false) {
        // where it may run, not only propose (M4, task 6)
        let running = both(true);
        let may_run = running.is_some();
        let runs = running.unwrap_or_default();
        // the limits that apply, for the actor and, for an agent, its person too: a holder with any matching
        // permission without limits is not limited; otherwise its first matching permission's limits apply
        let mut limited = Vec::new();
        for holder in who.iter() {
            let matching: Vec<&Granted> = holdings
                .live(now)
                .filter(|g| g.actor == *holder && matches(g))
                .collect();
            let limits: Vec<(String, serde_json::Value)> = matching
                .iter()
                .filter_map(|granted| {
                    granted
                        .limits
                        .clone()
                        .filter(|l| l.as_object().is_some_and(|o| !o.is_empty()))
                        .map(|l| (granted.resource.clone(), l))
                })
                .collect();
            if !matching.is_empty() && limits.len() == matching.len() {
                let (resource, limits) = limits[0].clone();
                limited.push(Limited {
                    holder: holder.clone(),
                    resource,
                    limits,
                });
            }
        }
        return Ok(Permit {
            reach,
            runs,
            may_run,
            limited,
        });
    }
    let asker = match &principal.on_behalf_of {
        Some(person) => format!("{} (for {person})", principal.actor),
        None => principal.actor.clone(),
    };
    Err(
        ErrorBody::new(ErrorCode::Forbidden, format!("{asker} may not {name}"))
            .with_rule("access.not-permitted", "access"),
    )
}

/// What `authorize` allows: where the command may land, and the limits it must keep.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Permit {
    /// Where it may land: run or, where `runs` does not reach, propose.
    pub reach: Reach,
    /// Where it may run; elsewhere in `reach` it is only proposed (M4, task 6).
    pub runs: Reach,
    /// Whether any permission that runs matches: what a command landing on no unit needs to run.
    pub may_run: bool,
    pub limited: Vec<Limited>,
}

impl Permit {
    /// Does it run where the command lands, rather than only propose there? A command that lands on no unit runs
    /// when any permission that runs matches it.
    pub fn runs_at(&self, landed: &[String]) -> bool {
        self.may_run && (self.runs.all || landed.iter().all(|unit| self.runs.covers(unit)))
    }
}

/// A limit that applies: whose (the actor, or an agent's person), from which permission, and what it says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Limited {
    pub holder: String,
    pub resource: String,
    pub limits: serde_json::Value,
}

/// Keep the limits of a permit, inside the command's own transaction (M3, task 6). The amount and the quantity are
/// the sums of a journal's positive lines; the count is of the holder's committed commands of that permission in the
/// business's day, reversed ones included, an agent's for its person counted too. The count first takes a lock per
/// holder and permission, so two commands at once cannot both be the last one allowed. `groups` names the group of a
/// command, as the gate's registry does.
pub async fn keep_limits(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    business: &str,
    limited: &[Limited],
    inputs: &serde_json::Value,
    groups: &(dyn Fn(&str) -> &'static str + Sync),
) -> Result<(), ErrorBody> {
    for limit in limited {
        let number = |key: &str| {
            limit.limits.get(key).and_then(|v| {
                v.as_str()
                    .map(str::to_string)
                    .or_else(|| v.as_i64().map(|n| n.to_string()))
            })
        };
        let lines = inputs
            .get("lines")
            .and_then(serde_json::Value::as_array)
            .cloned()
            .unwrap_or_default();
        if let (Some(most), Some(currency)) = (number("amount_minor"), number("currency")) {
            let most: i64 = most.parse().unwrap_or(0);
            // each currency's own sum: one that is not the limit's is over it, not passed over (M8)
            let mut moved: std::collections::BTreeMap<String, i64> = Default::default();
            for line in &lines {
                if let (Some(of), Some(amount)) = (
                    line.get("currency").and_then(serde_json::Value::as_str),
                    line.get("amount_minor").and_then(serde_json::Value::as_i64),
                ) && amount > 0
                {
                    *moved.entry(of.to_string()).or_default() += amount;
                }
            }
            for (of, amount) in moved {
                within_amount(&limit.holder, most, &currency, amount, &of)?;
            }
        }
        if let Some(most) = number("quantity") {
            // decimals are summed and compared by the database, which counts exactly
            let (asked, beyond): (String, bool) = sqlx::query_as(
                "select coalesce(sum(q) filter (where q > 0), 0)::text, coalesce(sum(q) filter (where q > 0), 0) > $2::numeric \
                   from (select (l ->> 'quantity')::numeric as q from jsonb_array_elements($1::jsonb) l where l ? 'quantity') x",
            )
            .bind(serde_json::Value::Array(lines.clone()))
            .bind(&most)
            .fetch_one(&mut **tx)
            .await
            .map_err(away)?;
            if beyond {
                return Err(over("access.limit-quantity", &limit.holder, asked, most));
            }
        }
        if let Some(most) = number("per_day") {
            let most: i64 = most.parse().unwrap_or(0);
            sqlx::query("select pg_advisory_xact_lock(hashtextextended($1 || '|' || $2 || '|' || $3, 4207))")
                .bind(business)
                .bind(&limit.holder)
                .bind(&limit.resource)
                .execute(&mut **tx)
                .await
                .map_err(away)?;
            let today = sqlx::query(
                "select e.command, count(*) from kernel.event e \
                   join foundation.business b on b.id = e.business_id \
                   join foundation.actor a on a.business_id = e.business_id and a.id = e.actor_id \
                   left join foundation.actor o on o.business_id = e.business_id and o.id = e.on_behalf_of \
                  where e.business_id = $1::uuid and (a.code = $2 or o.code = $2) \
                    and e.recorded_at >= (date_trunc('day', clock_timestamp() at time zone b.time_zone) at time zone b.time_zone) \
                  group by e.command",
            )
            .bind(business)
            .bind(&limit.holder)
            .fetch_all(&mut **tx)
            .await
            .map_err(away)?;
            let done: i64 = today
                .iter()
                .filter(|row| {
                    let command: String = row.get(0);
                    names(&limit.resource, &command, groups(&command))
                })
                .map(|row| row.get::<i64, _>(1))
                .sum();
            if done >= most {
                let mut refused = over(
                    "access.limit-per-day",
                    &limit.holder,
                    format!("{done} today"),
                    most.to_string(),
                );
                let what = limit.resource.split_once(':').map_or("", |(_, name)| name);
                refused.message = format!(
                    "over the limit of {}: {done} of {what} today, where the most is {most} a day. A manager, or another whose \
                     limit is not reached, can do the next one",
                    limit.holder
                );
                return Err(refused);
            }
        }
    }
    Ok(())
}

/// One amount against one limit of money. An amount in another currency has no figure to compare: it is over.
fn within_amount(
    holder: &str,
    most: i64,
    currency: &str,
    amount: i64,
    of: &str,
) -> Result<(), ErrorBody> {
    if amount > 0 && (of != currency || amount > most) {
        let most = if of == currency {
            most.to_string()
        } else {
            format!("{most} {currency}, and nothing in {of}")
        };
        return Err(over(
            LIMIT_AMOUNT,
            holder,
            format!("{amount} {of} minor units"),
            most,
        ));
    }
    Ok(())
}

/// Keep the limits on an amount of a command that is no journal, on what it moved: `[{currency, amount_minor}]` (M8). A
/// request of before does not say what it would move (null): who has such a limit does not decide on it.
pub fn keep_money(limited: &[Limited], moved: &serde_json::Value) -> Result<(), ErrorBody> {
    for limit in limited {
        let (Some(most), Some(currency)) = (
            limit.limits.get("amount_minor"),
            limit
                .limits
                .get("currency")
                .and_then(serde_json::Value::as_str),
        ) else {
            continue;
        };
        let most = most
            .as_i64()
            .or_else(|| most.as_str().and_then(|text| text.parse().ok()))
            .unwrap_or(0);
        let Some(moved) = moved.as_array() else {
            return Err(over(
                LIMIT_AMOUNT,
                &limit.holder,
                "an amount that was not kept when it was asked".to_string(),
                format!("{most} {currency}"),
            ));
        };
        for one in moved {
            within_amount(
                &limit.holder,
                most,
                currency,
                one["amount_minor"].as_i64().unwrap_or(i64::MAX),
                one["currency"].as_str().unwrap_or_default(),
            )?;
        }
    }
    Ok(())
}

/// The rule a refusal over a limit on an amount names.
pub const LIMIT_AMOUNT: &str = "access.limit-amount";

/// The same refusal for who may not read what goods cost, where the amount has a cost in it: that it is over, and not by what.
pub fn without_the_amount(error: &ErrorBody) -> ErrorBody {
    let named = |fact: &str| {
        error
            .facts
            .get(fact)
            .and_then(|told| told.as_str())
            .unwrap_or("?")
            .to_string()
    };
    let (holder, most) = (named("holder"), named("most"));
    let mut told = error.clone();
    told.message = format!("over the limit of {holder}, where the most is {most}");
    told.facts.remove("asked");
    told
}

fn over(rule: &str, holder: &str, asked: String, most: String) -> ErrorBody {
    ErrorBody::new(
        ErrorCode::Forbidden,
        format!("over the limit of {holder}: {asked}, where the most is {most}"),
    )
    .with_rule(rule, "access")
    .with_fact("holder", holder)
    .with_fact("asked", asked.as_str())
    .with_fact("most", most.as_str())
}

/// Where a permission reaches: everywhere, or these units (each with everything under it, already resolved).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Reach {
    pub all: bool,
    pub units: std::collections::BTreeSet<String>,
}

impl Reach {
    pub fn everywhere() -> Self {
        Self {
            all: true,
            units: Default::default(),
        }
    }

    pub fn covers(&self, unit: &str) -> bool {
        self.all || self.units.contains(unit)
    }

    fn union(&self, other: &Self) -> Self {
        if self.all || other.all {
            return Self::everywhere();
        }
        Self {
            all: false,
            units: self.units.union(&other.units).cloned().collect(),
        }
    }

    fn intersect(&self, other: &Self) -> Self {
        match (self.all, other.all) {
            (true, _) => other.clone(),
            (_, true) => self.clone(),
            _ => Self {
                all: false,
                units: self.units.intersection(&other.units).cloned().collect(),
            },
        }
    }
}

/// What a session may see, for row-level security: everything, or the units its read permissions reach; and its own
/// records where a read permission is scoped "own". For an agent, only what it and its person may both see.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Sight {
    pub actor_id: String,
    pub reach: Reach,
    pub own: bool,
    /// The field classes it holds (M3, task 7): `public` always; the others by permissions `class:<name>`, every one
    /// by `group:*`.
    pub classes: std::collections::BTreeSet<String>,
}

/// The sight of a principal: from the live grants' permissions that let it read the record.
pub async fn sight(
    pool: &PgPool,
    business: &str,
    principal: &Principal,
) -> Result<Sight, ErrorBody> {
    let (_, now) = clock(pool, business).await?;
    let holdings = Holdings::load(pool, business, principal).await?;
    Ok(sight_on(&holdings, now, principal))
}

/// The permissions that let one read the record: every read, or a read of the record's groups.
fn reads_the_record(resource: &str) -> bool {
    matches!(
        resource,
        "group:*" | "group:journal-read" | "group:master-data-read" | "group:audit"
    ) || resource.starts_with("read:")
}

/// A permission of a role, by its resource and its scope.
pub type Scoped = (String, String);

/// The read permission of a role that lets it see more documents than the role says: a session sees as far as the
/// widest of its read permissions, whichever it is, so a wide read of items or parties beside a narrow permission on
/// documents widens the narrow one (M8: the guided set-up's cashier saw every shop). Given a role's permissions: the
/// wide one and the narrowest on documents, or nothing. A permission on documents is one of a group that is not of the
/// business's own records and settings; a module's groups are documents'. A single command counts by the group it is in,
/// which `group_of` gives; one it does not know counts as on documents.
pub fn widened_sight(
    permissions: &[Scoped],
    group_of: &dyn Fn(&str) -> &'static str,
) -> Option<(Scoped, Scoped)> {
    let width = |scope: &str| match scope {
        "all" => 2,
        "own" => 0,
        _ => 1,
    };
    let on_documents = |resource: &str| {
        let group = resource
            .strip_prefix("group:")
            .or_else(|| resource.strip_prefix("command:").map(group_of));
        group.is_some_and(|group| {
            !matches!(
                group,
                "self"
                    | "access"
                    | "configuration"
                    | "settings"
                    | "privacy"
                    | "master-data"
                    | "master-data-read"
                    | "approval"
            )
        })
    };
    let narrow = permissions
        .iter()
        .filter(|(resource, _)| on_documents(resource))
        .min_by_key(|(_, scope)| width(scope))?;
    let wide = permissions
        .iter()
        .filter(|(resource, _)| reads_the_record(resource))
        .max_by_key(|(_, scope)| width(scope))?;
    (width(&wide.1) > width(&narrow.1)).then(|| (wide.clone(), narrow.clone()))
}

/// `sight`, on what the principal holds, at this moment of the database's clock.
pub fn sight_on(holdings: &Holdings, now: i64, principal: &Principal) -> Sight {
    let of = |actor: &str| {
        let (mut reach, mut own) = (Reach::default(), false);
        for granted in holdings
            .live(now)
            .filter(|g| g.actor == actor && reads_the_record(&g.resource))
        {
            match granted.scope_kind.as_str() {
                "all" => reach = Reach::everywhere(),
                "own" => own = true,
                _ => {
                    reach = reach.union(&Reach {
                        all: false,
                        units: granted.units.iter().cloned().collect(),
                    });
                }
            }
        }
        (reach, own)
    };
    let actor_id = holdings
        .ids
        .get(&principal.actor)
        .cloned()
        .unwrap_or_default();
    let (mut reach, mut own) = of(&principal.actor);
    if let Some(person) = &principal.on_behalf_of {
        let (theirs, their_own) = of(person);
        reach = reach.intersect(&theirs);
        own = own && their_own;
    }
    // the classes: of the actor, and for an agent only those its person holds too
    let classes_of = |actor: &str| {
        let mut classes: std::collections::BTreeSet<String> = ["public".to_string()].into();
        for granted in holdings.live(now).filter(|g| {
            g.actor == actor && (g.resource == "group:*" || g.resource.starts_with("class:"))
        }) {
            match granted.resource.strip_prefix("class:") {
                Some(class) => {
                    classes.insert(class.to_string());
                }
                None => classes.extend(["internal", "personal", "cost", "bank"].map(String::from)),
            }
        }
        classes
    };
    let mut classes = classes_of(&principal.actor);
    if let Some(person) = &principal.on_behalf_of {
        let theirs = classes_of(person);
        classes.retain(|class| theirs.contains(class));
    }
    Sight {
        actor_id,
        reach,
        own,
        classes,
    }
}

/// Whether a permission's resource names this command or read.
pub fn names(resource: &str, name: &str, group: &str) -> bool {
    resource == "group:*"
        || resource.strip_prefix("command:") == Some(name)
        || resource.strip_prefix("read:") == Some(name)
        || resource.strip_prefix("group:") == Some(group)
}

/// One command or read a principal may use, as `business.describe` lists it (M7, task 9f): `only` where a permission
/// narrows its inputs (the inputs it allows), `propose` where the principal may only propose it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MayDo {
    pub name: String,
    pub only: Option<serde_json::Value>,
    pub propose: bool,
}

/// What a principal may use of `names` (each a command's or read's name and its group), in their order: each asked of
/// `authorize_on` with no inputs and, where that refuses, again with each matching permission's own allowed inputs
/// (a missing input does not meet a condition, so a permission with conditions refuses no inputs). An agent's answer is
/// its own and its person's together, as `authorize_on` makes it (M7, task 9f; design, "Task 9f in detail").
pub fn may_run(
    holdings: &Holdings,
    now: i64,
    principal: &Principal,
    asked: &[(String, String)],
) -> Vec<MayDo> {
    permits(holdings, now, principal, asked)
        .into_iter()
        .map(|(may, _)| may)
        .collect()
}

/// Whether what the principal may do at a shop reaches none: an agent with a role at one, and its person's at another. Each may,
/// and together nothing: whatever lands at a shop is refused (M8). What reaches everywhere, such as one's own keys, tells nothing.
pub fn reaches_nowhere(
    holdings: &Holdings,
    now: i64,
    principal: &Principal,
    asked: &[(String, String)],
) -> bool {
    let mut at_shops = permits(holdings, now, principal, asked)
        .into_iter()
        .map(|(_, permit)| permit.reach)
        .filter(|reach| !reach.all)
        .peekable();
    at_shops.peek().is_some() && at_shops.all(|reach| reach.units.is_empty())
}

/// Each that is allowed, with its permit.
fn permits(
    holdings: &Holdings,
    now: i64,
    principal: &Principal,
    asked: &[(String, String)],
) -> Vec<(MayDo, Permit)> {
    let no_inputs = serde_json::Map::new();
    asked
        .iter()
        .filter_map(|(name, group)| {
            let listed = |only: Option<&serde_json::Value>, permit: Permit| {
                let may = MayDo {
                    name: name.clone(),
                    only: only.cloned(),
                    propose: !permit.may_run,
                };
                (may, permit)
            };
            if let Ok(permit) = authorize_on(holdings, now, principal, name, group, &no_inputs) {
                return Some(listed(None, permit));
            }
            // a permission with conditions refuses no inputs: asked again with what each matching one allows, and for an
            // agent with what one of its own and one of its person's allow together (M8)
            let nothing = serde_json::json!({});
            let of = |actor: &str| -> Vec<&serde_json::Value> {
                holdings
                    .live(now)
                    .filter(|g| g.actor == actor && names(&g.resource, name, group))
                    .map(|g| g.allowed_inputs.as_ref().unwrap_or(&nothing))
                    .collect()
            };
            let persons = principal.on_behalf_of.as_deref().map(of);
            of(&principal.actor)
                .into_iter()
                .flat_map(|own| match &persons {
                    Some(persons) => persons.iter().filter_map(|p| both_allow(own, p)).collect(),
                    None => vec![own.clone()],
                })
                .find_map(|allowed| {
                    let inputs = allowed
                        .as_object()?
                        .iter()
                        .map(|(input, words)| (input.clone(), as_listed(words)))
                        .collect();
                    authorize_on(holdings, now, principal, name, group, &inputs)
                        .ok()
                        .map(|permit| listed(Some(&allowed), permit))
                })
        })
        .collect()
}

/// What two permissions allow together: of an input both narrow, the words in both; of one only the first or the second narrows,
/// its words. Where they have no word in common the list is empty, and no inputs fit it. As it was written where only one
/// narrows anything, so that it reads as `permission.set` was given it.
fn both_allow(one: &serde_json::Value, other: &serde_json::Value) -> Option<serde_json::Value> {
    let (own, theirs) = (one.as_object()?, other.as_object()?);
    let mut all = own.clone();
    for (input, words) in theirs {
        let said = match own.get(input) {
            Some(mine) if mine != words => {
                let (mine, words) = (as_listed(mine), as_listed(words));
                let shared: Vec<serde_json::Value> = mine
                    .as_array()?
                    .iter()
                    .filter(|word| words.as_array().is_some_and(|words| words.contains(word)))
                    .cloned()
                    .collect();
                shared.into()
            }
            _ => words.clone(),
        };
        all.insert(input.clone(), said);
    }
    Some(all.into())
}

/// A permission's allowed words for one input as the list an input of a command gives: a list stays as it is; a word
/// or words separated by commas (as `permission.set` takes them) become a list.
fn as_listed(words: &serde_json::Value) -> serde_json::Value {
    match words {
        serde_json::Value::String(text) => text
            .split(',')
            .map(str::trim)
            .filter(|w| !w.is_empty())
            .map(|w| serde_json::Value::String(w.to_string()))
            .collect(),
        other => other.clone(),
    }
}

/// Whether every input a permission narrows is within what it allows: a word, or every word of a list. An input it
/// narrows that is not given is not allowed: what is not asked cannot be shown to fit.
fn inputs_allowed(
    allowed: &serde_json::Value,
    inputs: &serde_json::Map<String, serde_json::Value>,
) -> bool {
    let Some(allowed) = allowed.as_object() else {
        return false;
    };
    allowed.iter().all(|(input, words)| {
        // a list, as the starter roles write it; or a word or words separated by commas, as permission.set takes it
        let words: Vec<&str> = match words {
            serde_json::Value::Array(list) => list.iter().filter_map(|w| w.as_str()).collect(),
            serde_json::Value::String(text) => text
                .split(',')
                .map(str::trim)
                .filter(|w| !w.is_empty())
                .collect(),
            _ => Vec::new(),
        };
        match inputs.get(input) {
            Some(serde_json::Value::String(word)) => words.contains(&word.as_str()),
            Some(serde_json::Value::Array(list)) => {
                !list.is_empty()
                    && list
                        .iter()
                        .all(|w| w.as_str().is_some_and(|w| words.contains(&w)))
            }
            _ => false,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_database_that_is_away_is_said_so() {
        let said = away(sqlx::Error::PoolTimedOut);
        assert!(said.retry);
        assert_eq!(
            said.message,
            "the database does not answer, and nothing was done"
        );
    }

    #[test]
    fn a_limit_of_money_is_kept_in_its_own_currency() {
        let limit = [Limited {
            holder: "kim".into(),
            resource: "command:sale.record".into(),
            limits: serde_json::json!({"amount_minor": "10000", "currency": "SGD"}),
        }];
        let moved = |amount: i64, currency: &str| serde_json::json!([{"amount_minor": amount, "currency": currency}]);
        assert!(keep_money(&limit, &moved(10_000, "SGD")).is_ok());
        assert!(keep_money(&limit, &moved(10_001, "SGD")).is_err());
        let other = keep_money(&limit, &moved(1, "USD")).unwrap_err();
        assert!(other.message.contains("nothing in USD"), "{other:?}");
        assert!(
            keep_money(&limit, &serde_json::json!([])).is_ok(),
            "nothing moved"
        );
        assert!(
            keep_money(&limit, &serde_json::Value::Null).is_err(),
            "not known"
        );
        assert!(keep_money(&[], &moved(1, "USD")).is_ok());
    }

    /// One permission of a grant everywhere, for `actor`.
    fn granted(
        actor: &str,
        resource: &str,
        allowed: Option<serde_json::Value>,
        propose: bool,
    ) -> Granted {
        Granted {
            actor: actor.into(),
            resource: resource.into(),
            allowed_inputs: allowed,
            scope_kind: "all".into(),
            units: Vec::new(),
            limits: None,
            propose,
            valid_from: None,
            valid_to: None,
        }
    }

    fn holding(granted: Vec<Granted>) -> Holdings {
        Holdings {
            ids: Default::default(),
            granted,
        }
    }

    fn person(actor: &str) -> Principal {
        Principal {
            actor: actor.into(),
            kind: "person".into(),
            on_behalf_of: None,
        }
    }

    /// The names of the registry these tests ask of, with their groups.
    fn names() -> Vec<(String, String)> {
        [
            ("journal.post", "journal-write"),
            ("party.add", "master-data-write"),
            ("field.add", "configuration"),
            ("account.list", "master-data-read"),
            ("record.list", "master-data-read"),
        ]
        .iter()
        .map(|(n, g)| (n.to_string(), g.to_string()))
        .collect()
    }

    fn plain(name: &str) -> MayDo {
        MayDo {
            name: name.into(),
            only: None,
            propose: false,
        }
    }

    #[test]
    fn may_run_lists_what_a_plain_grant_allows_in_the_registry_s_order() {
        let holdings = holding(vec![
            granted("sam", "group:master-data-read", None, false),
            granted("sam", "command:journal.post", None, false),
        ]);
        assert_eq!(
            may_run(&holdings, 0, &person("sam"), &names()),
            vec![
                plain("journal.post"),
                plain("account.list"),
                plain("record.list")
            ]
        );
    }

    #[test]
    fn may_run_lists_a_permission_with_conditions_with_the_inputs_it_allows() {
        // staff may add customers only: asked with no inputs it is refused, so it is asked again with its own
        let only = serde_json::json!({"roles": ["customer"]});
        let holdings = holding(vec![granted(
            "sam",
            "command:party.add",
            Some(only.clone()),
            false,
        )]);
        assert_eq!(
            may_run(&holdings, 0, &person("sam"), &names()),
            vec![MayDo {
                name: "party.add".into(),
                only: Some(only),
                propose: false
            }]
        );
        // the words of permission.set (a word or words separated by commas) count as a list
        let words = serde_json::json!({"roles": "customer, supplier"});
        let holdings = holding(vec![granted(
            "sam",
            "command:party.add",
            Some(words.clone()),
            false,
        )]);
        let listed = may_run(&holdings, 0, &person("sam"), &names());
        assert_eq!(listed.len(), 1, "{listed:?}");
        assert_eq!(listed[0].only, Some(words), "{listed:?}");
    }

    #[test]
    fn may_run_marks_what_may_only_be_proposed() {
        let holdings = holding(vec![
            granted("sam", "command:field.add", None, true),
            granted("sam", "read:account.list", None, false),
        ]);
        assert_eq!(
            may_run(&holdings, 0, &person("sam"), &names()),
            vec![
                MayDo {
                    name: "field.add".into(),
                    only: None,
                    propose: true
                },
                plain("account.list")
            ]
        );
    }

    #[test]
    fn may_run_lists_nothing_for_nothing_granted_nor_a_grant_not_yet_live() {
        assert_eq!(
            may_run(&holding(Vec::new()), 0, &person("sam"), &names()),
            vec![]
        );
        let mut later = granted("sam", "group:*", None, false);
        later.valid_from = Some(1_000);
        assert_eq!(
            may_run(&holding(vec![later]), 999, &person("sam"), &names()),
            vec![]
        );
    }

    #[test]
    fn an_agent_may_run_only_what_it_and_its_person_both_may() {
        let agent = Principal {
            actor: "mei-agent".into(),
            kind: "agent".into(),
            on_behalf_of: Some("mei".into()),
        };
        // the agent holds everything; its person reads only, and adds customers only
        let only = serde_json::json!({"roles": ["customer"]});
        let holdings = holding(vec![
            granted("mei-agent", "group:*", None, false),
            granted("mei", "group:master-data-read", None, false),
            granted("mei", "command:party.add", Some(only.clone()), false),
        ]);
        assert_eq!(
            may_run(&holdings, 0, &agent, &names()),
            vec![
                MayDo {
                    name: "party.add".into(),
                    only: Some(only),
                    propose: false
                },
                plain("account.list"),
                plain("record.list")
            ]
        );
        // a person with nothing: the agent may do nothing
        let holdings = holding(vec![granted("mei-agent", "group:*", None, false)]);
        assert_eq!(may_run(&holdings, 0, &agent, &names()), vec![]);
        // each narrowed in its own way: what both allow, and nothing where that is no word
        let narrowed = |own: serde_json::Value, theirs: serde_json::Value| {
            let holdings = holding(vec![
                granted("mei-agent", "command:party.add", Some(own), false),
                granted("mei", "command:party.add", Some(theirs), false),
            ]);
            may_run(&holdings, 0, &agent, &names())
                .first()
                .map(|one| one.only.clone().unwrap())
        };
        use serde_json::json;
        assert_eq!(
            narrowed(
                json!({"roles": ["customer", "employee"]}),
                json!({"roles": "customer, supplier"})
            ),
            Some(json!({"roles": ["customer"]}))
        );
        assert_eq!(
            narrowed(json!({"roles": ["customer"]}), json!({"kind": ["person"]})),
            Some(json!({"roles": ["customer"], "kind": ["person"]}))
        );
        assert_eq!(
            narrowed(
                json!({"roles": ["employee"]}),
                json!({"roles": ["supplier"]})
            ),
            None
        );
    }

    #[test]
    fn a_wide_read_of_items_widens_a_narrow_read_of_documents() {
        let role = |permissions: &[(&str, &str)]| -> Vec<Scoped> {
            permissions
                .iter()
                .map(|(resource, scope)| (resource.to_string(), scope.to_string()))
                .collect()
        };
        let group_of = |command: &str| match command {
            "refund.record" => "sales",
            "party.add" => "master-data",
            _ => "unlisted",
        };
        let found = |permissions: &[(&str, &str)]| widened_sight(&role(permissions), &group_of);
        let cashier = |items: &str| {
            found(&[
                ("group:journal", "location"),
                ("group:journal-read", "location"),
                ("group:master-data-read", items),
            ])
        };
        let (wide, narrow) = cashier("all").unwrap();
        assert_eq!(wide.0, "group:master-data-read");
        assert_eq!(narrow.1, "location");
        assert_eq!(cashier("location"), None);
        assert_eq!(cashier("unit"), None, "a unit and a location are as wide");
        // one's own documents, beside every document of a unit
        assert!(found(&[("group:sales", "own"), ("group:master-data-read", "unit")]).is_some());
        // a single command on documents, and one nobody knows; a party has no unit
        for command in ["command:refund.record", "command:no.such"] {
            let (_, narrow) =
                found(&[(command, "location"), ("group:master-data-read", "all")]).unwrap();
            assert_eq!(narrow.0, command);
        }
        // nothing on documents: nothing is widened
        for fine in [
            &[("group:master-data-read", "all"), ("group:self", "all")][..],
            &[("read:record.list", "all")],
            &[
                ("command:party.add", "unit"),
                ("group:master-data-read", "all"),
            ],
            &[("group:journal-read", "all"), ("group:audit", "all")],
        ] {
            assert_eq!(found(fine), None, "{fine:?}");
        }
    }

    #[test]
    fn a_credential_is_made_and_read_back() {
        let random = new_secret();
        assert_eq!(random.len(), 64);
        assert_ne!(random, new_secret(), "two secrets differ");
        let id = "0123456789abcdef".repeat(2);
        let made = credential(&id, &random);
        assert_eq!(parse(&made), Some((id.as_str(), random.as_str())));
        for not_one in [
            "",
            "nonsense",
            "tqk1_zz_zz",
            "tqk1_0123_00",
            "tqk0_0123456789abcdef0123456789abcdef_00",
        ] {
            assert_eq!(parse(not_one), None, "{not_one}");
        }
    }
}
