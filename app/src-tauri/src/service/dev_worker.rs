//! Debug builds only: rebuild the parse worker before each use and refuse one built from other
//! code than the app (`BARAS_DEV_BUILD_ID`, from `parse-worker/build_id.rs`). Release builds never
//! compile this.

use std::path::{Path, PathBuf};
use std::process::Command;

/// `cargo build` the worker (a no-op when current), then check its build id against the app's
pub(super) fn ensure(worker: &Path) -> Result<(), String> {
    let workspace = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let build = Command::new(cargo)
        .args(["build", "-q", "-p", "baras-parse-worker"])
        .current_dir(&workspace)
        .output()
        .map_err(|e| format!("dev parse worker: cargo did not start: {e}"))?;
    if !build.status.success() {
        let err = String::from_utf8_lossy(&build.stderr);
        let tail = err.lines().skip(err.lines().count().saturating_sub(8));
        return Err(format!(
            "dev parse worker failed to build:\n{}",
            tail.collect::<Vec<_>>().join("\n")
        ));
    }
    let out = Command::new(worker)
        .arg("--build-id")
        .output()
        .map_err(|e| format!("dev parse worker {}: {e}", worker.display()))?;
    let worker_id = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let app_id = env!("BARAS_DEV_BUILD_ID");
    if worker_id != app_id {
        return Err(format!(
            "dev parse worker build {worker_id:?} does not match the app build {app_id:?}: the app is older than the source, wait for it to reload"
        ));
    }
    Ok(())
}
