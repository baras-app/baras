use std::fs;

use super::*;
use crate::dsl::BossEncounterDefinition;

fn temp(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("baras_edit_{name}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn a_missing_file_has_no_entries_yet() {
    let dir = temp("missing");
    assert_eq!(
        load_bosses_for_edit(&dir.join("op_custom.toml")).map(|b| b.len()),
        Ok(0)
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn an_unreadable_file_refuses_the_edit() {
    let dir = temp("broken");
    let path = dir.join("op_custom.toml");
    fs::write(&path, "[[boss]]\nid = \"rev\"\nname = ").unwrap();
    assert!(load_bosses_for_edit(&path).is_err());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_file_from_a_newer_version_is_never_written() {
    let dir = temp("newer");
    let path = dir.join("op_custom.toml");
    let content = format!(
        "version = {}\n\n[boss]\nrev = {{ name = \"Rev\" }}\n",
        crate::dsl::ENCOUNTER_DSL_VERSION + 1
    );
    fs::write(&path, &content).unwrap();
    assert!(load_bosses_for_edit(&path).unwrap_err().contains("newer version"));
    assert!(crate::dsl::save_bosses_to_file(&[], &path).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), content);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_file_with_a_dynamic_timer_conflict_still_opens_for_editing() {
    let dir = temp("conflict");
    let path = dir.join("op_custom.toml");
    fs::write(
        &path,
        r#"[[boss]]
id = "rev"
name = "Rev"

[[boss.timer]]
id = "a"
name = "A"
trigger = { type = "combat_start" }
duration_secs = 10.0
wait_for_ability = [1]
chains_to = "b"

[[boss.timer]]
id = "b"
name = "B"
trigger = { type = "combat_start" }
duration_secs = 10.0
"#,
    )
    .unwrap();
    assert!(
        crate::dsl::load_bosses_from_file(&path).is_err(),
        "the live loader rejects it"
    );
    let bosses = load_bosses_for_edit(&path).unwrap();
    assert_eq!(bosses[0].timers.len(), 2);
    assert_eq!(bosses[0].dynamic_timer_conflicts(), vec!["a"]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn only_an_entry_with_nothing_left_in_it_is_bare() {
    let bare = BossEncounterDefinition {
        id: "rev".into(),
        name: "Rev".into(),
        area_name: "Op".into(),
        area_id: 7,
        ..Default::default()
    };
    assert!(is_bare_boss_entry(&bare));
    let mut notes = bare.clone();
    notes.notes = Some("stack left".into());
    assert!(!is_bare_boss_entry(&notes), "a boss-level edit is kept");
}

#[test]
fn timers_behind_a_mover_or_a_shield_count_as_phase_relevant() {
    let boss: BossEncounterDefinition = toml::from_str(
        r#"
id = "b"
name = "B"

[[entities]]
name = "B"
ids = [1]
[[entities.shields]]
label = "Shield"
start_trigger = { type = "timer_expires", timer_id = "shield_up" }
end_trigger = { type = "combat_end" }

[[counters]]
id = "c"
name = "C"
increment_on = { type = "timer_expires", timer_id = "moved" }

[[timer]]
id = "moved"
name = "Moved"
trigger = { type = "combat_start" }
duration_secs = 10.0

[[timer]]
id = "mover"
name = "Mover"
trigger = { type = "combat_start" }
duration_secs = 5.0
moves_timer = ["moved"]

[[timer]]
id = "shield_up"
name = "Shield"
trigger = { type = "combat_start" }
duration_secs = 5.0

[[timer]]
id = "unrelated"
name = "Unrelated"
trigger = { type = "combat_start" }
duration_secs = 5.0
"#,
    )
    .unwrap();
    let mut ids: Vec<_> = boss.phase_relevant_timer_ids().into_iter().collect();
    ids.sort();
    assert_eq!(ids, ["moved", "mover", "shield_up"]);
}
