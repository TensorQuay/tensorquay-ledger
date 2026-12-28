//! The business simulator, the answer-key ledger and the suite runner.
//!
//! This crate shares no code with the service: it must be able to disagree
//! with it.

pub mod answer;
pub mod bench;
pub mod calendar;
pub mod case;
pub mod eval;
pub mod platform;
pub mod property;
pub mod replay;
pub mod rng;
pub mod run_world;
pub mod runner;
pub mod valuation;
pub mod world;

/// The version of the simulator, as three numbers separated by dots.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_has_three_numeric_parts() {
        let parts: Vec<&str> = version().split('.').collect();
        assert_eq!(parts.len(), 3);
        assert!(parts.iter().all(|p| p.parse::<u32>().is_ok()));
    }
}
