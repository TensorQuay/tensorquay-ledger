//! Customer commands run inside the gate's transaction. SQL enforces consent
//! there, even when another service records a withdrawal.

use crate::cache::{Definitions, Packs};
use ledger_api::ErrorBody;
use ledger_gate::module::{
    Boxed, CommandInfo, Done, Handler, InputKind, InputSpec, ReadSet, Step, Target, core_command,
    database, kernel_call,
};
use serde_json::{Map, Value, json};
use std::sync::Arc;

#[derive(Clone, Copy)]
enum Command {
    Add,
    Consent,
    Note,
    Plan,
    Done,
    Cancel,
}

struct CustomerCommand {
    command: Command,
    packs: Arc<Packs>,
}

pub(crate) fn handlers() -> Vec<Box<dyn Handler>> {
    use Command::*;
    let packs = Arc::new(Packs::default());
    [Add, Consent, Note, Plan, Done, Cancel]
        .into_iter()
        .map(|command| {
            Box::new(CustomerCommand {
                command,
                packs: Arc::clone(&packs),
            }) as Box<dyn Handler>
        })
        .collect()
}

fn party_add() -> &'static dyn Handler {
    core_command("party.add").expect("party.add belongs to the core")
}

fn party() -> InputSpec {
    InputSpec::new("party", InputKind::Code, true, "The party's code")
}

fn channel() -> InputSpec {
    InputSpec::new(
        "channel",
        InputKind::Code,
        true,
        "A channel defined by the customers pack",
    )
}

fn contact() -> InputSpec {
    InputSpec::new("contact", InputKind::Code, true, "The planned contact's id")
}

fn consent_fields() -> Vec<InputSpec> {
    use InputKind::*;
    vec![
        channel(),
        InputSpec::new("status", Choice, true, "What the customer said").choices(&[
            "given",
            "withdrawn",
            "unknown",
        ]),
        InputSpec::new("source", Text, true, "Where the consent was recorded"),
        InputSpec::new(
            "evidence",
            Text,
            false,
            "Personal evidence, required for given consent",
        ),
        InputSpec::new(
            "at",
            Time,
            false,
            "When the customer said it, defaulting to now",
        ),
    ]
}

impl Handler for CustomerCommand {
    /// A new customer is a record, as `party.add` makes one.
    fn dates(&self) -> Option<ledger_gate::module::Dates> {
        matches!(self.command, Command::Add).then_some(ledger_gate::module::Dates::Record)
    }

    fn info(&self) -> CommandInfo {
        use InputKind::*;
        let (name, summary, inputs) = match self.command {
            Command::Add => {
                let mut fields = party_add().info().inputs;
                for field in &mut fields {
                    if field.name == "roles" {
                        field.required = false;
                        field.summary = "Other roles alongside customer".into();
                    }
                }
                fields.push(
                    InputSpec::new("consent", Records, false, "Consent by channel")
                        .fields(consent_fields()),
                );
                (
                    "customer.add",
                    "Add a party as a customer and record consent",
                    fields,
                )
            }
            Command::Consent => {
                let mut fields = vec![party()];
                fields.extend(consent_fields());
                (
                    "consent.record",
                    "Record a customer's consent on a channel",
                    fields,
                )
            }
            Command::Note => (
                "note.add",
                "Add a personal note to a customer",
                vec![
                    party(),
                    InputSpec::new("body", Text, true, "The personal note"),
                ],
            ),
            Command::Plan => (
                "contact.plan",
                "Plan a customer contact and open its task",
                vec![
                    party(),
                    InputSpec::new("due_on", Date, true, "The day the contact is due"),
                    channel(),
                    InputSpec::new(
                        "reason",
                        Code,
                        true,
                        "A reason defined by the customers pack",
                    ),
                    InputSpec::new(
                        "assignee",
                        Code,
                        false,
                        "The person or agent responsible, by default the caller",
                    ),
                    InputSpec::new(
                        "registry_checked_on",
                        Date,
                        false,
                        "When the Do Not Call registry was checked for a phone channel",
                    ),
                ],
            ),
            Command::Done => (
                "contact.done",
                "Check consent again and close the contact",
                vec![
                    contact(),
                    InputSpec::new("note", Text, false, "A personal note on completion"),
                ],
            ),
            Command::Cancel => (
                "contact.cancel",
                "Cancel a planned contact",
                vec![
                    contact(),
                    InputSpec::new("why", Text, true, "The reason for cancelling"),
                ],
            ),
        };
        CommandInfo {
            name: name.into(),
            summary: summary.into(),
            inputs,
        }
    }

