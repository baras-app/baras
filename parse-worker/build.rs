include!("build_id.rs");

fn main() {
    let manifest = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    emit_dev_build_id(manifest.parent().unwrap());
}
