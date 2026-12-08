//! Run the timer preference migration on a config dir, from the repo root:
//! `cargo run -p baras-validate --bin migrate_timer_prefs -- <config dir> [--dry-run]`.
//! The bundled definitions and timer history come from `core/definitions/encounters`.

use std::path::{Path, PathBuf};

use baras_core::boss::migrate_timer_preferences;
use baras_core::timers::history::{TIMER_HISTORY_FILE, TimerHistory};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(config) = args.iter().find(|a| !a.starts_with("--")).map(PathBuf::from) else {
        eprintln!("usage: migrate_timer_prefs <config dir> [--dry-run]");
        std::process::exit(2);
    };
    let dry_run = args.iter().any(|a| a == "--dry-run");
    let bundled = Path::new("core/definitions/encounters");
    let history = TimerHistory::load(&bundled.join(TIMER_HISTORY_FILE)).expect("timer history");
    let report = migrate_timer_preferences(
        bundled,
        &config.join("definitions").join("encounters"),
        &config.join("timer_preferences.toml"),
        &history,
        dry_run,
    )
    .expect("migration");
    println!("{}", if dry_run { "DRY RUN: nothing written" } else { "Written" });
    println!("preferences set: {}", report.prefs_set);
    println!("copies removed:  {}", report.copies_removed);
    println!("pinned ({}):", report.pinned.len());
    for (file, boss, timer) in &report.pinned {
        println!("  {file}  {boss}/{timer}");
    }
    for file in &report.skipped_files {
        println!("skipped (unreadable): {file}");
    }
}
