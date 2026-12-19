//! The migrations are built into the module by `sqlx::migrate!`, as the kernel's are: without this a new migration file
//! would leave it built with the old set.
fn main() {
    println!("cargo:rerun-if-changed=migrations");
}
