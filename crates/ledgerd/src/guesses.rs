//! A key that guesses (milestone M8): one that tries, one after another, addresses and commands that are not there or that
//! its actor may not use. It is slowed, it alone, and the owner is told. An honest client meets this limit only when
//! something is wrong with it, and then it is as well that somebody hears of it.
//!
//! Different guesses are counted, never the same one again: who guesses tries one thing after another, and who repeats
//! one thing has a fault. A till that asks every ten seconds for a read it may no longer use must go on selling.
//!
//! Counted by the key, never by the address it comes from (a shop's staff share one), and only once its secret was
//! verified: a key's id is no secret, and must not be enough to slow a colleague's. Kept in memory: a restart forgets.

use std::collections::HashMap;
use std::hash::{BuildHasher, RandomState};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// How many different ones within `WITHIN` slow a key, and for how long it then rests.
pub const MOST: usize = 30;
pub const WITHIN: Duration = Duration::from_secs(5 * 60);
pub const REST: Duration = Duration::from_secs(15 * 60);

/// The mark on an answer that was a guess: nothing is there, or it is not the asker's to use. A tool's name goes with it,
/// as every tool has the same address.
#[derive(Debug, Clone)]
pub struct Guess {
    pub tool: Option<String>,
}

#[derive(Default)]
struct Tries {
    /// What was tried, as a short digest (an address may be long), and when last: fewer than `MOST` of them.
    seen: HashMap<u64, Instant>,
    /// Until when it rests, and how many guesses brought it there.
    rest: Option<(Instant, usize)>,
}

#[derive(Default)]
pub struct Guesses {
    keys: Mutex<HashMap<String, Tries>>,
    /// The digest's own secret, new at each start: nobody can choose addresses that count as one.
    digest: RandomState,
}

impl Guesses {
    fn keys(&self) -> MutexGuard<'_, HashMap<String, Tries>> {
        self.keys
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// A guess of a verified key: `what` it tried. The number of different ones, when this one makes the key rest.
    pub fn count(&self, key: &str, what: &str, now: Instant) -> Option<usize> {
        let what = self.digest.hash_one(what);
        let mut keys = self.keys();
        // what is over is forgotten, so there are never more entries than keys that guessed just now
        keys.retain(|_, tries| {
            tries
                .seen
                .retain(|_, last| now.duration_since(*last) < WITHIN);
            !tries.seen.is_empty() || tries.rest.is_some_and(|(until, _)| until > now)
        });
        let tries = keys.entry(key.to_string()).or_default();
        tries.seen.insert(what, now);
        if tries.seen.len() < MOST {
            return None;
        }
        let counted = tries.seen.len();
        tries.seen.clear();
        tries.rest = Some((now + REST, counted));
        Some(counted)
    }

    /// How long a key still rests, if it does, and how many guesses brought it there.
    pub fn rest(&self, key: &str, now: Instant) -> Option<(Duration, usize)> {
        self.keys()
            .get(key)?
            .rest
            .filter(|(until, _)| *until > now)
            .map(|(until, counted)| (until.duration_since(now), counted))
    }

    /// How long a key still rests, if it does.
    pub fn resting(&self, key: &str, now: Instant) -> Option<Duration> {
        self.rest(key, now).map(|(left, _)| left)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(start: Instant, seconds: u64) -> Instant {
        start + Duration::from_secs(seconds)
    }

    #[test]
    fn a_key_rests_after_thirty_within_five_minutes_and_no_other_does() {
        let (guesses, start) = (Guesses::default(), Instant::now());
        for n in 1..MOST {
            let what = format!("GET /{n}");
            assert_eq!(guesses.count("a", &what, after(start, n as u64)), None);
        }
        assert_eq!(guesses.resting("a", after(start, 30)), None);
        let at = after(start, 40);
        assert_eq!(guesses.count("a", "GET /30", at), Some(MOST));
        assert_eq!(guesses.rest("a", at), Some((REST, MOST)));
        assert_eq!(
            guesses.resting("b", at),
            None,
            "the key that guesses, it alone"
        );
        // it rests its time, and then begins at nothing
        let later = at + REST;
        assert_eq!(guesses.resting("a", later), None);
        assert_eq!(guesses.count("a", "GET /31", later), None);
    }

    #[test]
    fn a_slow_client_never_rests() {
        let (guesses, start) = (Guesses::default(), Instant::now());
        // a new one every eleven seconds: twenty-eight within any five minutes
        for n in 0..500u64 {
            let what = format!("GET /{n}");
            assert_eq!(guesses.count("a", &what, after(start, n * 11)), None, "{n}");
        }
    }

    #[test]
    fn the_same_one_again_is_one() {
        let (guesses, start) = (Guesses::default(), Instant::now());
        // twenty-nine things, over and over, ten a second
        for n in 0..5_000u64 {
            let what = format!("GET /{}", n % 29);
            let now = start + Duration::from_millis(n * 100);
            assert_eq!(guesses.count("a", &what, now), None, "{n}");
        }
        let now = after(start, 500);
        assert_eq!(guesses.count("a", "GET /29", now), Some(MOST));
    }
}
