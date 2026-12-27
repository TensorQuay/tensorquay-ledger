//! The commands of access (group `access`): actors, credentials, roles, permissions and grants (milestone M3, tasks 3
//! and 4).

use super::*;

/// The group a permission may name instead of each command.
const GROUP: &str = "access";

pub(super) fn actor_add() -> Call {
    Call::new(info_actor_add, GROUP, "select kernel.add_actor($1)")
}

/// A command that stops an actor or a key, and says how many requests of theirs still wait (M8).
pub(super) struct Stop {
    info: fn() -> CommandInfo,
    sql: &'static str,
    named: &'static str,
    /// How many wait, of the business ($1) and what the command names ($2).
    waiting: &'static str,
}

/// `actor.disable`: the requests it made, or that were made for it, wait still and are not run in its name.
pub(super) fn actor_disable() -> Stop {
    Stop {
        info: info_actor_disable,
        sql: "select kernel.disable_actor($1)",
        named: "actor",
        waiting: "select count(*) from control.pending_command p \
                    join foundation.actor a on a.business_id = p.business_id and a.id in (p.proposed_by, p.on_behalf_of) \
                   where p.business_id = $1::uuid and a.code = $2 and p.status = 'pending' and p.expires_at > clock_timestamp()",
    }
}

impl Handler for Stop {
    fn info(&self) -> CommandInfo {
        (self.info)()
    }

    fn group(&self) -> &'static str {
        GROUP
    }

    fn execute<'a>(&'a self, step: Step<'a>, inputs: &'a Value) -> Boxed<'a, Done> {
        Box::pin(async move {
            let mut result = kernel_call(step.tx, self.sql, inputs.clone()).await?;
            let waiting: i64 = sqlx::query_scalar(self.waiting)
                .bind(step.business)
                .bind(inputs[self.named].as_str())
                .fetch_one(&mut **step.tx)
                .await
                .map_err(database)?;
            result["requests_waiting"] = json!(waiting);
            Ok(Done::of(result))
        })
    }
}

/// `credential.issue`: the secret is made here, kept by the database only as its digest, and shown once, in the
/// reply of the commit: never in the event, a replay or a preview (M3, task 3).
pub(super) struct IssueCredential;

impl Handler for IssueCredential {
    fn info(&self) -> CommandInfo {
        info_credential_issue()
    }

    fn group(&self) -> &'static str {
        GROUP
    }

    fn execute<'a>(&'a self, step: Step<'a>, inputs: &'a Value) -> Boxed<'a, Done> {
        Box::pin(async move {
            let random = ledger_control::new_secret();
            let mut asked = inputs.clone();
            asked["secret"] = json!(random);
            let issued = kernel_call(step.tx, "select kernel.issue_credential($1)", asked).await?;
            let id = issued["credential_id"].as_str().unwrap_or_default();
            let shown_once = Some(("credential", ledger_control::credential(id, &random)));
            Ok(Done {
                result: issued,
                shown_once,
                warnings: Vec::new(),
            })
        })
    }
}

/// `credential.connect` (M8, task T14d; decision 0019, point 8): a person makes a key for an agent that works for
/// them, shown once, in the reply of the commit, as `credential.issue` shows it. It is the person's own act, so it
/// stands in the group `self`: no one makes a key this way for another person's agent, and an agent never makes one,
/// for itself or for any other.
pub(super) struct ConnectAgent;

/// The group of what an actor does about themselves.
const SELF: &str = "self";

impl Handler for ConnectAgent {
    fn persons_only(&self) -> bool {
        true // a key is made by a person
    }

    fn info(&self) -> CommandInfo {
        info_credential_connect()
    }

