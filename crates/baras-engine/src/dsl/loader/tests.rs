use std::fs;
use std::path::{Path, PathBuf};

use super::*;
use crate::dsl::{BossConfig, BossEncounterDefinition, ChallengeCondition, ChallengeMetric, EntityFilter};

fn load_dynamic_boss(name: &str, phase: &str) -> Result<Vec<BossEncounterDefinition>, String> {
    let path = std::env::temp_dir().join(format!("baras_{name}_{}.toml", std::process::id()));
    let toml = format!(
        r#"
[[boss]]
id = "b"
name = "B"
area_name = "A"

[[boss.timer]]
id = "t"
name = "T"
trigger = {{ type = "combat_start" }}
duration_secs = 30.0
wait_for_ability = [1]
{phase}"#
    );
    fs::write(&path, toml).unwrap();
    let result = load_bosses_from_file(&path);
    let _ = fs::remove_file(&path);
    result
}

#[test]
fn dynamic_timer_feeding_a_phase_is_rejected() {
    let phase = r#"
[[boss.phase]]
id = "p2"
name = "P2"
trigger = { type = "timer_expires", timer_id = "t" }
"#;
    let err = load_dynamic_boss("dyn_phase", phase).unwrap_err();
    assert!(err.contains("wait_for_ability"), "{err}");
}

#[test]
fn removed_ability_queue_fields_still_load() {
    let path = std::env::temp_dir().join(format!("baras_old_queue_{}.toml", std::process::id()));
    let toml = r#"
[[boss]]
id = "b"
name = "B"
area_name = "A"

[[boss.timer]]
id = "only_queue"
name = "Q"
trigger = { type = "combat_start" }
duration_secs = 30.0
display_targets = ["ability_queue"]
gcd_secs = 1.5
queue_on_expire = true
queue_priority = 7
queue_remove_trigger = { type = "ability_cast", abilities = [1] }
queue_blocking_timers = ["mixed"]
queue_blocking_condition = { type = "phase_active", phase_ids = ["p1"] }
queue_next_audio = { enabled = true, at_gcd_remaining = 0.5 }
queue_countdown_bar = true
queue_hide_from_next = true

[[boss.timer]]
id = "mixed"
name = "M"
trigger = { type = "combat_start" }
duration_secs = 30.0
display_targets = ["timers_a", "ability_queue"]

[[boss.timer]]
id = "legacy"
name = "L"
trigger = { type = "combat_start" }
duration_secs = 30.0
display_target = "ability_queue"
"#;
    fs::write(&path, toml).unwrap();
    let result = load_bosses_from_file(&path);
    let _ = fs::remove_file(&path);
    let timers = &result.unwrap()[0].timers;
    assert!(timers[0].display_targets.is_empty());
    assert_eq!(timers[1].display_targets, [crate::timers::TimerDisplayTarget::TimersA]);
    assert!(timers[2].display_targets.is_empty());
}

#[test]
fn dynamic_timer_alone_loads() {
    let bosses = load_dynamic_boss("dyn_alone", "").unwrap();
    assert_eq!(bosses[0].timers[0].wait_for_ability, vec![1]);
}

#[test]
fn test_parse_boss_config() {
    let toml = r#"
[[boss]]
id = "test_boss"
name = "Test Boss"
area_name = "Test Area"
npc_names = ["Test Boss NPC"]

[[boss.phase]]
id = "p1"
name = "Phase 1"
trigger = { type = "combat_start" }

[[boss.phase]]
id = "p2"
name = "Phase 2"
trigger = { type = "boss_hp_below", hp_percent = 50.0 }
resets_counters = ["add_count"]

[[boss.counter]]
id = "add_count"
name = "Add Count"
increment_on = { type = "ability_cast", abilities = [12345] }
reset_on = { type = "any_phase_change" }

[[boss.timer]]
id = "test_timer"
name = "Test Timer"
trigger = { type = "ability_cast", abilities = [12345] }
duration_secs = 30.0
phases = ["p1"]
"#;

    let config: BossConfig = toml::from_str(toml).expect("Failed to parse TOML");
    assert_eq!(config.bosses.len(), 1);

    let boss = &config.bosses[0];
    assert_eq!(boss.id, "test_boss");
    assert_eq!(boss.area_name, "Test Area");
    assert_eq!(boss.phases.len(), 2);
    assert_eq!(boss.counters.len(), 1);
    assert_eq!(boss.timers.len(), 1);

    assert!(matches!(
        boss.phases[0].start_trigger,
        super::super::PhaseTrigger::CombatStart
    ));
    assert!(matches!(
        boss.phases[1].start_trigger,
        super::super::PhaseTrigger::BossHpBelow { hp_percent, .. } if (hp_percent - 50.0).abs() < 0.01
    ));
}

