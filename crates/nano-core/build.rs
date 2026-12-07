// Rebuild when the built-in online database settings change.
fn main() {
    println!("cargo:rerun-if-env-changed=NANO_SUPABASE_URL");
    println!("cargo:rerun-if-env-changed=NANO_SUPABASE_KEY");
}
