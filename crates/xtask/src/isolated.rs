//! What the live check and the replay dump share: a folder of their own instead of the user's, and the parse worker.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use chrono::NaiveDateTime;

use baras_core::log_folder::parse_log_filename;
use baras_core::worker::ParseWorkerOutput;
use baras_engine::AreaLoader;
use baras_engine::dsl::{build_area_index, load_area_definitions};
use baras_engine::timers::TimerPreferences;

pub type Error = Box<dyn std::error::Error>;

/// Under `~/.cache/baras-engine/<kind>/`, removed when dropped
pub struct Workspace {
    dir: PathBuf,
}

impl Workspace {
    /// Points every BARAS file at the new folder. Call it first: it changes the environment.
    pub fn new(kind: &str) -> Result<Self, Error> {
        let home = std::env::var_os("HOME").ok_or("HOME is not set")?;
        let parent = PathBuf::from(home).join(".cache/baras-engine").join(kind);
        std::fs::create_dir_all(&parent)?;
        let id = std::process::id();
        let dir = (0..1000)
            .map(|n| parent.join(format!("{id}-{n}")))
            .find(|dir| std::fs::create_dir(dir).is_ok())
            .ok_or("no free folder for this run")?;
        let config = dir.join("cfg");
        std::fs::create_dir(&config)?;
        // SAFETY: nothing has started a thread yet
        unsafe {
            std::env::set_var("BARAS_CONFIG_DIR", &config);
            std::env::remove_var("BARAS_ENVIRONMENT");
            std::env::remove_var("BARAS_LOG_PATH");
            std::env::set_var("TZ", "UTC");
        }
        Ok(Self { dir })
    }

    pub fn path(&self) -> &Path {
        &self.dir
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Holds `effects/` and `encounters/`
pub fn definitions_root(given: Option<&Path>) -> PathBuf {
    given
        .map(Path::to_path_buf)
        .unwrap_or_else(|| repo_root().join("definitions"))
}

pub fn started_at(log: &Path) -> Result<NaiveDateTime, Error> {
    log.file_name()
        .and_then(|f| f.to_str())
        .and_then(parse_log_filename)
        .map(|(_, at)| at)
        .ok_or_else(|| format!("no date in the name of {}", log.display()).into())
}

/// Output of an earlier run is never mixed with this one's
pub fn new_output_dir(out: &Path) -> Result<(), Error> {
    std::fs::create_dir_all(out)?;
    let used = std::fs::read_dir(out)?.flatten().any(|e| {
        let path = e.path();
        path.extension().is_some_and(|x| x == "parquet" || x == "json")
    });
    match used {
        true => Err(format!("{} already holds a run", out.display()).into()),
        false => Ok(()),
    }
}

/// As the app's, with dynamic timers on
pub fn definition_loader(definitions: &Path) -> Result<Box<AreaLoader>, Error> {
    let area_index = build_area_index(&definitions.join("encounters"))?;
    let user_dir = baras_core::paths::user_encounters_dir();
    Ok(Box::new(move |area_id: i64| {
        let mut defs = load_area_definitions(&area_index, area_id, user_dir.as_deref())?;
        if let Some(path) = baras_core::paths::timer_preferences_file()
            && let Ok(prefs) = TimerPreferences::load(&path)
        {
            prefs.apply_switches(&mut defs.bosses);
        }
        Some(defs)
    }))
}

/// Beside this program unless given
pub fn worker_binary(given: Option<PathBuf>) -> Result<PathBuf, Error> {
    let worker = match given {
        Some(worker) => worker,
        None => std::env::current_exe()?.with_file_name("baras-parse-worker"),
    };
    match worker.is_file() {
        true => Ok(worker),
        false => Err(format!("no parse worker at {}: build it or pass --worker", worker.display()).into()),
    }
}

/// `history::run_worker`
pub fn run_worker(
    worker: &Path,
    log: &Path,
    out_dir: &Path,
    definitions: &Path,
    flags: &[&str],
) -> Result<ParseWorkerOutput, Error> {
    let output = Command::new(worker)
        .arg(log)
        .arg("session")
        .arg(out_dir)
        .arg(definitions.join("encounters"))
        .args(flags)
        .stdin(Stdio::null())
        .output()?;
    if !output.status.success() {
        return Err(format!("the parse worker failed: {}", String::from_utf8_lossy(&output.stderr)).into());
    }
    Ok(serde_json::from_slice(&output.stdout)?)
}