#[test]
fn test_parse_boss_with_challenges() {
    let toml = r#"
[area]
name = "Dread Palace"
area_id = 833575842743088
category = "operations"

[[boss]]
id = "bestia"
name = "Dread Master Bestia"

[[boss.entities]]
name = "Dread Master Bestia"
ids = [3273941900591104]
is_boss = true
is_kill_target = true

[[boss.phase]]
id = "p1"
name = "Phase 1"
trigger = { type = "combat_start" }

[[boss.phase]]
id = "burn"
name = "Burn Phase"
trigger = { type = "boss_hp_below", hp_percent = 30.0, selector = [3273941900591104] }

[[boss.counter]]
id = "dread_scream_casts"
name = "Dread Scream Casts"
increment_on = { type = "ability_cast", abilities = [3302391763959808] }

[[boss.challenge]]
id = "boss_damage"
name = "Boss Damage"
metric = "damage"
conditions = [
    { type = "target", match = "boss" }
]

[[boss.challenge]]
id = "add_damage"
name = "Add Damage"
description = "Damage to Dread Larva and Dread Monster"
metric = "damage"
conditions = [
    { type = "target", match = { selector = [3292079547482112, 3291675820556288] } }
]

[[boss.challenge]]
id = "burn_phase_dps"
name = "Burn Phase DPS"
metric = "damage"
conditions = [
    { type = "phase", phase_ids = ["burn"] },
    { type = "target", match = "boss" }
]

[[boss.challenge]]
id = "local_player_damage"
name = "Your Boss Damage"
metric = "damage"
conditions = [
    { type = "source", match = "local_player" },
    { type = "target", match = "boss" }
]
"#;

    let config: BossConfig = toml::from_str(toml).expect("Failed to parse TOML");
    assert_eq!(config.bosses.len(), 1);

    let boss = &config.bosses[0];
    assert_eq!(boss.id, "bestia");
    assert_eq!(boss.phases.len(), 2);
    assert_eq!(boss.counters.len(), 1);
    assert_eq!(boss.challenges.len(), 4);

    let area = config.area.as_ref().expect("Area should be present");
    assert_eq!(area.name, "Dread Palace");
    assert_eq!(area.area_id, 833575842743088);

    let boss_damage = &boss.challenges[0];
    assert_eq!(boss_damage.id, "boss_damage");
    assert_eq!(boss_damage.metric, ChallengeMetric::Damage);
    assert_eq!(boss_damage.conditions.len(), 1);
    assert!(matches!(
        &boss_damage.conditions[0],
        ChallengeCondition::Target {
            matcher: EntityFilter::Boss
        }
    ));

    let add_damage = &boss.challenges[1];
    assert_eq!(add_damage.id, "add_damage");
    assert!(matches!(
        &add_damage.conditions[0],
        ChallengeCondition::Target { matcher: EntityFilter::Selector(sels) } if sels.len() == 2
    ));

    let burn_dps = &boss.challenges[2];
    assert_eq!(burn_dps.id, "burn_phase_dps");
    assert_eq!(burn_dps.conditions.len(), 2);
    assert!(matches!(
        &burn_dps.conditions[0],
        ChallengeCondition::Phase { phase_ids } if phase_ids == &["burn"]
    ));

    let local_player = &boss.challenges[3];
    assert!(matches!(
        &local_player.conditions[0],
        ChallengeCondition::Source {
            matcher: EntityFilter::LocalPlayer
        }
    ));
}

#[test]
fn test_area_index_skips_custom_overlay_files() {
    // Custom overlay files must not be indexed: they'd replace the bundled entry for the area_id,
    // so load_bosses_with_custom would load the near-empty custom file and lose all bosses.
    let dir = std::env::temp_dir().join("baras_test_area_index_skip_custom");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    let bundled = dir.join("r4_anomaly.toml");
    fs::write(
        &bundled,
        r#"
[area]
name = "R-4 Anomaly"
area_id = 833571547775799
area_type = "operation"

[[boss]]
id = "ip_cpt"
name = "IP-CPT"

[[boss.phase]]
id = "p1"
name = "Phase 1"
trigger = { type = "combat_start" }
"#,
    )
    .unwrap();

    let custom = dir.join("r4_anomaly_custom.toml");
    fs::write(
        &custom,
        r#"
[area]
name = "R-4 Anomaly"
area_id = 833571547775799
area_type = "operation"
"#,
    )
    .unwrap();

    let index = build_area_index(&dir).unwrap();

    assert_eq!(index.len(), 1);
    let entry = index.get(&833571547775799).unwrap();

    assert_eq!(entry.file_path, bundled);

    let _ = fs::remove_dir_all(&dir);
}

/// The runtime loaders log and skip a file that fails to parse, so a
/// broken bundled definition is otherwise only noticed in game.
#[test]
fn bundled_definitions_parse() {
    fn collect(dir: &Path, files: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).expect("read definitions dir").flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect(&path, files);
            } else if path.extension().is_some_and(|ext| ext == "toml") {
                files.push(path);
            }
        }
    }

    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../definitions");
    let (mut encounters, mut effects) = (Vec::new(), Vec::new());
    collect(&root.join("encounters"), &mut encounters);
    collect(&root.join("effects"), &mut effects);
    assert!(!encounters.is_empty() && !effects.is_empty());

    let mut errors: Vec<String> = encounters
        .iter()
        .filter_map(|path| load_bosses_from_file(path).err())
        .collect();
    errors.extend(effects.iter().filter_map(|path| {
        let content = fs::read_to_string(path).expect("read effects file");
        toml::from_str::<crate::effects::DefinitionConfig>(&content)
            .err()
            .map(|e| format!("Failed to parse {}: {}", path.display(), e))
    }));

    assert!(errors.is_empty(), "{}", errors.join("\n"));
}
