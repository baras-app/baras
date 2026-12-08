use std::fs;
use std::path::PathBuf;

use super::*;
use crate::commands::timer_prefs_edit::apply_timer_edit_prefs;

const BUNDLED: &str = "[area]\nname = \"Op\"\narea_id = 7\n\n[[boss]]\nid = \"b\"\nname = \"B\"\n\n[[boss.timer]]\nid = \"t\"\nname = \"T\"\ntrigger = { type = \"combat_start\" }\nduration_secs = 10.0\ncolor = [255, 0, 0, 255]\n";

/// (bundled file, custom path) in a fresh temp dir
fn setup(name: &str) -> (PathBuf, PathBuf) {
    let root = std::env::temp_dir().join(format!("baras_enc_{name}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let bundled = root.join("op.toml");
    fs::write(&bundled, BUNDLED).unwrap();
    (bundled, root.join("op_custom.toml"))
}

fn bundled_timer(bundled: &Path) -> BossTimerDefinition {
    load_bosses_from_file(bundled).unwrap()[0].timers[0].clone()
}

fn custom_timer(custom: &Path, id: &str) -> Option<BossTimerDefinition> {
    load_bosses_for_edit(custom)
        .ok()?
        .into_iter()
        .flat_map(|b| b.timers)
        .find(|t| t.id == id)
}

#[test]
fn cosmetic_only_edit_writes_no_custom_copy() {
    let (bundled, custom) = setup("cosmetic");
    let mut t = bundled_timer(&bundled);
    t.color = [0, 0, 255, 255];
    t.audio.file = Some("mine.mp3".into());
    save_item_to_custom_file(&custom, &bundled, "b", &EncounterItem::Timer(t), false).unwrap();
    assert!(custom_timer(&custom, "t").is_none());
}

#[test]
fn structural_edit_writes_copy_without_cosmetic_fields() {
    let (bundled, custom) = setup("structural");
    let mut t = bundled_timer(&bundled);
    t.duration_secs = 99.0;
    t.color = [0, 0, 255, 255];
    save_item_to_custom_file(&custom, &bundled, "b", &EncounterItem::Timer(t), false).unwrap();
    let saved = custom_timer(&custom, "t").unwrap();
    assert_eq!(saved.duration_secs, 99.0);
    assert_eq!(
        saved.color,
        [255, 0, 0, 255],
        "the colour is a preference, not part of the copy"
    );
}

#[test]
fn custom_only_timer_keeps_cosmetic_fields() {
    let (bundled, custom) = setup("own");
    let mut t = bundled_timer(&bundled);
    t.id = "mine".into();
    t.color = [0, 0, 255, 255];
    save_item_to_custom_file(&custom, &bundled, "b", &EncounterItem::Timer(t), false).unwrap();
    assert_eq!(custom_timer(&custom, "mine").unwrap().color, [0, 0, 255, 255]);
}

#[test]
fn cosmetic_edit_becomes_preference_and_reverting_clears_it() {
    let (bundled, _) = setup("prefs");
    let base = bundled_timer(&bundled);
    let mut prefs = TimerPreferences::new();
    let mut edited = base.clone();
    edited.color = [0, 0, 255, 255];
    apply_timer_edit_prefs(&mut prefs, "k", Some(&base), &edited);
    assert_eq!(prefs.get("k").unwrap().color, Some([0, 0, 255, 255]));
    apply_timer_edit_prefs(&mut prefs, "k", Some(&base), &base);
    assert!(prefs.get("k").is_none_or(|p| p.color.is_none()));
}

#[test]
fn own_timer_sets_no_cosmetic_preference() {
    let (bundled, _) = setup("own_prefs");
    let mut edited = bundled_timer(&bundled);
    edited.color = [0, 0, 255, 255];
    let mut prefs = TimerPreferences::new();
    apply_timer_edit_prefs(&mut prefs, "k", None, &edited);
    assert!(prefs.get("k").is_none_or(|p| !p.has_cosmetic()));
}

// ─── Export / import ───────────────────────────────────────────────────────

use crate::commands::timer_prefs_edit::{backup_before_import, fold_prefs_for_export, split_import};
use baras_core::timers::history::TimerHistory;
use baras_core::timers::{TimerPreference, boss_timer_key};

fn bundled_bosses(name: &str) -> Vec<BossEncounterDefinition> {
    load_bosses_from_file(&setup(name).0).unwrap()
}

fn key() -> String {
    boss_timer_key("Op", "B", "t")
}

#[test]
fn export_includes_preferences_of_bundled_timers() {
    let bundled = bundled_bosses("export");
    let mut prefs = TimerPreferences::new();
    prefs.set(
        key(),
        TimerPreference {
            color: Some([0, 0, 255, 255]),
            ..Default::default()
        },
    );
    let mut exported = Vec::new();
    fold_prefs_for_export(&mut exported, &bundled, &prefs, None);
    assert_eq!(exported.len(), 1);
    assert_eq!(exported[0].timers[0].id, "t");
    assert_eq!(exported[0].timers[0].color, [0, 0, 255, 255]);
}

#[test]
fn export_skips_preferences_that_change_nothing() {
    let bundled = bundled_bosses("export_noop");
    let t = &bundled[0].timers[0];
    let mut prefs = TimerPreferences::new();
    prefs.set(
        key(),
        TimerPreference {
            enabled: Some(t.enabled),
            audio_enabled: Some(t.audio.enabled),
            ..Default::default()
        },
    );
    let mut exported = Vec::new();
    fold_prefs_for_export(&mut exported, &bundled, &prefs, None);
    assert!(exported.is_empty());
}

#[test]
fn import_cosmetic_only_sets_prefs_without_custom_copy() {
    let bundled = bundled_bosses("import_cosmetic");
    let mut imported = bundled.clone();
    imported[0].timers[0].color = [0, 0, 255, 255];
    let mut prefs = TimerPreferences::new();
    split_import(&mut imported, &bundled, &TimerHistory::default(), &mut prefs);
    assert!(imported[0].timers.is_empty());
    assert_eq!(prefs.get(&key()).unwrap().color, Some([0, 0, 255, 255]));
}

#[test]
fn import_older_shipped_structure_not_pinned() {
    let bundled = bundled_bosses("import_older");
    let mut old = bundled.clone();
    old[0].timers[0].duration_secs = 8.0;
    old[0].timers[0].color = [0, 255, 0, 255];
    let mut history = TimerHistory::default();
    history.add("b", &old[0].timers[0]);
    let mut prefs = TimerPreferences::new();
    split_import(&mut old, &bundled, &history, &mut prefs);
    assert!(old[0].timers.is_empty(), "an old shipped version is not a player edit");
    assert!(prefs.get(&key()).is_none());
}

#[test]
fn import_structural_edit_kept() {
    let bundled = bundled_bosses("import_struct");
    let mut imported = bundled.clone();
    imported[0].timers[0].duration_secs = 99.0;
    let mut prefs = TimerPreferences::new();
    split_import(&mut imported, &bundled, &TimerHistory::default(), &mut prefs);
    assert_eq!(imported[0].timers[0].duration_secs, 99.0);
}

#[test]
fn import_backs_up_before_write() {
    let (bundled, custom) = setup("import_backup");
    assert_eq!(backup_before_import(&custom).unwrap(), None, "nothing to back up yet");
    fs::write(&custom, "x = 1\n").unwrap();
    let backup = backup_before_import(&custom).unwrap().unwrap();
    assert_eq!(fs::read_to_string(&backup).unwrap(), "x = 1\n");
    assert!(backup.starts_with(bundled.parent().unwrap()));
}
