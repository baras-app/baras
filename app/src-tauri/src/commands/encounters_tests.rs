use std::fs;
use std::path::PathBuf;

use baras_types::EntityDefinition;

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
    save_item_to_custom_file(&custom, &bundled, "b", &EncounterItem::Timer(t)).unwrap();
    assert!(custom_timer(&custom, "t").is_none());
}

#[test]
fn structural_edit_writes_copy_without_cosmetic_fields() {
    let (bundled, custom) = setup("structural");
    let mut t = bundled_timer(&bundled);
    t.duration_secs = 99.0;
    t.color = [0, 0, 255, 255];
    save_item_to_custom_file(&custom, &bundled, "b", &EncounterItem::Timer(t)).unwrap();
    let saved = custom_timer(&custom, "t").unwrap();
    assert_eq!(saved.duration_secs, 99.0);
    assert_eq!(
        saved.color,
        [255, 0, 0, 255],
        "the color is a preference, not part of the copy"
    );
}

#[test]
fn custom_only_timer_keeps_cosmetic_fields() {
    let (bundled, custom) = setup("own");
    let mut t = bundled_timer(&bundled);
    t.id = "mine".into();
    t.color = [0, 0, 255, 255];
    save_item_to_custom_file(&custom, &bundled, "b", &EncounterItem::Timer(t)).unwrap();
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

#[test]
fn a_switch_is_stored_only_when_it_differs_from_the_bundled_timer() {
    let (bundled, _) = setup("switches");
    let base = bundled_timer(&bundled);
    let mut edited = base.clone();
    edited.duration_secs = 99.0;
    let mut prefs = TimerPreferences::new();
    apply_timer_edit_prefs(&mut prefs, "k", Some(&base), &edited);
    assert!(prefs.get("k").is_none(), "neither switch was touched");
    edited.enabled = !base.enabled;
    apply_timer_edit_prefs(&mut prefs, "k", Some(&base), &edited);
    let pref = prefs.get("k").unwrap();
    assert_eq!((pref.enabled, pref.audio_enabled), (Some(!base.enabled), None));
    apply_timer_edit_prefs(&mut prefs, "k", Some(&base), &base);
    assert!(
        prefs.get("k").is_none(),
        "switched back, it follows the bundled timer again"
    );
}

#[test]
fn preferences_with_a_mistake_are_never_overwritten() {
    let (bundled, _) = setup("broken_prefs");
    let path = bundled.with_file_name("timer_preferences.toml");
    let broken = "[timers.\"op.b.t\"]\nenabled = fals\n";
    fs::write(&path, broken).unwrap();
    assert!(TimerPreferences::new().save(&path).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), broken);
}

// ─── Entities ──────────────────────────────────────────────────────────────

const BUNDLED_ENTITY: &str = "\n[[boss.entities]]\nname = \"Boss\"\nids = [1]\nis_boss = true\nis_kill_target = true\n";

fn setup_entity(name: &str) -> (PathBuf, PathBuf, EntityDefinition) {
    let (bundled, custom) = setup(name);
    fs::write(&bundled, format!("{BUNDLED}{BUNDLED_ENTITY}")).unwrap();
    let entity = load_bosses_from_file(&bundled).unwrap()[0].entities[0].clone();
    (bundled, custom, entity)
}

fn merged_entity(bundled: &Path, custom: &Path) -> EntityDefinition {
    let mut boss = load_bosses_from_file(bundled).unwrap().remove(0);
    merge_boss_definition(&mut boss, load_bosses_from_file(custom).unwrap().remove(0));
    boss.entities.remove(0)
}

#[test]
fn an_unchanged_entity_is_not_copied_and_an_old_copy_goes() {
    let (bundled, custom, entity) = setup_entity("entity_same");
    save_item_to_custom_file(&custom, &bundled, "b", &EncounterItem::Entity(entity.clone())).unwrap();
    assert!(!custom.exists());

    let mut edited = entity.clone();
    edited.ids.push(2);
    save_item_to_custom_file(&custom, &bundled, "b", &EncounterItem::Entity(edited.clone())).unwrap();
    assert_eq!(merged_entity(&bundled, &custom), edited);
    save_item_to_custom_file(&custom, &bundled, "b", &EncounterItem::Entity(entity)).unwrap();
    assert!(!custom.exists());
}

#[test]
fn an_old_entity_copy_takes_the_bundled_kill_target() {
    let (bundled, custom, entity) = setup_entity("entity_old");
    let old = "[[boss]]\nid = \"b\"\n\n[[boss.entities]]\nname = \"Boss\"\nids = [1, 2]\nis_boss = true\n";
    fs::write(&custom, old).unwrap();
    assert!(merged_entity(&bundled, &custom).is_kill_target());

    // Unticked by the player: an explicit false, also over the old copy
    let mut unticked = entity;
    unticked.is_kill_target = Some(false);
    save_item_to_custom_file(&custom, &bundled, "b", &EncounterItem::Entity(unticked)).unwrap();
    assert_eq!(merged_entity(&bundled, &custom).is_kill_target, Some(false));
}

// ─── New areas ─────────────────────────────────────────────────────────────

fn new_area(name: &str, area_type: &str) -> NewAreaRequest {
    NewAreaRequest {
        name: name.into(),
        area_id: 7,
        area_type: area_type.into(),
    }
}

#[test]
fn a_new_area_reads_back_whatever_its_type_and_name() {
    let (bundled, _) = setup("new_area");
    let dir = bundled.parent().unwrap().join("user");
    for (sent, expected) in [
        ("operation", AreaType::Operation),
        ("flashpoint", AreaType::Flashpoint),
        ("uprising", AreaType::Uprising),
        ("lair_boss", AreaType::LairBoss),
        ("training_dummy", AreaType::TrainingDummy),
        ("other", AreaType::OpenWorld),
    ] {
        let name = format!("My \"best\" {sent}");
        let path = write_new_area(&dir, new_area(&name, sent)).unwrap();
        let area = load_area_config(&path).unwrap().unwrap();
        assert_eq!((area.name, area.area_id, area.area_type), (name, 7, expected));
        assert!(write_new_area(&dir, new_area(&format!("my best {sent}"), sent)).is_err());
    }
    assert!(write_new_area(&dir, new_area("\"?\"", "operation")).is_err());
    let custom = write_new_area(&dir, new_area("Our Custom", "operation")).unwrap();
    assert_eq!(custom.file_name().unwrap(), "our_custom_area.toml");
}

#[test]
fn area_types_the_app_once_misspelled_still_load() {
    let (bundled, _) = setup("misspelled");
    for (written, meant) in [
        ("flahpoint", AreaType::Flashpoint),
        ("upriing", AreaType::Uprising),
        ("lair_bo", AreaType::LairBoss),
    ] {
        fs::write(
            &bundled,
            BUNDLED.replace("area_id = 7", &format!("area_id = 7\narea_type = \"{written}\"")),
        )
        .unwrap();
        assert_eq!(load_area_config(&bundled).unwrap().unwrap().area_type, meant);
    }
}

// ─── Export / import ───────────────────────────────────────────────────────

use crate::commands::timer_prefs_edit::{backup_before_import, fold_prefs_for_export, split_import};
use baras_engine::timers::history::TimerHistory;
use baras_engine::timers::{TimerPreference, boss_timer_key};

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