    fn group(&self) -> &'static str {
        SELF
    }

    fn execute<'a>(&'a self, step: Step<'a>, inputs: &'a Value) -> Boxed<'a, Done> {
        Box::pin(async move {
            // who asks, and the active agents that work for them, read in the command's own transaction
            let asker: Option<(String, String, Value)> = sqlx::query_as(
                "select a.code, a.kind, \
                        (select coalesce(pg_catalog.jsonb_agg(g.code order by g.code), '[]'::jsonb) \
                           from foundation.actor g \
                          where g.business_id = a.business_id and g.principal_id = a.id \
                            and g.kind = 'agent' and g.status = 'active') \
                   from foundation.actor a \
                  where a.business_id = $1::uuid \
                    and a.id::text = coalesce(pg_catalog.current_setting('ledger.actor_id', true), '')",
            )
            .bind(step.business)
            .fetch_optional(&mut **step.tx)
            .await
            .map_err(database)?;
            let Some((who, kind, agents)) = asker else {
                return Err(ErrorBody::new(
                    ledger_api::ErrorCode::Forbidden,
                    "no one is signed in to connect an agent",
                )
                .with_rule("credential.connect-own", "access"));
            };
            if kind != "person" {
                return Err(ErrorBody::new(
                    ledger_api::ErrorCode::Forbidden,
                    format!(
                        "{who} is not a person: only a person connects an agent, and an agent never makes a key"
                    ),
                )
                .with_rule("credential.connect-own", "access"));
            }
            let mine: Vec<String> = agents
                .as_array()
                .map(|rows| {
                    rows.iter()
                        .filter_map(|row| row.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            let named = inputs
                .get("agent")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|agent| !agent.is_empty());
            let agent = match named {
                Some(agent) if mine.iter().any(|own| own == agent) => agent.to_string(),
                Some(agent) => {
                    return Err(ErrorBody::new(
                        ledger_api::ErrorCode::Forbidden,
                        format!("{agent} does not work for {who}: a person connects only an agent of their own"),
                    )
                    .with_rule("credential.connect-own", "access"));
                }
                None => match mine.as_slice() {
                    [one] => one.clone(),
                    [] => {
                        return Err(ErrorBody::new(
                            ledger_api::ErrorCode::Invalid,
                            format!(
                                "no agent works for {who}: the owner adds one first (actor add --kind agent --for {who})"
                            ),
                        ));
                    }
                    many => {
                        return Err(ErrorBody::new(
                            ledger_api::ErrorCode::Invalid,
                            format!("name the agent: {}", many.join(", ")),
                        ));
                    }
                },
            };
            let label = inputs
                .get("label")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|label| !label.is_empty())
                .map_or_else(|| format!("Connected by {who}"), str::to_string);
            let random = ledger_control::new_secret();
            let issued = kernel_call(
                step.tx,
                "select kernel.issue_credential($1)",
                json!({"actor": agent, "label": label, "secret": random}),
            )
            .await?;
            // the agent's key, made of the row's id and the secret: shown once, in the reply of the commit
            let key = ledger_control::credential(
                issued["credential_id"].as_str().unwrap_or_default(),
                &random,
            );
            Ok(Done {
                result: issued,
                shown_once: Some(("credential", key)),
                warnings: Vec::new(),
            })
        })
    }
}

/// `credential.revoke`: the key stops at once; its actor is still active, so what it asked for may still be decided.
pub(super) fn credential_revoke() -> Stop {
    Stop {
        info: info_credential_revoke,
        sql: "select kernel.revoke_credential($1)",
        named: "credential",
        waiting: "select count(*) from control.pending_command p \
                    join foundation.credential c on c.business_id = p.business_id and c.actor_id = p.proposed_by \
                   where p.business_id = $1::uuid and c.id = $2::uuid and p.status = 'pending' and p.expires_at > clock_timestamp()",
    }
}

/// `credential.takeback` (M8): a person ends a key of their own, or of an agent that works for them; an agent ends none.
pub(super) struct TakeBack;

pub(super) fn credential_takeback() -> TakeBack {
    TakeBack
}

impl Handler for TakeBack {
    fn persons_only(&self) -> bool {
        true // and taken back by one
    }

    fn info(&self) -> CommandInfo {
        CommandInfo {
            name: "credential.takeback".into(),
            summary: "End a key of your own, or of an agent that works for you, at once: for a lost phone or laptop"
                .into(),
            inputs: vec![text("credential", true, "The key's id, as the connect page and credential.list show it")],
        }
    }

    fn group(&self) -> &'static str {
        SELF
    }

    fn execute<'a>(&'a self, step: Step<'a>, inputs: &'a Value) -> Boxed<'a, Done> {
        Box::pin(async move {
            let person: bool = sqlx::query_scalar(
                "select exists (select 1 from foundation.actor a where a.business_id = $1::uuid and a.kind = 'person' \
                    and a.id::text = pg_catalog.current_setting('ledger.actor_id', true))",
            )
            .bind(step.business)
            .fetch_one(&mut **step.tx)
            .await
            .map_err(database)?;
            if !person {
                return Err(ErrorBody::new(
                    ledger_api::ErrorCode::Forbidden,
                    "only a person takes a key back",
                )
                .with_rule("credential.takeback-own", "access"));
            }
            kernel_call(
                step.tx,
                "select kernel.take_back_credential($1)",
                inputs.clone(),
            )
            .await
            .map(Done::of)
        })
    }
}

/// `key.report` (M8): the service saw a key guess; the job opens the task.
pub(super) fn key_report() -> Call {
    Call::new(
        || {
            CommandInfo {
            name: "key.report".into(),
            summary: "Report a key that tries what is not there, a task for the owner (the service's own; the job runs it)"
                .into(),
            inputs: vec![
                text("credential", true, "The key's id"),
                InputSpec::new("tries", InputKind::Integer, true, "How many different ones, within five minutes"),
            ],
        }
        },
        GROUP,
        "select control.report_guessing($1)",
    )
}

