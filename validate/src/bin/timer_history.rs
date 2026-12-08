//! Builds `core/definitions/encounters/timer_history.json`: every shipped version of each bundled
//! boss timer, read from all release tags plus the working tree. Run with `just timer-history`.

use std::path::Path;
use std::process::Command;

use baras_core::boss::BossConfig;
use baras_core::timers::history::{TIMER_HISTORY_FILE, TimerHistory};

const DEFS: &str = "core/definitions";

fn git(args: &[&str]) -> String {
    let out = Command::new("git").args(args).output().expect("git");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Boss definition files at a tag (every toml under the definitions root except effects)
fn files_at(tag: &str) -> Vec<String> {
    git(&["ls-tree", "-r", "--name-only", tag, DEFS])
        .lines()
        .filter(|p| p.ends_with(".toml") && !p.contains("/effects/"))
        .map(str::to_string)
        .collect()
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

fn main() {
    let mut history = TimerHistory::default();
    let (mut read, mut skipped) = (0, 0);
    let tags: Vec<String> = git(&["tag"]).lines().map(str::to_string).collect();
    for tag in &tags {
        for path in files_at(tag) {
            let text = git(&["show", &format!("{tag}:{path}")]);
            if add(&mut history, &text) {
                read += 1;
            } else {
                skipped += 1;
            }
        }
    }
    for path in files_at("HEAD") {
        if let Ok(text) = std::fs::read_to_string(&path)
            && add(&mut history, &text)
        {
            read += 1;
        }
    }
    let out = Path::new(DEFS).join("encounters").join(TIMER_HISTORY_FILE);
    let json = serde_json::to_string(&history).expect("serialize");
    std::fs::write(&out, json).expect("write");
    println!(
        "{} tags, {read} files read, {skipped} skipped (older formats), {} timers -> {}",
        tags.len(),
        history.timers.len(),
        out.display()
    );
}
