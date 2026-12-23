// The migrations are compiled in, and cargo does not notice a new .sql file by itself.
fn main() {
    println!("cargo:rerun-if-changed=migrations");
}