/// `credential.list` (M8): who holds a key that works.
pub(super) fn credential_list() -> super::reads::Read {
    super::reads::Read::new(
        || {
            CommandInfo {
            name: "credential.list".into(),
            summary: "The keys that work: whose, for whom, their label, made, ending and last used (by the hour); never \
                      a secret. Who does not see everything finds their own and their agents'"
                .into(),
            inputs: vec![
                code("actor", false, "Only this actor's; for a person, their agents' too"),
                InputSpec::new("ended", InputKind::Flag, false, "Those revoked or ended as well"),
            ],
        }
        },
        GROUP,
        |gate, principal, inputs| Box::pin(gate.credentials(principal, inputs)),
    )
}

/// `grant.list` (M8): who holds which role, and where; the id is what `role.revoke` takes.
pub(super) fn grant_list() -> super::reads::Read {
    super::reads::Read::new(
        || {
            CommandInfo {
            name: "grant.list".into(),
            summary: "Who holds which role, and at which places: each with its id, which role revoke takes. Who doesn't see the whole \
                      business finds those at the places they see, their own and their agents'"
                .into(),
            inputs: vec![
                code("actor", false, "Only what this actor holds"),
                code("role", false, "Only who holds this role"),
                InputSpec::new("ended", InputKind::Flag, false, "Those revoked, ended or not begun as well"),
            ],
        }
        },
        GROUP,
        |gate, principal, inputs| Box::pin(gate.grants(principal, inputs)),
    )
}

/// `signin.enrol` (M7, task 10b): a one-time link for a person to enrol their authenticator app on the approval page.
/// The token is made here, kept by the database only as its SHA-512 digest, and shown once, in the reply of the
/// commit, as the page's path: never in the event, a replay or a preview.
pub(super) struct EnrolSignIn;

/// The words of a ledger with no key for the page: nothing can be enrolled, and no code checked.
pub const NO_PAGE_KEY: &str = "the ledger has no key for the approval page: set LEDGER_PAGE_KEY_FILE to a file \
     of 64 hexadecimal digits (the install with --https makes one)";

impl Handler for EnrolSignIn {
    fn info(&self) -> CommandInfo {
        info_signin_enrol()
    }

    fn group(&self) -> &'static str {
        GROUP
    }

    fn execute<'a>(&'a self, step: Step<'a>, inputs: &'a Value) -> Boxed<'a, Done> {
        Box::pin(async move {
            if step.page.is_none() {
                return Err(ErrorBody::new(ledger_api::ErrorCode::Invalid, NO_PAGE_KEY));
            }
            let token = ledger_control::signin::token();
            let digest: String = ledger_control::signin::token_digest(&token)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            let mut asked = inputs.clone();
            asked["token_digest"] = json!(digest);
            let made = kernel_call(step.tx, "select kernel.enrol_sign_in($1)", asked).await?;
            Ok(Done {
                result: made,
                shown_once: Some((
                    "link",
                    format!("{}/approve/enrol/{token}", step.public.unwrap_or_default()),
                )),
                warnings: Vec::new(),
            })
        })
    }
}

/// `signin.confirm`: the gate's own step after the page checked a code (`Gate::confirm_enrolment`), run as the link's
/// person. It is in no catalogue: no one confirms an enrolment through the API.
pub(crate) struct ConfirmSignIn;

impl Handler for ConfirmSignIn {
    fn info(&self) -> CommandInfo {
        CommandInfo {
            name: "signin.confirm".into(),
            summary: "Confirm an enrolment with a code from the app: the approval page's own step"
                .into(),
            inputs: vec![
                code("link", true, "The enrolment link's id"),
                InputSpec::new(
                    "step",
                    InputKind::Integer,
                    true,
                    "The step of the confirming code",
                ),
            ],
        }
    }

    fn group(&self) -> &'static str {
        GROUP
    }

    fn execute<'a>(&'a self, step: Step<'a>, inputs: &'a Value) -> Boxed<'a, Done> {
        Box::pin(async move {
            Ok(Done::of(
                kernel_call(step.tx, "select kernel.confirm_sign_in($1)", inputs.clone()).await?,
            ))
        })
    }

    /// The link only: the step says nothing anyone needs, and the code was never sent here.
    fn recorded(&self, inputs: &Value, _result: &Value) -> Value {
        json!({"link": inputs["link"]})
    }
}

pub(super) fn signin_revoke() -> Call {
    Call::new(
        info_signin_revoke,
        GROUP,
        "select kernel.revoke_sign_in($1)",
    )
}

pub(super) fn signin_list() -> super::reads::Read {
    super::reads::Read::new(info_signin_list, GROUP, |gate, principal, _| {
        Box::pin(gate.sign_ins(principal))
    })
}

