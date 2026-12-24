use std::fs;
use std::path::{Path, PathBuf};

use super::*;
use crate::dsl::load_bosses_with_custom_legacy;

fn boss(id: &str, timer: &str, secs: f32) -> String {
    format!(
        "[[boss]]\nid = \"{id}\"\nname = \"{id}\"\n\n[[boss.timer]]\nid = \"{timer}\"\nname = \"T\"\ntrigger = {{ type = \"combat_start\" }}\nduration_secs = {secs:.1}\n\n"
    )
}

const HEADER: &str = "[area]\nname = \"Op\"\narea_id = 7\n\n";

/// bundled `op.toml` (rev + other), `op.legacy.toml` (old rev) and the user's `op_custom.toml`
/// with an edit to each boss made before dynamic timers
fn setup(name: &str) -> (PathBuf, PathBuf, PathBuf) {
    let root = std::env::temp_dir().join(format!("baras_legacy_{name}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let (bundled, user) = (root.join("bundled"), root.join("user"));
    fs::create_dir_all(bundled.join("operations")).unwrap();
    fs::create_dir_all(user.join("operations")).unwrap();
    let file = bundled.join("operations/op.toml");
    fs::write(
        &file,
        format!("{HEADER}{}{}", boss("rev", "new", 10.0), boss("other", "kept", 10.0)),
    )
    .unwrap();
    fs::write(bundled.join("operations/op.legacy.toml"), boss("rev", "old", 10.0)).unwrap();
    fs::write(
        custom(&user),
        format!("{HEADER}{}{}", boss("rev", "old", 99.0), boss("other", "kept", 42.0)),
    )
    .unwrap();
    (root, file, user)
}

fn custom(user: &Path) -> PathBuf {
    user.join("operations/op_custom.toml")
}

fn ids(path: &Path) -> Vec<String> {
    let table: toml::Table = toml::from_str(&fs::read_to_string(path).unwrap()).unwrap();
    table["boss"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["id"].as_str().unwrap().to_string())
        .collect()
}

fn timers(file: &Path, user: &Path, legacy: bool) -> Vec<(String, String, f32)> {
    load_bosses_with_custom_legacy(file, Some(user), legacy)
        .unwrap()
        .iter()
        .flat_map(|b| b.timers.iter().map(|t| (b.id.clone(), t.id.clone(), t.duration_secs)))
        .collect()
}

fn t(b: &str, id: &str, secs: f32) -> (String, String, f32) {
    (b.to_string(), id.to_string(), secs)
}

#[test]
fn migration_moves_edits_of_reworked_bosses_aside() {
    let (root, _, user) = setup("moves");
    let original = fs::read_to_string(custom(&user)).unwrap();

    assert_eq!(migrate_legacy_customs(&root.join("bundled"), &user), Ok(1));

    assert_eq!(ids(&custom(&user)), vec!["other"]);
    assert!(
        fs::read_to_string(custom(&user)).unwrap().contains("area_id = 7"),
        "keeps the [area] header"
    );
    assert_eq!(ids(&user.join("operations/op.legacy_custom.toml")), vec!["rev"]);
    let backup = user.join("operations/op_custom.toml.pre-dynamic-timers.bak");
    assert_eq!(fs::read_to_string(backup).unwrap(), original);
    assert!(user.join(MIGRATED_MARKER).exists());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn migration_runs_once() {
    let (root, _, user) = setup("once");
    migrate_legacy_customs(&root.join("bundled"), &user).unwrap();
    // an edit to the new timers after the release stays where the editor saved it
    fs::write(custom(&user), format!("{HEADER}{}", boss("rev", "new", 55.0))).unwrap();

    assert_eq!(migrate_legacy_customs(&root.join("bundled"), &user), Ok(0));
    assert_eq!(ids(&custom(&user)), vec!["rev"]);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn migration_without_custom_edits_only_marks_itself_done() {
    let (root, _, user) = setup("none");
    fs::remove_file(custom(&user)).unwrap();

    assert_eq!(migrate_legacy_customs(&root.join("bundled"), &user), Ok(0));
    assert!(user.join(MIGRATED_MARKER).exists());
    assert!(!user.join("operations/op.legacy_custom.toml").exists());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn opted_out_gets_old_timers_with_old_edits_and_dynamic_gets_new_edits_only() {
    let (root, file, user) = setup("load");
    migrate_legacy_customs(&root.join("bundled"), &user).unwrap();
    // after the release the user edits the new rev
    fs::write(
        custom(&user),
        format!("{HEADER}{}{}", boss("rev", "new", 55.0), boss("other", "kept", 42.0)),
    )
    .unwrap();

    assert_eq!(
        timers(&file, &user, true),
        vec![t("rev", "old", 99.0), t("other", "kept", 42.0)]
    );
    assert_eq!(
        timers(&file, &user, false),
        vec![t("rev", "new", 55.0), t("other", "kept", 42.0)]
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_fresh_install_marks_the_migration_done_so_later_edits_stay() {
    let (root, _, user) = setup("fresh");
    fs::remove_dir_all(&user).unwrap();

    assert_eq!(migrate_legacy_customs(&root.join("bundled"), &user), Ok(0));
    assert!(user.join(MIGRATED_MARKER).exists());
    // the user's first edit, to the new rev, survives the next start
    fs::create_dir_all(user.join("operations")).unwrap();
    fs::write(custom(&user), format!("{HEADER}{}", boss("rev", "new", 55.0))).unwrap();
    assert_eq!(migrate_legacy_customs(&root.join("bundled"), &user), Ok(0));
    assert_eq!(ids(&custom(&user)), vec!["rev"]);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn moved_edits_merge_into_an_existing_legacy_custom_file() {
    let (root, _, user) = setup("merge");
    let legacy_custom = user.join("operations/op.legacy_custom.toml");
    fs::write(&legacy_custom, boss("rev", "older", 7.0)).unwrap();

    migrate_legacy_customs(&root.join("bundled"), &user).unwrap();

    let table: toml::Table = toml::from_str(&fs::read_to_string(&legacy_custom).unwrap()).unwrap();
    let timers: Vec<&str> = table["boss"][0]["timer"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["id"].as_str().unwrap())
        .collect();
    assert_eq!(
        timers,
        vec!["older", "old"],
        "kept the earlier edit, added the moved one"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn an_unreadable_custom_file_is_left_alone_and_the_rest_still_migrates() {
    let (root, _, user) = setup("broken");
    let bundled = root.join("bundled/operations");
    fs::write(
        bundled.join("op2.toml"),
        format!("[area]\nname = \"Op2\"\narea_id = 8\n\n{}", boss("cz", "new", 10.0)),
    )
    .unwrap();
    fs::write(bundled.join("op2.legacy.toml"), boss("cz", "old", 10.0)).unwrap();
    let broken = user.join("operations/op2_custom.toml");
    fs::write(&broken, "[[boss]]\nid = ").unwrap();

    assert_eq!(migrate_legacy_customs(&root.join("bundled"), &user), Ok(1));
    assert_eq!(fs::read_to_string(&broken).unwrap(), "[[boss]]\nid = ", "untouched");
    assert_eq!(ids(&custom(&user)), vec!["other"]);
    assert!(user.join(MIGRATED_MARKER).exists());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_custom_file_from_a_newer_version_is_left_alone() {
    let (root, _, user) = setup("newer");
    let content = format!(
        "version = {}\n{HEADER}{}",
        crate::dsl::ENCOUNTER_DSL_VERSION + 1,
        boss("rev", "old", 99.0)
    );
    fs::write(custom(&user), &content).unwrap();

    assert_eq!(migrate_legacy_customs(&root.join("bundled"), &user), Ok(0));
    assert_eq!(fs::read_to_string(custom(&user)).unwrap(), content);
    assert!(!user.join("operations/op.legacy_custom.toml").exists());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn opted_out_edits_to_a_reworked_boss_go_to_the_legacy_custom_file() {
    let (root, file, user) = setup("target");
    let custom_path = custom(&user);
    let legacy_custom = user.join("operations/op.legacy_custom.toml");
    assert_eq!(opted_out_edit_target(&file, custom_path.clone(), "rev"), legacy_custom);
    assert_eq!(opted_out_edit_target(&file, custom_path.clone(), "other"), custom_path);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_boss_reworked_in_a_later_release_is_moved_on_an_install_already_migrated() {
    let (root, _, user) = setup("later");
    // the first release marked the install with an empty file; `rev` was not one of its bosses
    fs::write(user.join(MIGRATED_MARKER), "").unwrap();

    assert_eq!(migrate_legacy_customs(&root.join("bundled"), &user), Ok(1));
    assert_eq!(ids(&custom(&user)), vec!["other"]);
    assert_eq!(ids(&user.join("operations/op.legacy_custom.toml")), vec!["rev"]);

    // edits to the new boss afterwards stay
    fs::write(custom(&user), format!("{HEADER}{}", boss("rev", "new", 55.0))).unwrap();
    assert_eq!(migrate_legacy_customs(&root.join("bundled"), &user), Ok(0));
    assert_eq!(ids(&custom(&user)), vec!["rev"]);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn bosses_of_the_first_release_are_not_moved_again() {
    let (root, _, user) = setup("first");
    fs::write(
        root.join("bundled/operations/op.legacy.toml"),
        boss("revan", "old", 10.0),
    )
    .unwrap();
    fs::write(custom(&user), format!("{HEADER}{}", boss("revan", "new", 55.0))).unwrap();
    fs::write(user.join(MIGRATED_MARKER), "").unwrap();

    assert_eq!(migrate_legacy_customs(&root.join("bundled"), &user), Ok(0));
    assert_eq!(ids(&custom(&user)), vec!["revan"]);
    let _ = fs::remove_dir_all(&root);
}
