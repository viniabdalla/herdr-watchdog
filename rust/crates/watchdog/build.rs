#[path = "src/template_digest.rs"]
mod template_digest;

fn main() {
    let templates =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../docs/templates");
    // Directory tracking includes added and removed templates, not only edits.
    println!("cargo:rerun-if-changed={}", templates.display());
    let digest =
        template_digest::digest(&templates).expect("read Watchdog templates at build time");
    println!("cargo:rustc-env=WATCHDOG_TEMPLATE_DIGEST={digest}");
}
