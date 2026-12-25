//! The cache of principals (milestone M4, task 2; `docs/design/m4-gate-tql.md`, section 6.3).
//!
//! Two things are kept, each with the access epoch it was made under, and used only while the epoch is still that
//! number: every change to access, to an actor, a credential or the organisation tree raises it in the same
//! transaction, so a revoke takes effect on the very next request.
//!
//! - **Credentials**, by their id: whom one signs in, its expiry, and a digest of its secret (never the secret). A
//!   request with the same id and a secret of the same digest, before the expiry, by the database's clock, is signed in
//!   without asking the database to check it again. Anything else is asked, and a refusal is logged as before.
//! - **Holdings**, by actor and person: every permission of their grants, with the grants' dates. The dates are checked
//!   against the database's clock on each request, so a grant that starts or ends needs no change of the epoch.
//!
//! At most `MOST` entries of each kind; the one used longest ago goes first.

use ledger_control::{Holdings, Principal};
use std::collections::HashMap;
use std::sync::Arc;

/// The most entries of each kind.
const MOST: usize = 1000;

/// How the cache has served: for tests, and for the service's own report.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CacheStats {
    /// Credentials kept.
    pub entries: usize,
    /// Sign-ins served from the cache.
    pub hits: u64,
    /// Sign-ins that asked the database.
    pub misses: u64,
    /// Holdings served from the cache.
    pub holdings_hits: u64,
    /// Holdings read from the database.
    pub holdings_misses: u64,
}

struct Signed {
    epoch: i64,
    digest: Vec<u8>,
    principal: Principal,
    /// Microseconds since 1970, by the database's clock.
    expires: Option<i64>,
    used: u64,
}

struct Held {
    epoch: i64,
    holdings: Arc<Holdings>,
    used: u64,
}

#[derive(Default)]
pub(crate) struct Cache {
    credentials: HashMap<String, Signed>,
    holdings: HashMap<(String, Option<String>), Held>,
    tick: u64,
    stats: CacheStats,
    /// The hour (since 1970) in which each key was last seen to be used here: written down once an hour, not at each use.
    used: HashMap<String, i64>,
}

impl Cache {
    /// Whether this is a key's first use in this hour, by the database's clock (microseconds since 1970). Only keys that
    /// were verified are asked about, so there are no more entries than keys.
    pub(crate) fn first_use_this_hour(&mut self, id: &str, now: i64) -> bool {
        let hour = now / 3_600_000_000;
        self.used.insert(id.to_ascii_lowercase(), hour) != Some(hour)
    }

    /// A use that could not be written down is as good as not seen: the next one is written.
    pub(crate) fn forget_use(&mut self, id: &str) {
        self.used.remove(&id.to_ascii_lowercase());
    }

    /// The principal of a credential, if it is kept under this epoch with this digest and has not expired.
    pub(crate) fn signed(
        &mut self,
        id: &str,
        digest: &[u8],
        epoch: i64,
        now: i64,
    ) -> Option<Principal> {
        self.tick += 1;
        let tick = self.tick;
        let found = self.credentials.get_mut(id).filter(|signed| {
            signed.epoch == epoch
                && signed.digest == digest
                && signed.expires.is_none_or(|expires| expires > now)
        });
        match found {
            Some(signed) => {
                signed.used = tick;
                self.stats.hits += 1;
                Some(signed.principal.clone())
            }
            None => {
                self.stats.misses += 1;
                None
            }
        }
    }

    /// Keep a credential that the database has just signed in, under the epoch read before it was asked.
    pub(crate) fn sign(
        &mut self,
        id: &str,
        digest: Vec<u8>,
        epoch: i64,
        principal: Principal,
        expires: Option<i64>,
    ) {
        if !self.credentials.contains_key(id)
            && self.credentials.len() >= MOST
            && let Some(oldest) = self
                .credentials
                .iter()
                .min_by_key(|(_, signed)| signed.used)
                .map(|(id, _)| id.clone())
        {
            self.credentials.remove(&oldest);
        }
        self.tick += 1;
        self.credentials.insert(
            id.to_string(),
            Signed {
                epoch,
                digest,
                principal,
                expires,
                used: self.tick,
            },
        );
    }

    /// What a principal holds, if it is kept under this epoch.
    pub(crate) fn held(&mut self, principal: &Principal, epoch: i64) -> Option<Arc<Holdings>> {
        self.tick += 1;
        let tick = self.tick;
        let key = (principal.actor.clone(), principal.on_behalf_of.clone());
        match self
            .holdings
            .get_mut(&key)
            .filter(|held| held.epoch == epoch)
        {
            Some(held) => {
                held.used = tick;
                self.stats.holdings_hits += 1;
                Some(held.holdings.clone())
            }
            None => {
                self.stats.holdings_misses += 1;
                None
            }
        }
    }

    /// Keep what a principal holds, under the epoch read before it was loaded.
    pub(crate) fn hold(&mut self, principal: &Principal, epoch: i64, holdings: Arc<Holdings>) {
        let key = (principal.actor.clone(), principal.on_behalf_of.clone());
        if !self.holdings.contains_key(&key)
            && self.holdings.len() >= MOST
            && let Some(oldest) = self
                .holdings
                .iter()
                .min_by_key(|(_, held)| held.used)
                .map(|(key, _)| key.clone())
        {
            self.holdings.remove(&oldest);
        }
        self.tick += 1;
        self.holdings.insert(
            key,
            Held {
                epoch,
                holdings,
                used: self.tick,
            },
        );
    }

    pub(crate) fn stats(&self) -> CacheStats {
        CacheStats {
            entries: self.credentials.len(),
            ..self.stats
        }
    }
}

#[cfg(test)]
mod uses {
    use super::Cache;

    #[test]
    fn a_use_is_written_once_an_hour_and_again_when_it_failed() {
        let (mut cache, hour) = (Cache::default(), 3_600_000_000);
        assert!(cache.first_use_this_hour("ab", hour));
        assert!(!cache.first_use_this_hour("AB", hour + 1), "the same key");
        cache.forget_use("ab");
        assert!(cache.first_use_this_hour("ab", hour + 2));
        assert!(cache.first_use_this_hour("ab", 2 * hour));
    }
}
