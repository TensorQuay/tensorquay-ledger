//! The domain modules this program carries (milestone M8, task 2c; design `m8-shop-track.md`, section 17.2.6): the only
//! place they are named. Each is behind its feature, all three by default; DEP-003 builds ledgerd with each alone and
//! with none.

use ledger_gate::module::{Module, Modules};
use std::sync::{Arc, OnceLock};

/// Why a build's modules cannot be wired: the words `ledgerd` says and the code it exits with. Nothing is half-wired.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unwired {
    pub words: String,
    pub code: u8,
}

/// A list of modules, checked among themselves and against the core (MOD-001): the modules, or what `ledgerd` says
/// when two claim one thing, and exit 1.
pub fn checked(list: Vec<Box<dyn Module>>) -> Result<Arc<Modules>, Unwired> {
    Modules::new(list).map(Arc::new).map_err(|why| Unwired {
        words: format!("the modules do not fit together: {why}"),
        code: 1,
    })
}

/// The modules of this build, by their features, checked once.
/// One push a module, each under its feature (DEP-003 builds each alone): not one `vec![]`.
#[allow(clippy::vec_init_then_push)]
pub fn wired() -> Result<Arc<Modules>, Unwired> {
    static WIRED: OnceLock<Result<Arc<Modules>, Unwired>> = OnceLock::new();
    WIRED
        .get_or_init(|| {
            #[allow(unused_mut)]
            let mut list: Vec<Box<dyn Module>> = Vec::new();
            #[cfg(feature = "mod-customers")]
            list.push(Box::new(ledger_mod_customers::Customers));
            #[cfg(feature = "mod-sales")]
            list.push(Box::new(ledger_mod_sales::Sales));
            #[cfg(feature = "mod-stock")]
            list.push(Box::new(ledger_mod_stock::Stock));
            checked(list)
        })
        .clone()
}

/// The kinds of job of this build: the core's, then its modules', modules by name.
pub fn job_kinds() -> Result<Vec<&'static str>, Unwired> {
    let modules = wired()?;
    Ok(ledger_gate::jobs::CORE_JOB_KINDS
        .into_iter()
        .chain(modules.job_kinds())
        .collect())
}

/// The gate of a business with this build's modules wired.
pub fn wire(gate: ledger_gate::Gate) -> Result<ledger_gate::Gate, String> {
    Ok(gate.with_modules(wired().map_err(|unwired| unwired.words)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A test module that registers one kind of task.
    struct Claims(&'static str, &'static str);

    impl Module for Claims {
        fn name(&self) -> &'static str {
            self.0
        }

        fn version(&self) -> &'static str {
            "1"
        }

        fn domain_pack(&self) -> &'static str {
            ""
        }

        fn task_kinds(&self) -> Vec<&'static str> {
            vec![self.1]
        }
    }

    /// MOD-001 at start-up: two modules claiming one thing stop `ledgerd` with words naming both, exit 1.
    #[test]
    fn two_modules_claiming_one_thing_stop_ledgerd() {
        let unwired = checked(vec![
            Box::new(Claims("alpha", "alpha.check")),
            Box::new(Claims("beta", "alpha.check")),
        ])
        .err()
        .expect("refused");
        assert_eq!(
            unwired,
            Unwired {
                words: "the modules do not fit together: the task kind alpha.check is claimed by alpha and by beta"
                    .into(),
                code: 1,
            }
        );
        assert!(checked(vec![Box::new(Claims("alpha", "alpha.check"))]).is_ok());
    }
}
