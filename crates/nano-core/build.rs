//! Rebuild when the compiled-in configuration changes.
//!
//! `option_env!` is read by the compiler, not at run time, so without this
//! Cargo would reuse a cached build and quietly ship an installer still
//! pointing at whatever address was set the first time it was compiled — a
//! failure with no error and nothing to see in the log.

fn main() {
    println!("cargo:rerun-if-env-changed=NANO_DATABASE_URL");
}
