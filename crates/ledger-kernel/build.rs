//! The migrations are built into the program by `sqlx::migrate!`. Cargo does not know that, so without this a new
//! migration file left the program built with the old set until something else changed (found in M5, task 1b).
fn main() {
    println!("cargo:rerun-if-changed=../../migrations");
    // the test modules' migrations (M8, task 2c), embedded the same way by tests/module_seam.rs
    println!("cargo:rerun-if-changed=tests/modules");
}
