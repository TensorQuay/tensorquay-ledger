//! The test modules' migrations are built into the tests by `sqlx::migrate!` (M8, task 2c). Cargo does not know that,
//! so without this a changed migration file would leave the tests built with the old one.
fn main() {
    println!("cargo:rerun-if-changed=tests/modules");
}
