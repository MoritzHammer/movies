// Bettet web/ und migrations/ nach jeder Änderung neu ein.
fn main() {
    println!("cargo:rerun-if-changed=web");
    println!("cargo:rerun-if-changed=migrations");
}