fn info_signin_enrol() -> CommandInfo {
    CommandInfo {
        name: "signin.enrol".into(),
        summary: "A one-time link, valid for 24 hours, for a person to enrol their authenticator app on the approval \
                  page; shown once, in this reply. Give it to the person by hand, never through an agent"
            .into(),
        inputs: vec![code("actor", true, "The person")],
    }
}

fn info_signin_revoke() -> CommandInfo {
    CommandInfo {
        name: "signin.revoke".into(),
        summary: "End a person's enrolment on the approval page at once, and their open sign-ins there; their links not yet confirmed expire".into(),
        inputs: vec![code("actor", true, "The person")],
    }
}

fn info_signin_list() -> CommandInfo {
    CommandInfo {
        name: "signin.list".into(),
        summary: "Who is enrolled on the approval page, by which hash, since when, and who is locked out; never a \
                  secret. Who does not see everything finds their own"
            .into(),
        inputs: vec![],
    }
}

pub(super) fn role_add() -> Call {
    Call::new(info_role_add, GROUP, "select control.add_role($1)")
}

/// The commands a limit on an amount will be kept on, where one is given (M8). On a command that moves no money it would do
/// nothing, and whoever set it would believe they are protected: refused.
fn limit_holds_for(
    inputs: &Value,
    catalogue: &super::Catalogue,
) -> Result<Option<Vec<String>>, ErrorBody> {
    let resource = inputs["resource"].as_str().unwrap_or_default();
    if inputs["limits"]["amount_minor"].is_null() || inputs["remove"] == json!(true) {
        return Ok(None);
    }
    let moving = catalogue.moving(|name, group| ledger_control::names(resource, name, group));
    // a name nobody knows is for `set_permission` to refuse, in its own words
    let known = resource
        .strip_prefix("command:")
        .is_none_or(|name| catalogue.command(name).is_some());
    if moving.is_empty() && known {
        return Err(ErrorBody::new(
            ledger_api::ErrorCode::Invalid,
            format!(
                "{} moves no money: a limit on an amount does nothing there. A limit on how many times a day does: per_day",
                resource.split_once(':').map_or(resource, |(_, name)| name)
            ),
        ));
    }
    Ok(Some(moving))
}

/// A pack's own step: an upgrade may drop a command and give its group instead.
async fn asked_by_installer(tx: &mut Transaction<'static, Postgres>) -> Result<bool, ErrorBody> {
    sqlx::query_scalar(
        "select exists (select 1 from foundation.actor a \
                         where a.kind = 'installer' and a.id::text = current_setting('ledger.actor_id', true))",
    )
        .fetch_one(&mut **tx)
        .await
        .map_err(database)
}

/// The group a permission is of, and the permission of the role that holds all of it: its group's, or that of everything.
fn held_by<'a>(
    catalogue: &Catalogue,
    resource: &'a str,
    held: &'a [ledger_control::Scoped],
) -> Option<(&'a str, &'a str)> {
    let group = match resource.split_once(':') {
        Some(("command" | "read", name)) => catalogue.group(name),
        Some(("group", group)) if group != "*" => group,
        _ => return None,
    };
    held.iter()
        .map(|(held, _)| held.as_str())
        .find(|held| {
            *held != resource && (held.strip_prefix("group:") == Some(group) || *held == "group:*")
        })
        .map(|by| (group, by))
}

/// A permission as it stands: its scope, and its limits, inputs and proposing where it has any.
async fn as_it_stands(step: &mut Step<'_>, role: &str, resource: &str) -> Result<Value, ErrorBody> {
    sqlx::query_scalar(
        "select jsonb_strip_nulls(jsonb_build_object('scope', scope_kind, 'limits', limits, 'allowed_inputs', allowed_inputs, \
                                                     'propose', nullif(propose, false))) \
           from control.permission where business_id = $1::uuid and role_code = $2 and resource = $3",
    )
    .bind(step.business)
    .bind(role)
    .bind(resource)
    .fetch_one(&mut **step.tx)
    .await
    .map_err(database)
}

/// The way to take a permission from a role that holds it by a wider one.
struct Way {
    /// The commands, in their order: what the role is to keep is given first, then the wider permission goes, and last the one that was
    /// asked about, by its name. So a stop half-way leaves the role no less than it had, a permission of its own beside the group goes
    /// too, and the history says what was taken away.
    instead: Vec<String>,
    /// What the role has of its own there: it stays as it stands, and isn't among the commands.
    stays: Vec<String>,
}

/// Every class a permission may name; `public` is everybody's.
const CLASSES: [&str; 4] = ["bank", "cost", "internal", "personal"];

