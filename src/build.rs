//! The page is embedded in the program, so a new file in `web/` has to trigger a build.
fn main() {
    println!("cargo:rerun-if-changed=web");
    println!("cargo:rerun-if-changed=src/build.rs");
}