    fn group(&self) -> &'static str {
        "customers"
    }

    fn dictionary_target(&self) -> Option<Target> {
        matches!(self.command, Command::Add).then_some(Target::Record {
            record_type: "party",
            adds: true,
        })
    }

    fn reads(&self, inputs: &Value) -> ReadSet {
        let mut reads = ReadSet::default();
        if let Some(code) = inputs["party"].as_str() {
            reads.record("party", code);
        }
        reads
    }

    fn normalize(&self, inputs: &mut Map<String, Value>) {
        // A blank proof means no proof. Give the same consent refusal in both cases.
        self.for_each_consent(inputs, |row| {
            if row
                .get("evidence")
                .and_then(Value::as_str)
                .is_some_and(|s| s.trim().is_empty())
            {
                row.remove("evidence");
            }
        });
    }

    fn recorded(&self, inputs: &Value, result: &Value) -> Value {
        let mut kept = match self.command {
            Command::Add => party_add().recorded(inputs, &result["party"]),
            _ => inputs.clone(),
        };
        if let Some(fields) = kept.as_object_mut() {
            self.for_each_consent(fields, |row| {
                row.remove("evidence");
            });
            match self.command {
                Command::Note => {
                    fields.remove("body");
                }
                Command::Done => {
                    fields.remove("note");
                }
                _ => {}
            }
        }
        kept
    }

    fn execute<'a>(&'a self, mut step: Step<'a>, inputs: &'a Value) -> Boxed<'a, Done> {
        Box::pin(async move {
            let sql = match self.command {
                Command::Add => {
                    let pack = self.packs.for_business(&mut step).await?;
                    return add(step, inputs, &pack).await;
                }
                Command::Consent => {
                    let pack = self.packs.for_business(&mut step).await?;
                    pack.channel(inputs["channel"].as_str().unwrap_or_default())?;
                    "select mod_customers.record_consent($1)"
                }
                Command::Plan | Command::Done => {
                    let pack = self.packs.for_business(&mut step).await?;
                    let sql = if matches!(self.command, Command::Plan) {
                        pack.channel(inputs["channel"].as_str().unwrap_or_default())?;
                        pack.reason(inputs["reason"].as_str().unwrap_or_default())?;
                        "select mod_customers.plan_contact($1, $2)"
                    } else {
                        "select mod_customers.done_contact($1, $2)"
                    };
                    // The lifetime is a setting, never a caller-supplied input.
                    return sqlx::query_scalar(sql)
                        .bind(inputs)
                        .bind(&pack.registry_days)
                        .fetch_one(&mut **step.tx)
                        .await
                        .map(Done::of)
                        .map_err(database);
                }
                Command::Note => "select mod_customers.add_note($1)",
                Command::Cancel => "select mod_customers.cancel_contact($1)",
            };
            kernel_call(step.tx, sql, inputs.clone())
                .await
                .map(Done::of)
        })
    }
}

impl CustomerCommand {
    fn for_each_consent(
        &self,
        inputs: &mut Map<String, Value>,
        f: impl Fn(&mut Map<String, Value>),
    ) {
        match self.command {
            Command::Consent => f(inputs),
            Command::Add => {
                if let Some(rows) = inputs.get_mut("consent").and_then(Value::as_array_mut) {
                    for row in rows.iter_mut().filter_map(Value::as_object_mut) {
                        f(row);
                    }
                }
            }
            _ => {}
        }
    }
}

async fn add(step: Step<'_>, inputs: &Value, pack: &Definitions) -> Result<Done, ErrorBody> {
    let mut fields = inputs.as_object().expect("validated customer").clone();
    let rows = fields.remove("consent").unwrap_or_default();
    let mut roles = fields
        .remove("roles")
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    if !roles.iter().any(|role| role == "customer") {
        roles.push(json!("customer"));
    }
    fields.insert("roles".into(), Value::Array(roles));
    let party = party_add()
        .execute(
            Step {
                tx: &mut *step.tx,
                ..step
            },
            &Value::Object(fields),
        )
        .await?
        .result;
    let mut consent = Map::new();
    if let Value::Array(rows) = rows {
        for mut row in rows {
            pack.channel(row["channel"].as_str().unwrap_or_default())?;
            row["party"] = inputs["code"].clone();
            let entry =
                kernel_call(step.tx, "select mod_customers.record_consent($1)", row).await?;
            consent.insert(
                entry["channel"].as_str().expect("recorded channel").into(),
                json!({"status": entry["now"]}),
            );
        }
    }
    Ok(Done::of(json!({"party":party, "consent":consent})))
}