async fn way(
    step: &mut Step<'_>,
    role: &str,
    resource: &str,
    (group, by): (&str, &str),
    held: &[ledger_control::Scoped],
) -> Result<Way, ErrorBody> {
    let whole = as_it_stands(step, role, by).await?;
    let catalogue = step.modules.catalogue();
    let has = |resource: &str| held.iter().any(|(held, _)| held == resource);
    let registry = catalogue.registry();
    let all: Vec<(String, &str)> = (registry.commands.iter().map(|one| ("command", &one.name)))
        .chain(registry.reads.iter().map(|one| ("read", &one.name)))
        .map(|(kind, name)| (format!("{kind}:{name}"), catalogue.group(name)))
        .collect();
    let mut others = std::collections::BTreeSet::new();
    if by == "group:*" {
        others.extend(
            all.iter()
                .filter(|(_, of)| *of != group)
                .map(|(_, of)| format!("group:{of}")),
        );
        others.extend(CLASSES.map(|class| format!("class:{class}")));
    }
    // the rest of its group one by one, unless it was the group that was asked about, or the role has that beside everything
    let its_group = format!("group:{group}");
    if resource != its_group && (by == its_group || !has(&its_group)) {
        others.extend(
            all.iter()
                .filter(|(one, of)| *of == group && one != resource)
                .map(|(one, _)| one.clone()),
        );
    }
    let (stays, give): (Vec<String>, Vec<String>) = others.into_iter().partition(|one| has(one));
    let mut instead: Vec<String> = give
        .iter()
        .map(|one| {
            let mut right = whole.as_object().cloned().unwrap_or_default();
            if one.starts_with("class:") {
                right.retain(|name, _| name == "scope");
            }
            // a limit on an amount is refused where no money moves
            let moving = catalogue.moving(|name, group| ledger_control::names(one, name, group));
            if moving.is_empty()
                && let Some(limits) = right.get_mut("limits").and_then(Value::as_object_mut)
            {
                limits.retain(|name, _| name != "amount_minor" && name != "currency");
            }
            ledger_control::permissions::line(role, one, Some(&right))
        })
        .collect();
    for gone in [by, resource] {
        instead.push(ledger_control::permissions::line(role, gone, None));
    }
    Ok(Way { instead, stays })
}

/// A role's rights add up: a command taken away from a role that holds its group is still the role's. Where that was all it had, nothing
/// would change: refused, naming the group, with the way. Where the command `had_its_own` permission beside the group, that one goes, as it
/// may have given more, and the same is said as a warning (M8).
async fn still_by_group(
    step: &mut Step<'_>,
    inputs: &Value,
    held: &[ledger_control::Scoped],
    had_its_own: bool,
) -> Result<Option<Value>, ErrorBody> {
    let role = inputs["role"].as_str().unwrap_or_default();
    let resource = inputs["resource"].as_str().unwrap_or_default();
    let Some((group, by)) = held_by(step.modules.catalogue(), resource, held) else {
        return Ok(None);
    };
    let Way { instead, stays } = way(step, role, resource, (group, by), held).await?;
    let named = resource.split_once(':').map_or(resource, |(_, name)| name);
    let own = if stays.is_empty() {
        String::new()
    } else {
        format!(
            " What {role} has by itself stays as it is: {}.",
            stays.join(", ")
        )
    };
    let how = format!(
        "nothing can be taken out of a group. Give the rest of it one by one, then take the group away: the commands stand under \
         `instead`, to be run in their order.{own} What a later version adds to the group, {role} won't get by itself"
    );
    if had_its_own {
        return Ok(Some(json!({
            "warning": "permission.still-by-group",
            "message": format!(
                "{role}'s own permission {named} is gone, and {role} still has {named} as {by} gives it: {how}"
            ),
            "group": by,
            "instead": instead,
            "stays": stays,
        })));
    }
    Err(ErrorBody::new(
        ledger_api::ErrorCode::Refused,
        format!("{role} would still have {named}: it holds {by}, and {how}"),
    )
    .with_rule("permission.by-group", "access")
    .with_fact("group", by)
    .with_fact("instead", instead)
    .with_fact("stays", stays))
}

/// Whether somebody took away the group that the permission is of, or everything, from this role: then one that isn't there by its own
/// name was the role's, and taking it away by name says so in the history. Asked only where the role holds neither.
async fn gone_with_its_group(
    step: &mut Step<'_>,
    role: &str,
    resource: &str,
) -> Result<bool, ErrorBody> {
    let catalogue = step.modules.catalogue();
    let name = resource.split_once(':').map_or("", |(_, name)| name);
    let known = catalogue.command(name).is_some() || catalogue.read(name).is_some();
    if !known && !resource.starts_with("group:") {
        return Ok(false);
    }
    let wider = [
        "group:*".to_string(),
        format!("group:{}", catalogue.group(name)),
    ];
    sqlx::query_scalar(
        "select exists (select 1 from kernel.event e \
          where e.business_id = $1::uuid and e.command = 'permission.set' and e.result ->> 'role' = $2 \
            and e.result ->> 'resource' = any ($3) and e.result ->> 'resource' <> $4)",
    )
    .bind(step.business)
    .bind(role)
    .bind(&wider[..])
    .bind(resource)
    .fetch_one(&mut **step.tx)
    .await
    .map_err(database)
}

