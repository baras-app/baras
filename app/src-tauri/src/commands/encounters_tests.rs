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
