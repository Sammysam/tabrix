// sqlx::migrate! embeds migrations/sqlite and migrations/directory at compile time; rebuild when
// a file is added or changed there, otherwise a new migration would silently be missing.
fn main() {
    println!("cargo:rerun-if-changed=../../migrations/sqlite");
    println!("cargo:rerun-if-changed=../../migrations/directory");
}