/// A person's roles add up too: who holds this role, and still may by another one. Said, not refused (M8).
async fn still_by_another_role(
    step: &mut Step<'_>,
    role: &str,
    resource: &str,
) -> Result<Option<Value>, ErrorBody> {
    let found: Vec<(String, String, String)> = sqlx::query_as(
        "select distinct a.code, g.role_code, p.resource \
           from control.role_grant mine \
           join control.role_grant g on g.business_id = mine.business_id and g.actor_id = mine.actor_id \
                and g.role_code <> mine.role_code and g.revoked_at is null \
                and coalesce(g.valid_to > pg_catalog.clock_timestamp(), true) \
           join control.permission p on p.business_id = g.business_id and p.role_code = g.role_code \
           join foundation.actor a on a.business_id = g.business_id and a.id = g.actor_id \
          where mine.business_id = $1::uuid and mine.role_code = $2 and mine.revoked_at is null \
            and coalesce(mine.valid_to > pg_catalog.clock_timestamp(), true) \
          order by a.code, g.role_code",
    )
    .bind(step.business)
    .bind(role)
    .fetch_all(&mut **step.tx)
    .await
    .map_err(database)?;
    let catalogue = step.modules.catalogue();
    let (kind, named) = resource.split_once(':').unwrap_or(("", resource));
    let gives = |held: &str| {
        held == resource
            || held == "group:*"
            || (matches!(kind, "command" | "read")
                && ledger_control::names(held, named, catalogue.group(named)))
    };
    let mut who: Vec<Value> = found
        .iter()
        .filter(|(_, _, held)| gives(held))
        .map(|(actor, other, _)| json!({"actor": actor, "role": other}))
        .collect();
    who.dedup();
    if who.is_empty() {
        return Ok(None);
    }
    let said: Vec<String> = who
        .iter()
        .map(|one| {
            let word = |name: &str| one[name].as_str().unwrap_or_default();
            format!("{} as {}", word("actor"), word("role"))
        })
        .collect();
    Ok(Some(json!({
        "warning": "permission.by-another-role",
        "message": format!("who holds another role too may still have {resource} by it: {}", said.join(", ")),
        "who": who,
    })))
}

/// The other side of it, a permission beside its group's, each said and not refused, as the group may be the next to go (M8):
/// - inputs narrowed on a command, or that it is only proposed, do nothing while the role holds its group without;
/// - a limit does hold, as far as the command's own permission reaches; where only the group reaches, the group's counts;
/// - one that reaches further than its group gives the command in every shop: mostly a `--scope` that was left out.
async fn beside_its_group(
    step: &mut Step<'_>,
    inputs: &Value,
    held: &[ledger_control::Scoped],
) -> Result<Vec<Value>, ErrorBody> {
    let role = inputs["role"].as_str().unwrap_or_default();
    let resource = inputs["resource"].as_str().unwrap_or_default();
    let Some((_, by)) = held_by(step.modules.catalogue(), resource, held) else {
        return Ok(Vec::new());
    };
    let whole = as_it_stands(step, role, by).await?;
    let narrows = |name: &str| {
        !matches!(&inputs[name], Value::Null | Value::Bool(false)) && whole[name].is_null()
    };
    // `own` limits what is read; a command runs everywhere with it
    let everywhere = |scope: &Value| match scope.as_str() {
        None | Some("all") => true,
        Some("own") => !resource.starts_with("read:"),
        _ => false,
    };
    let (its, ours) = (everywhere(&whole["scope"]), everywhere(&inputs["scope"]));
    let mut found = Vec::new();
    if narrows("allowed_inputs") || narrows("propose") {
        found.push(json!({
            "warning": "permission.lifted-by-group",
            "message": format!(
                "{role} holds {by} too, without that, and permissions add up: which inputs, and proposing only, do nothing while the group is \
                 there. First give {role} the rest of the group one by one, then take the group away: tql permission set --role {role} \
                 --resource '{by}' --remove true"
            ),
        }));
    }
    if narrows("limits") && its && !ours {
        found.push(json!({
            "warning": "permission.limit-reaches-less",
            "message": format!(
                "the limit holds in the shops of who has the role {role}; elsewhere {by} counts, without it. For every shop: the same \
                 with --scope all"
            ),
        }));
    }
    if ours && !its {
        let scope = whole["scope"].as_str().unwrap_or("unit");
        let mut right = inputs.as_object().cloned().unwrap_or_default();
        right.insert("scope".into(), json!(scope));
        found.push(json!({
            "warning": "permission.wider-than-its-group",
            "message": format!(
                "{role} has {} in every shop by this, while {by} reaches their own only. If that isn't meant, give it as the group is",
                resource.split_once(':').map_or(resource, |(_, name)| name)
            ),
            "instead": [ledger_control::permissions::line(role, resource, Some(&right))],
        }));
    }
    Ok(found)
}

