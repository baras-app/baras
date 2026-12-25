//! The program goes by the version of the app it is released with

const APP_CONFIG: &str = "../../app/src-tauri/tauri.conf.json";

fn main() {
    println!("cargo:rerun-if-changed={APP_CONFIG}");
    let config = std::fs::read_to_string(APP_CONFIG).unwrap_or_else(|e| panic!("{APP_CONFIG}: {e}"));
    let config: serde_json::Value = serde_json::from_str(&config).unwrap_or_else(|e| panic!("{APP_CONFIG}: {e}"));
    let version = config["version"].as_str().expect("a version in tauri.conf.json");
    println!("cargo:rustc-env=BARAS_VERSION={version}");
}
