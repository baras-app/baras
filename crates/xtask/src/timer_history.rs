//! Builds `definitions/encounters/timer_history.json` from all release tags plus the working tree. `just timer-history`.

use std::process::Command;

use baras_engine::dsl::BossConfig;
use baras_engine::timers::history::{TIMER_HISTORY_FILE, TimerHistory};

use crate::isolated::{Error, repo_root};

/// Releases before v2026.12.18 have the files under `core/`
const DEFINITION_DIRS: [&str; 2] = ["definitions", "core/definitions"];

fn git(args: &[&str]) -> Result<String, Error> {
    let out = Command::new("git").current_dir(repo_root()).args(args).output()?;
    if !out.status.success() {
        return Err(format!("git {}: {}", args.join(" "), String::from_utf8_lossy(&out.stderr)).into());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// `v2026.1.3`, or `2025.12.22` for the first one. Other tags are local and never shipped
fn is_release(tag: &str) -> bool {
    tag.strip_prefix('v')
        .unwrap_or(tag)
        .starts_with(|c: char| c.is_ascii_digit())
}

/// Every toml under the definition folders except effects
fn files_at(rev: &str) -> Result<Vec<String>, Error> {
    let mut args = vec!["ls-tree", "-r", "--name-only", rev];
    args.extend(DEFINITION_DIRS);
    let files: Vec<String> = git(&args)?
        .lines()
        .filter(|p| p.ends_with(".toml") && !p.contains("/effects/"))
        .map(str::to_string)
        .collect();
    if files.is_empty() {
        return Err(format!(
            "{rev} has no definitions in {}: did they move?",
            DEFINITION_DIRS.join(" or ")
        )
        .into());
    }
    Ok(files)
}

fn add(history: &mut TimerHistory, text: &str) -> bool {
    let Ok(config) = toml::from_str::<BossConfig>(text) else {
        return false;
    };
    for boss in &config.bosses {
        for timer in &boss.timers {
            history.add(&boss.id, timer);
        }
    }
    true
}

pub fn run() -> Result<(), Error> {
    let mut history = TimerHistory::default();
    let (mut read, mut skipped) = (0, 0);
    let tags = git(&["tag"])?;
    let tags: Vec<&str> = tags.lines().filter(|tag| is_release(tag)).collect();
    if tags.is_empty() {
        return Err("no release tags here: git fetch --tags".into());
    }
    for tag in &tags {
        for path in files_at(tag)? {
            let text = git(&["show", &format!("{tag}:{path}")])?;
            if add(&mut history, &text) {
                read += 1;
            } else {
                skipped += 1;
            }
        }
    }
    let root = repo_root();
    for path in files_at("HEAD")? {
        if let Ok(text) = std::fs::read_to_string(root.join(&path))
            && add(&mut history, &text)
        {
            read += 1;
        }
    }
    let out = root.join("definitions/encounters").join(TIMER_HISTORY_FILE);
    let before = TimerHistory::load(&out).map_or(0, |old| old.timers.len());
    std::fs::write(&out, serde_json::to_string(&history)?)?;
    println!(
        "{} releases, {read} files read, {skipped} skipped (older formats), {before} -> {} timers",
        tags.len(),
        history.timers.len(),
    );
    Ok(())
}