/// `permission.set`: the permission set or taken away; the reply warns when the role then sees more documents than its
/// permissions on documents say (M8).
pub(super) struct SetPermission;

impl Handler for SetPermission {
    fn info(&self) -> CommandInfo {
        info_permission_set()
    }

    fn group(&self) -> &'static str {
        GROUP
    }

    fn execute<'a>(&'a self, mut step: Step<'a>, inputs: &'a Value) -> Boxed<'a, Done> {
        Box::pin(async move {
            let holds_for = limit_holds_for(inputs, step.modules.catalogue())?;
            let there: bool = sqlx::query_scalar(
                "select exists (select 1 from control.permission \
                  where business_id = $1::uuid and role_code = $2 and resource = $3)",
            )
            .bind(step.business)
            .bind(inputs["role"].as_str())
            .bind(inputs["resource"].as_str())
            .fetch_one(&mut **step.tx)
            .await
            .map_err(database)?;
            let mut result =
                kernel_call(step.tx, "select control.set_permission($1)", inputs.clone()).await?;
            if let Some(holds_for) = holds_for {
                result["amount_limit_on"] = json!(holds_for);
            }
            let held: Vec<ledger_control::Scoped> = sqlx::query_as(
                "select resource, scope_kind from control.permission \
                  where business_id = $1::uuid and role_code = $2 order by resource",
            )
            .bind(step.business)
            .bind(inputs["role"].as_str())
            .fetch_all(&mut **step.tx)
            .await
            .map_err(database)?;
            let removed = inputs["remove"] == json!(true);
            let role = inputs["role"].as_str().unwrap_or_default();
            let resource = inputs["resource"].as_str().unwrap_or_default();
            let mut done = Done::of(result);
            if removed && !asked_by_installer(step.tx).await? {
                done.warnings
                    .extend(still_by_group(&mut step, inputs, &held, there).await?);
                done.warnings
                    .extend(still_by_another_role(&mut step, role, resource).await?);
            }
            if !removed && !asked_by_installer(step.tx).await? {
                done.warnings
                    .extend(beside_its_group(&mut step, inputs, &held).await?);
            }
            if removed && !there && !gone_with_its_group(&mut step, role, resource).await? {
                done.warnings.push(json!({
                    "warning": "permission.not-there",
                    "message": format!(
                        "{role} had no permission {resource}: nothing was taken away"
                    ),
                }));
            }
            let group_of = |command: &str| step.modules.catalogue().group(command);
            if let Some((wide, narrow)) = ledger_control::widened_sight(&held, &group_of) {
                done.warnings.push(json!({
                    "warning": "permission.widens-sight",
                    "message": format!(
                        "{} with the scope {} lets {} see documents past {} at {}: a role sees as far as the widest of \
                         its read permissions. Items, parties and settings are all read at any scope",
                        wide.0,
                        wide.1,
                        inputs["role"].as_str().unwrap_or_default(),
                        narrow.0,
                        narrow.1,
                    ),
                }));
            }
            Ok(done)
        })
    }
}

pub(super) fn role_grant() -> Call {
    Call::new(info_role_grant, GROUP, "select control.grant_role($1)").warning_by(NO_UNIT)
}

/// A role that works in units, granted without one, works nowhere (M8): said with the units there are. Not a refusal: a
/// role may also hold what needs no unit. $1 is the business, $2 the inputs.
const NO_UNIT: &str = "\
    with open as (select u.code, u.path from foundation.org_unit u where u.business_id = $1::uuid and u.status = 'open'), \
    shown as (select o.code, o.path from open o order by o.path limit 20), \
    scoped as (select count(*) filter (where p.scope_kind in ('unit', 'location')) as inside, \
                      count(*) filter (where p.scope_kind not in ('unit', 'location')) as anywhere \
                 from control.permission p where p.business_id = $1::uuid and p.role_code = $2 ->> 'role') \
    select case when scoped.inside > 0 and jsonb_array_length(coalesce($2 -> 'units', '[]'::jsonb)) = 0 then \
      jsonb_build_object( \
        'warning', 'grant.no-unit', \
        'units', (select jsonb_agg(s.code order by s.path) from shown s), \
        'message', format('%s works in units, and none is given: by this grant %s may do %s; grant it with --units and one or \
more of: %s%s', \
          $2 ->> 'role', $2 ->> 'actor', \
          case when scoped.anywhere > 0 then 'only what needs no unit' else 'nothing yet' end, \
          (select string_agg(s.code, ', ' order by s.path) from shown s), \
          case when (select count(*) from open) > 20 then ', and others (tql unit list)' else '' end)) end \
      from scoped";

