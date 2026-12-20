//! Pack definitions shared by the customer commands in this process (section 19.2.7).
//! Consent and the decision to contact someone always come from the command's transaction.

use ledger_api::{ErrorBody, ErrorCode};
use ledger_gate::module::{Step, database};
use std::collections::BTreeMap;
use std::sync::{Arc, RwLock};

#[derive(Default)]
pub(crate) struct Packs(RwLock<BTreeMap<String, Arc<Definitions>>>);

#[derive(PartialEq, sqlx::FromRow)]
struct Pack {
    code: String,
    version: String,
    state: String,
    finished: Option<String>,
    epoch: i64,
    today: String,
}

pub(crate) struct Definitions {
    stamp: Vec<Pack>,
    pub(crate) registry_days: Option<String>,
    channels: BTreeMap<String, bool>, // phone
    reasons: BTreeMap<String, bool>,  // service
}

impl Packs {
    pub(crate) async fn for_business(
        &self,
        step: &mut Step<'_>,
    ) -> Result<Arc<Definitions>, ErrorBody> {
        // A reinstall can have the same version. Its finishing event distinguishes it
        // from the earlier installation, even when another service did all the work.
        let stamp = sqlx::query_as::<_, Pack>(
            "select p.code, p.version, p.state, p.finished_event_id::text as finished,
                    coalesce(e.value, 0) as epoch, (now() at time zone b.time_zone)::date::text as today
               from control.pack p join foundation.business b on b.id = p.business_id
               left join control.setting_epoch e on e.business_id = p.business_id
              where p.business_id = $1::uuid and (p.code = 'customers' or p.kind = 'country')
                and p.state <> 'removed' order by p.code",
        )
        .bind(step.business)
        .fetch_all(&mut **step.tx)
        .await
        .map_err(database)?;
        let stable = stamp.iter().any(|pack| pack.code == "customers")
            && stamp
                .iter()
                .all(|pack| pack.state == "installed" && pack.finished.is_some());
        if stable
            && let Some(known) = self
                .0
                .read()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .get(step.business)
            && known.stamp == stamp
        {
            return Ok(Arc::clone(known));
        }

        // A pack in progress can have more definitions at the very next step. Read
        // what is there for this command only, without holding a lock across SQL.
        let channels = sqlx::query_as(
            "select code, phone from mod_customers.channel where business_id = $1::uuid",
        )
        .bind(step.business)
        .fetch_all(&mut **step.tx)
        .await
        .map_err(database)?;
        let reasons = sqlx::query_as(
            "select code, service from mod_customers.contact_reason where business_id = $1::uuid",
        )
        .bind(step.business)
        .fetch_all(&mut **step.tx)
        .await
        .map_err(database)?;
        // The settings epoch sees another service's writes. The business day
        // catches a scheduled value becoming current without another write.
        let registry_days = sqlx::query_scalar(
            "select control.setting_on('customers.registry_valid_days', $1::date) ->> 'value'",
        )
        .bind(stamp.first().map(|p| p.today.as_str()))
        .fetch_one(&mut **step.tx)
        .await
        .map_err(database)?;
        let definitions = Arc::new(Definitions {
            stamp,
            registry_days,
            channels: channels.into_iter().collect(),
            reasons: reasons.into_iter().collect(),
        });
        if stable {
            self.0
                .write()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .insert(step.business.to_owned(), Arc::clone(&definitions));
        }
        Ok(definitions)
    }
}

impl Definitions {
    pub(crate) fn channel(&self, channel: &str) -> Result<(), ErrorBody> {
        if self.channels.contains_key(channel) {
            return Ok(());
        }
        Err(ErrorBody::new(
            ErrorCode::Refused,
            format!("{channel} is not a customer channel here"),
        )
        .with_rule("consent.channel", "kernel")
        .with_fact("channel", channel))
    }

    pub(crate) fn reason(&self, reason: &str) -> Result<(), ErrorBody> {
        if self.reasons.contains_key(reason) {
            return Ok(());
        }
        Err(ErrorBody::new(
            ErrorCode::Refused,
            format!("{reason} is not a contact reason of this business"),
        )
        .with_rule("contact.reason", "kernel")
        .with_fact("reason", reason))
    }
}
