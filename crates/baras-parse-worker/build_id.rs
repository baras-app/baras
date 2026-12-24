// `include!`d by the worker's and the app's build scripts. Debug only: hash of the sources the
// worker's parsing depends on, so the app can tell a worker built from the same code.

/// Paths from the workspace root
const DEV_BUILD_INPUTS: &[&str] = &[
    "Cargo.lock",
    "assets/game-data",
    "crates/baras-engine/Cargo.toml",
    "crates/baras-engine/build.rs",
    "crates/baras-engine/src",
    "crates/baras-analysis/Cargo.toml",
    "crates/baras-analysis/src",
    "crates/baras-core/Cargo.toml",
    "crates/baras-core/src",
    "crates/baras-types/Cargo.toml",
    "crates/baras-types/src",
    "crates/baras-parse-worker/Cargo.toml",
    "crates/baras-parse-worker/build_id.rs",
    "crates/baras-parse-worker/src",
];

fn emit_dev_build_id(workspace: &std::path::Path) {
    use std::hash::Hasher;
    if std::env::var("PROFILE").as_deref() != Ok("debug") {
        return;
    }
    fn collect(path: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        if path.is_dir() {
            for entry in std::fs::read_dir(path).into_iter().flatten().flatten() {
                collect(&entry.path(), out);
            }
        } else if path.is_file() {
            out.push(path.to_path_buf());
        }
    }
    let mut files = Vec::new();
    for input in DEV_BUILD_INPUTS {
        let path = workspace.join(input);
        assert!(path.exists(), "{} is gone: update DEV_BUILD_INPUTS", path.display());
        println!("cargo:rerun-if-changed={}", path.display());
        collect(&path, &mut files);
    }
    files.sort();
    // fixed-key SipHash: the same rustc builds both scripts, so the same sources give the same id
    let mut hasher = std::hash::DefaultHasher::new();
    for file in files {
        hasher.write(file.strip_prefix(workspace).unwrap_or(&file).to_string_lossy().as_bytes());
        hasher.write(&std::fs::read(&file).unwrap_or_default());
    }
    println!("cargo:rustc-env=BARAS_DEV_BUILD_ID={:016x}", hasher.finish());
}