pub(super) fn role_revoke() -> Call {
    Call::new(info_role_revoke, GROUP, "select control.revoke_grant($1)")
}

fn info_actor_add() -> CommandInfo {
    CommandInfo {
        name: "actor.add".into(),
        summary: "Add an actor: a person, or an agent that works for one person".into(),
        inputs: vec![
            code(
                "code",
                true,
                "The actor's code: lower-case letters, digits and dashes",
            ),
            InputSpec::new("kind", InputKind::Choice, true, "A person, or an agent")
                .choices(&["person", "agent"]),
            text("display_name", false, "The name people know it by"),
            code("for", false, "For an agent: the person it works for"),
        ],
    }
}

fn info_actor_disable() -> CommandInfo {
    CommandInfo {
        name: "actor.disable".into(),
        summary: "Disable an actor: its credentials stop working; its history stays".into(),
        inputs: vec![code("actor", true, "The actor's code")],
    }
}

fn info_credential_issue() -> CommandInfo {
    CommandInfo {
        name: "credential.issue".into(),
        summary: "Issue a credential to a person or an agent; it is shown once, in this reply, and kept nowhere"
            .into(),
        inputs: vec![
            code("actor", true, "Who it signs in"),
            text("label", false, "What it is for, such as the shop's till"),
            InputSpec::new("expires_at", InputKind::Time, false, "When it stops working; never when not given"),
        ],
    }
}

fn info_credential_connect() -> CommandInfo {
    CommandInfo {
        name: "credential.connect".into(),
        summary: "Make a key for your own agent: only a person, only for an agent that works for them; shown once, \
                  in this reply, and kept nowhere"
            .into(),
        inputs: vec![
            code(
                "agent",
                false,
                "Which of your agents; not needed when one agent works for you",
            ),
            text("label", false, "What it is for, such as the agent's name"),
        ],
    }
}

fn info_credential_revoke() -> CommandInfo {
    CommandInfo {
        name: "credential.revoke".into(),
        summary: "Revoke a credential: it stops working at once".into(),
        inputs: vec![code(
            "credential",
            true,
            "The credential's id, as credential.issue gave it",
        )],
    }
}

fn info_role_add() -> CommandInfo {
    CommandInfo {
        name: "role.add".into(),
        summary: "Add a role of the business's own".into(),
        inputs: vec![
            code(
                "code",
                true,
                "The role's code: lower-case letters, digits and dashes",
            ),
            text("name", true, "Its name"),
            InputSpec::new(
                "for_kind",
                InputKind::Choice,
                false,
                "Who may hold it; any when not given",
            )
            .choices(&["person", "agent", "any"]),
        ],
    }
}

fn info_permission_set() -> CommandInfo {
    CommandInfo {
        name: "permission.set".into(),
        summary: "Give a role a permission, or take it away; the built-in owner and job roles do not change".into(),
        inputs: vec![
            code("role", true, "The role's code"),
            text("resource", true, "command:<name>, read:<name>, group:<name> or group:*"),
            InputSpec::new("scope", InputKind::Choice, false, "Where it holds; all when not given")
                .choices(&["all", "unit", "location", "own"]),
            InputSpec::new("allowed_inputs", InputKind::Pairs, false, "Inputs it narrows, each to the words allowed, separated by commas"),
            InputSpec::new(
                "limits",
                InputKind::Pairs,
                false,
                "amount_minor with currency, quantity, per_day: the most one command moves, and how many a day",
            ),
            InputSpec::new("remove", InputKind::Flag, false, "Take the permission away"),
            InputSpec::new(
                "propose",
                InputKind::Flag,
                false,
                "It only proposes: what it allows is held for a person who may run it",
            ),
        ],
    }
}

fn info_role_grant() -> CommandInfo {
    CommandInfo {
        name: "role.grant".into(),
        summary: "Grant a role to an actor, at units, between two times".into(),
        inputs: vec![
            code("actor", true, "Who holds it"),
            code("role", true, "The role"),
            InputSpec::new(
                "units",
                InputKind::Codes,
                false,
                "The units it holds at; each covers everything under it",
            ),
            InputSpec::new(
                "valid_from",
                InputKind::Time,
                false,
                "From when; now when not given",
            ),
            InputSpec::new(
                "valid_to",
                InputKind::Time,
                false,
                "Until when; for good when not given",
            ),
        ],
    }
}

fn info_role_revoke() -> CommandInfo {
    CommandInfo {
        name: "role.revoke".into(),
        summary: "Revoke a grant; it stops at once. The built-in grants stay".into(),
        inputs: vec![code("grant", true, "The grant's id, as role.grant gave it")],
    }
}
