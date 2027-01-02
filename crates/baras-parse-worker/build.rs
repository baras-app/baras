include!("build_id.rs");

fn main() {
    emit_dev_build_id(&std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../.."));
}
