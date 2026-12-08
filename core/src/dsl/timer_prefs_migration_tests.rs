use std::fs;
use std::path::{Path, PathBuf};

use super::*;
use crate::timers::history::TimerHistory;
use crate::timers::{TimerPreferences, boss_timer_key};

const HEADER: &str = "[area]\nname = \"Op\"\narea_id = 7\n\n";

fn timer(id: &str, extra: &str) -> String {
    format!(
        "[[boss.timer]]\nid = \"{id}\"\nname = \"T\"\ntrigger = {{ type = \"combat_start\" }}\nduration_secs = 10.0\n{extra}\n"
    )
}

fn boss(timers: &str) -> String {
    format!("[[boss]]\nid = \"b\"\nname = \"B\"\n\n{timers}")
}

struct Fixture {
    root: PathBuf,
    bundled: PathBuf,
    user: PathBuf,
    prefs: PathBuf,
}

impl Fixture {
    /// Bundled `op.toml` with boss `b` and timer `t` (10s, red), plus `custom` as the user's
    /// `op_custom.toml` (none when empty)
    fn new(name: &str, custom: &str) -> Self {
        let root = std::env::temp_dir().join(format!("baras_tpm_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (bundled, user) = (root.join("bundled"), root.join("user"));
        fs::create_dir_all(bundled.join("operations")).unwrap();
        fs::create_dir_all(user.join("operations")).unwrap();
        fs::write(
            bundled.join("operations/op.toml"),
            format!(
                "{HEADER}{}",
                boss(&timer("t", "color = [255, 0, 0, 255]\nshow_at_secs = 20.0"))
            ),
        )
        .unwrap();
        if !custom.is_empty() {
            fs::write(user.join("operations/op_custom.toml"), custom).unwrap();
        }
        let prefs = root.join("timer_preferences.toml");
        Self {
            root,
            bundled,
            user,
            prefs,
        }
    }

    fn custom(&self) -> PathBuf {
        self.user.join("operations/op_custom.toml")
    }

    fn legacy_custom(&self) -> PathBuf {
        self.user.join("operations/op.legacy_custom.toml")
    }

    /// History holding the current bundled timer, plus any older versions given
    fn history(&self, older: &[&str]) -> TimerHistory {
        let mut history = TimerHistory::default();
        let text = fs::read_to_string(self.bundled.join("operations/op.toml")).unwrap();
        let mut add = |text: &str| {
            let config: crate::dsl::BossConfig = toml::from_str(text).unwrap();
            for b in &config.bosses {
                for t in &b.timers {
                    history.add(&b.id, t);
                }
            }
        };
        add(&text);
        for old in older {
            add(&boss(old));
        }
        history
    }

    fn run(&self, history: &TimerHistory, dry_run: bool) -> TimerMigrationReport {
        migrate_timer_preferences(&self.bundled, &self.user, &self.prefs, history, dry_run).unwrap()
    }

    fn pref(&self) -> Option<crate::timers::TimerPreference> {
        let prefs = TimerPreferences::load(&self.prefs).ok()?;
        prefs.get(&boss_timer_key("Op", "B", "t")).cloned()
    }

    fn custom_timer_ids(&self) -> Vec<String> {
        let Ok(text) = fs::read_to_string(self.custom()) else {
            return Vec::new();
        };
        let table: toml::Table = toml::from_str(&text).unwrap();
        table
            .get("boss")
            .and_then(|b| b.as_array())
            .into_iter()
            .flatten()
            .flat_map(|b| b.get("timer").and_then(|t| t.as_array()).cloned().unwrap_or_default())
            .map(|t| t["id"].as_str().unwrap().to_string())
            .collect()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// Every file under `dir` with its bytes
fn snapshot(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            out.extend(snapshot(&path));
        } else {
            out.push((path.clone(), fs::read(&path).unwrap()));
        }
    }
    out.sort();
    out
}

// ═══════════════════════════════════════════════════════════════════════════

#[test]
fn cosmetic_only_copy_removed_and_prefs_set() {
    let f = Fixture::new(
        "cosmetic",
        &boss(&timer(
            "t",
            "show_at_secs = 20.0\ncolor = [0, 0, 255, 255]\naudio = { file = \"mine.mp3\" }",
        )),
    );
    let report = f.run(&f.history(&[]), false);
    assert!(f.custom_timer_ids().is_empty());
    let pref = f.pref().unwrap();
    assert_eq!(pref.color, Some([0, 0, 255, 255]));
    assert_eq!(pref.audio_file.as_deref(), Some("mine.mp3"));
    assert_eq!((report.prefs_set, report.copies_removed), (1, 1));
    assert!(report.pinned.is_empty());
}

#[test]
fn display_text_alert_on_and_offset_copy_removed_and_prefs_set() {
    let f = Fixture::new(
        "label",
        &boss(&timer(
            "t",
            "display_text = \"Mine\"\nalert_on = \"on_expire\"\naudio = { offset = 3 }",
        )),
    );
    let report = f.run(&f.history(&[]), false);
    assert!(f.custom_timer_ids().is_empty());
    let pref = f.pref().unwrap();
    assert_eq!(pref.display_text.as_deref(), Some("Mine"));
    assert_eq!(pref.alert_on, Some(baras_types::AlertTrigger::OnExpire));
    assert_eq!(pref.audio_offset, Some(3));
    assert!(report.pinned.is_empty());
}

#[test]
fn structural_copy_kept_untouched() {
    let custom = boss(&timer(
        "t",
        "show_at_secs = 20.0\nduration_secs = 99.0\naudio = { file = \"mine.mp3\" }",
    ))
    .replace("duration_secs = 10.0\n", "");
    let f = Fixture::new("structural", &custom);
    let report = f.run(&f.history(&[]), false);
    assert_eq!(
        fs::read_to_string(f.custom()).unwrap(),
        custom,
        "a pinned copy is never rewritten"
    );
    assert_eq!(f.pref().unwrap().audio_file.as_deref(), Some("mine.mp3"));
    assert_eq!(report.pinned, vec![("op_custom.toml".into(), "b".into(), "t".into())]);
}

#[test]
fn copy_of_older_shipped_version_removed_without_prefs() {
    let old = timer("t", "duration_secs = 8.0\ncolor = [0, 255, 0, 255]").replace("duration_secs = 10.0\n", "");
    let f = Fixture::new("older", &boss(&old));
    let report = f.run(&f.history(&[&old]), false);
    assert!(
        f.custom_timer_ids().is_empty(),
        "an old shipped copy is not a player edit"
    );
    assert_eq!(f.pref(), None, "an old default colour is not a preference");
    assert_eq!(report.copies_removed, 1);
}

#[test]
fn player_added_timer_untouched() {
    let custom = boss(&timer("mine", "color = [1, 2, 3, 255]"));
    let f = Fixture::new("added", &custom);
    let report = f.run(&f.history(&[]), false);
    assert_eq!(fs::read_to_string(f.custom()).unwrap(), custom);
    assert!(!f.user.join("operations/op_custom.toml.pre-timer-prefs.bak").exists());
    assert_eq!((report.prefs_set, report.copies_removed), (0, 0));
}

#[test]
fn existing_preference_not_overwritten() {
    let f = Fixture::new("existing", &boss(&timer("t", "show_at_secs = 20.0\nenabled = false")));
    fs::write(
        &f.prefs,
        format!("[timers.\"{}\"]\nenabled = true\n", boss_timer_key("Op", "B", "t")),
    )
    .unwrap();
    f.run(&f.history(&[]), false);
    assert_eq!(f.pref().unwrap().enabled, Some(true));
}

#[test]
fn disabled_copy_becomes_preference() {
    let f = Fixture::new("disabled", &boss(&timer("t", "show_at_secs = 20.0\nenabled = false")));
    f.run(&f.history(&[]), false);
    assert_eq!(f.pref().unwrap().enabled, Some(false));
    assert!(f.custom_timer_ids().is_empty());
}

#[test]
fn custom_beats_legacy_custom_for_same_key() {
    let f = Fixture::new(
        "both",
        &boss(&timer("t", "show_at_secs = 20.0\ncolor = [0, 0, 255, 255]")),
    );
    fs::write(
        f.legacy_custom(),
        boss(&timer(
            "t",
            "show_at_secs = 20.0\ncolor = [9, 9, 9, 255]\naudio = { file = \"old.mp3\" }",
        )),
    )
    .unwrap();
    f.run(&f.history(&[]), false);
    let pref = f.pref().unwrap();
    assert_eq!(pref.color, Some([0, 0, 255, 255]));
    assert_eq!(
        pref.audio_file.as_deref(),
        Some("old.mp3"),
        "fields only the legacy copy set still carry"
    );
}

#[test]
fn legacy_custom_file_never_written() {
    let f = Fixture::new("legacy_ro", "");
    let legacy = boss(&timer("t", "show_at_secs = 20.0\ncolor = [9, 9, 9, 255]"));
    fs::write(f.legacy_custom(), &legacy).unwrap();
    f.run(&f.history(&[]), false);
    assert_eq!(fs::read_to_string(f.legacy_custom()).unwrap(), legacy);
    assert_eq!(f.pref().unwrap().color, Some([9, 9, 9, 255]));
}

#[test]
fn omitted_fields_and_unknown_keys_kept() {
    // `t` omits show_at_secs (the player sees 0 today); `x` is structural and carries an unknown key
    let custom = format!(
        "{}[[boss.phase]]\nid = \"p\"\nname = \"P\"\nstart_trigger = {{ type = \"combat_start\" }}\n\n{}",
        boss(&timer("t", "")),
        timer("x", "future_key = 1")
    );
    let f = Fixture::new("omitted", &custom);
    f.run(&f.history(&[]), false);
    assert_eq!(f.pref().unwrap().show_at_secs, Some(0.0));
    let table: toml::Table = toml::from_str(&fs::read_to_string(f.custom()).unwrap()).unwrap();
    let b = &table["boss"][0];
    assert_eq!(b["phase"][0]["id"].as_str(), Some("p"));
    assert_eq!(b["timer"].as_array().unwrap().len(), 1);
    assert_eq!(b["timer"][0]["future_key"].as_integer(), Some(1));
}

#[test]
fn backup_written_before_change() {
    let custom = boss(&timer("t", "show_at_secs = 20.0\ncolor = [0, 0, 255, 255]"));
    let f = Fixture::new("backup", &custom);
    let prefs = "[timers.\"other\"]\nenabled = false\n".to_string();
    fs::write(&f.prefs, &prefs).unwrap();
    f.run(&f.history(&[]), false);
    let backup = f.user.join("operations/op_custom.toml.pre-timer-prefs.bak");
    assert_eq!(fs::read_to_string(backup).unwrap(), custom);
    let prefs_backup = f.root.join("timer_preferences.toml.pre-timer-prefs.bak");
    assert_eq!(fs::read_to_string(prefs_backup).unwrap(), prefs);
}

#[test]
fn second_run_is_noop() {
    let f = Fixture::new(
        "twice",
        &boss(&timer("t", "show_at_secs = 20.0\ncolor = [0, 0, 255, 255]")),
    );
    let history = f.history(&[]);
    f.run(&history, false);
    assert!(f.user.join(MARKER).exists());
    let before = snapshot(&f.root);
    let report = f.run(&history, false);
    assert_eq!(snapshot(&f.root), before);
    assert_eq!((report.prefs_set, report.copies_removed), (0, 0));
}

#[test]
fn interrupted_after_prefs_resumes_cleanly() {
    let custom = boss(&format!(
        "{}{}",
        timer("t", "show_at_secs = 20.0\ncolor = [0, 0, 255, 255]"),
        timer("mine", "")
    ));
    let done = Fixture::new("resume_done", &custom);
    done.run(&done.history(&[]), false);

    // the preferences were written, the custom file and marker were not
    let cut = Fixture::new("resume_cut", &custom);
    fs::copy(&done.prefs, &cut.prefs).unwrap();
    cut.run(&cut.history(&[]), false);
    assert_eq!(fs::read(&cut.prefs).unwrap(), fs::read(&done.prefs).unwrap());
    assert_eq!(fs::read(cut.custom()).unwrap(), fs::read(done.custom()).unwrap());
    assert_eq!(cut.custom_timer_ids(), vec!["mine".to_string()]);
}

#[test]
fn dry_run_writes_nothing() {
    let f = Fixture::new(
        "dry",
        &boss(&timer("t", "show_at_secs = 20.0\ncolor = [0, 0, 255, 255]")),
    );
    let before = snapshot(&f.root);
    let report = f.run(&f.history(&[]), true);
    assert_eq!(snapshot(&f.root), before);
    assert_eq!((report.prefs_set, report.copies_removed), (1, 1));
}

#[test]
fn unreadable_custom_file_left_alone() {
    let f = Fixture::new("broken", "[[boss]\nnot toml");
    let before = snapshot(&f.root);
    let report = f.run(&f.history(&[]), false);
    assert_eq!(report.skipped_files, vec!["op_custom.toml".to_string()]);
    let after: Vec<_> = snapshot(&f.root)
        .into_iter()
        .filter(|(p, _)| !p.ends_with(MARKER))
        .collect();
    assert_eq!(after, before);
}

#[test]
fn legacy_custom_copies_not_reported_pinned() {
    // a structural edit in the legacy file applies only with dynamic timers off: not pinned here
    let f = Fixture::new("legacy_pin", "");
    let legacy = boss(&timer(
        "t",
        "color = [255, 0, 0, 255]\nshow_at_secs = 20.0\nwindow_gcds = 2.0",
    ));
    fs::write(f.legacy_custom(), &legacy).unwrap();
    let report = f.run(&f.history(&[]), false);
    assert!(report.pinned.is_empty());
}
