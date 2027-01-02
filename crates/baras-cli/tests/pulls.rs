//! Each log in `test-log-files/pulls` gives the boss timers stored beside it. After a change that is meant,
//! `just pulls-record` stores them again.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

const RECORD: &str = "BARAS_RECORD_PULLS";
/// The logs are not named by the game. Only `start` shows the day
const DATE: &str = "2026-01-26";

fn cli(root: &Path, args: &[&str]) -> Result<String, String> {
    let output = Command::new(env!("CARGO_BIN_EXE_baras-cli"))
        .args(args)
        .args(["--date", DATE, "--definitions"])
        .arg(root.join("definitions"))
        .output()
        .unwrap();
    match output.status.success() {
        true => Ok(String::from_utf8(output.stdout).unwrap()),
        false => Err(String::from_utf8_lossy(&output.stderr).into_owned()),
    }
}

/// Of every boss fight in the log: a reset can split one pull into several
fn timers(root: &Path, log: &Path) -> Result<Value, String> {
    let log = log.to_str().unwrap();
    let mut fights = Vec::new();
    for line in cli(root, &["fights", log])?.lines().skip(1) {
        let number = line.split_whitespace().next().unwrap_or_default();
        match cli(root, &["timers", log, "--fight", number]) {
            Ok(json) => {
                let mut fight: Value = serde_json::from_str(&json).map_err(|e| e.to_string())?;
                // The app's version
                fight.as_object_mut().unwrap().remove("engine_version");
                fights.push(fight);
            }
            Err(e) if e.contains("it is no boss fight") => {}
            Err(e) => return Err(e),
        }
    }
    match fights.is_empty() {
        true => Err("no boss fight in it".to_string()),
        false => Ok(Value::Array(fights)),
    }
}

/// `-` for what was stored, `+` for what is there now
fn differences(stored: &Value, now: &Value) -> Vec<String> {
    let entries = |fights: &Value| -> Vec<String> {
        let fights = fights.as_array().into_iter().flatten().enumerate();
        fights
            .flat_map(|(n, fight)| {
                let fields = fight.as_object().into_iter().flatten();
                fields.flat_map(move |(field, value)| match value {
                    Value::Array(items) => items.iter().map(|item| format!("{n} {field}: {item}")).collect(),
                    _ => vec![format!("{n} {field}: {value}")],
                })
            })
            .collect()
    };
    let (stored, now) = (entries(stored), entries(now));
    let gone = stored.iter().filter(|e| !now.contains(e)).map(|e| format!("- {e}"));
    let new = now.iter().filter(|e| !stored.contains(e)).map(|e| format!("+ {e}"));
    gone.chain(new).collect()
}

fn compare(root: &Path, log: &Path) -> Result<(), String> {
    let now = timers(root, log)?;
    let path = log.with_extension("json");
    if std::env::var_os(RECORD).is_some() {
        return std::fs::write(&path, format!("{now:#}\n")).map_err(|e| e.to_string());
    }
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let stored: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    if stored == now {
        return Ok(());
    }
    let differences = differences(&stored, &now);
    let shown: Vec<_> = differences.iter().take(20).map(String::as_str).collect();
    Err(format!("{} differences\n{}", differences.len(), shown.join("\n")))
}

#[test]
fn recorded_pulls_keep_their_timers() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let folder = root.join("test-log-files/pulls");
    let files = std::fs::read_dir(&folder).unwrap().map(|entry| entry.unwrap().path());
    let mut logs: Vec<PathBuf> = files
        .filter(|path| path.extension().is_some_and(|e| e == "txt"))
        .collect();
    logs.sort();
    assert!(!logs.is_empty());

    let root = &root;
    let failed: Vec<String> = std::thread::scope(|scope| {
        let runs: Vec<_> = logs
            .iter()
            .map(|log| (log, scope.spawn(move || compare(root, log))))
            .collect();
        runs.into_iter()
            .filter_map(|(log, run)| {
                let e = run.join().unwrap().err()?;
                Some(format!("{}: {e}", log.file_name().unwrap().to_string_lossy()))
            })
            .collect()
    });
    assert!(
        failed.is_empty(),
        "{}\n\nIf this change is meant, run `just pulls-record` and commit the result",
        failed.join("\n\n")
    );
}
