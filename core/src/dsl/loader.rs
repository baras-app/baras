//! Boss definition loading and saving
//!
//! Load and save boss encounter definitions from/to TOML files.
//!
//! Supports two formats:
//! - Legacy: Individual boss files with area_name on each boss
//! - Consolidated: Area files with `[area]` header and multiple `[[boss]]` entries

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use tracing;

use super::legacy::{LEGACY_CUSTOM_SUFFIX, replace_with_legacy};
use super::{AreaConfig, AreaType, BossConfig, BossEncounterDefinition, DslError};
use crate::timers::reactive::model_path_for;

/// Boss definition with its source file path for saving back
#[derive(Debug, Clone)]
pub struct BossWithPath {
    pub boss: BossEncounterDefinition,
    pub file_path: PathBuf,
    pub category: String, // "operations", "flashpoints", "lair_bosses"
}

/// Lightweight area index entry for lazy loading
/// Only contains metadata needed to find the right file
#[derive(Debug, Clone)]
pub struct AreaIndexEntry {
    pub name: String,
    pub area_id: i64,
    pub file_path: PathBuf,
}

/// Index mapping area_id -> file path for lazy loading
pub type AreaIndex = HashMap<i64, AreaIndexEntry>;

/// Index key of the training dummy definitions: dummies stand only in
/// content without definitions of its own (fleet, strongholds, open world)
pub const ANY_AREA_ID: i64 = 0;

/// An area's boss definitions, or the training dummy ones for an area without any
pub fn load_area_bosses(
    index: &AreaIndex,
    area_id: i64,
    user_dir: Option<&Path>,
    legacy: bool,
) -> Option<Vec<BossEncounterDefinition>> {
    let entry = index.get(&area_id).or_else(|| index.get(&ANY_AREA_ID))?;
    load_bosses_with_custom_legacy(&entry.file_path, user_dir, legacy)
        .map_err(|e| tracing::warn!(area_id, path = %entry.file_path.display(), error = %e, "Failed to load boss definitions"))
        .ok()
}

/// Load boss definitions from a single TOML file
/// Handles both legacy format (area_name on each boss) and new consolidated format
pub fn load_bosses_from_file(path: &Path) -> Result<Vec<BossEncounterDefinition>, String> {
    let bosses = parse_bosses_file(path)?;
    if let Some(boss) = bosses.iter().find(|b| !b.dynamic_timer_conflicts().is_empty()) {
        let err = DslError::DynamicTimerFeedsState {
            boss: boss.id.clone(),
            timer: boss.dynamic_timer_conflicts()[0].to_string(),
        };
        return Err(format!("{}: {err}", path.display()));
    }
    Ok(bosses)
}

/// [`load_bosses_from_file`] without the dynamic timer check, for the editor to open and fix such a file
pub(super) fn parse_bosses_file(path: &Path) -> Result<Vec<BossEncounterDefinition>, String> {
    let content = fs::read_to_string(path).map_err(|e| format!("Failed to read {}: {}", path.display(), e))?;

    let config: BossConfig =
        toml::from_str(&content).map_err(|e| format!("Failed to parse {}: {}", path.display(), e))?;

    // If file has [area] header, populate area fields on bosses that don't have them
    let mut bosses = config.bosses;
    if let Some(ref area) = config.area {
        for boss in &mut bosses {
            if boss.area_name.is_empty() {
                boss.area_name = area.name.clone();
            }
            if boss.area_id == 0 {
                boss.area_id = area.area_id;
            }
            // Always inherit area_type from header (source of truth for consolidated files)
            boss.area_type = area.area_type;
        }
    }

    // Build lookup indexes for O(1) NPC matching
    let model_path = Some(model_path_for(path)).filter(|p| p.exists());
    for boss in &mut bosses {
        boss.build_indexes();
        boss.model_path = model_path.clone();
    }

    Ok(bosses)
}

/// Load just the area config from a file (lightweight, for indexing)
pub fn load_area_config(path: &Path) -> Result<Option<AreaConfig>, String> {
    let content = fs::read_to_string(path).map_err(|e| format!("Failed to read {}: {}", path.display(), e))?;

    let config: BossConfig =
        toml::from_str(&content).map_err(|e| format!("Failed to parse {}: {}", path.display(), e))?;

    Ok(config.area)
}

/// Build an area index from a directory of encounter files
/// This is lightweight - only reads [area] headers, not full boss definitions
pub fn build_area_index(dir: &Path) -> Result<AreaIndex, String> {
    let mut index = HashMap::new();

    if !dir.exists() {
        return Ok(index);
    }

    build_area_index_recursive(dir, &mut index)?;
    Ok(index)
}

fn build_area_index_recursive(dir: &Path, index: &mut AreaIndex) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("Failed to read directory {}: {}", dir.display(), e))?;

    for entry in entries.flatten() {
        let path = entry.path();

        if path.is_dir() {
            build_area_index_recursive(&path, index)?;
        } else if path.extension().is_some_and(|ext| ext == "toml")
            && !path
                .file_stem()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.ends_with("_custom"))
        {
            match load_area_config(&path) {
                Ok(Some(area)) if area.area_id != ANY_AREA_ID || area.area_type == AreaType::TrainingDummy => {
                    if let Some(existing) = index.get(&area.area_id) {
                        tracing::warn!(
                            area_id = area.area_id,
                            existing_name = %existing.name,
                            existing_file = %existing.file_path.display(),
                            new_name = %area.name,
                            new_file = %path.display(),
                            "Duplicate area_id detected - new file will overwrite existing"
                        );
                    }
                    index.insert(
                        area.area_id,
                        AreaIndexEntry {
                            name: area.name,
                            area_id: area.area_id,
                            file_path: path,
                        },
                    );
                }
                Ok(_) => {} // No [area] section, or no area_id outside the area-less dummy file
                Err(e) => {
                    tracing::warn!(path = %path.display(), error = %e, "Failed to parse definition file");
                }
            }
        }
    }

    Ok(())
}

/// Load all boss definitions from a directory (recursive)
pub fn load_bosses_from_dir(dir: &Path) -> Result<Vec<BossEncounterDefinition>, String> {
    if !dir.exists() {
        return Ok(Vec::new());
    }

    let mut bosses = Vec::new();
    load_bosses_recursive(dir, &mut bosses)?;
    Ok(bosses)
}

/// Load all boss definitions with their file paths and categories
/// This is used by the timer editor to know where to save changes back
pub fn load_bosses_with_paths(dir: &Path) -> Result<Vec<BossWithPath>, String> {
    if !dir.exists() {
        return Ok(Vec::new());
    }

    let mut results = Vec::new();
    load_bosses_with_paths_recursive(dir, &mut results)?;
    Ok(results)
}

fn load_bosses_with_paths_recursive(current_dir: &Path, results: &mut Vec<BossWithPath>) -> Result<(), String> {
    let entries =
        fs::read_dir(current_dir).map_err(|e| format!("Failed to read directory {}: {}", current_dir.display(), e))?;

    for entry in entries.flatten() {
        let path = entry.path();

        if path.is_dir() {
            load_bosses_with_paths_recursive(&path, results)?;
        } else if path.extension().is_some_and(|ext| ext == "toml") {
            match load_bosses_from_file(&path) {
                Ok(file_bosses) => {
                    // Get category from [area] section in the TOML file
                    let category = load_area_config(&path)
                        .ok()
                        .flatten()
                        .map(|a| a.area_type.to_category())
                        .unwrap_or(AreaType::OpenWorld.to_category())
                        .to_string();

                    for boss in file_bosses {
                        results.push(BossWithPath {
                            boss,
                            file_path: path.clone(),
                            category: category.clone(),
                        });
                    }
                }
                Err(e) => {
                    tracing::warn!(error = %e, "Failed to load boss file with paths");
                }
            }
        }
    }

    Ok(())
}

fn load_bosses_recursive(dir: &Path, bosses: &mut Vec<BossEncounterDefinition>) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("Failed to read directory {}: {}", dir.display(), e))?;

    for entry in entries.flatten() {
        let path = entry.path();

        if path.is_dir() {
            load_bosses_recursive(&path, bosses)?;
        } else if path.extension().is_some_and(|ext| ext == "toml") {
            match load_bosses_from_file(&path) {
                Ok(file_bosses) => {
                    for boss in &file_bosses {
                        tracing::info!(boss = %boss.name, area = %boss.area_name, "Loaded boss definition");
                    }
                    bosses.extend(file_bosses);
                }
                Err(e) => {
                    tracing::warn!(error = %e, "Failed to load boss file");
                }
            }
        }
    }

    Ok(())
}

// ═══════════════════════════════════════════════════════════════════════════════
// Saving
// ═══════════════════════════════════════════════════════════════════════════════

/// Save a single boss definition to a TOML file
pub fn save_boss_to_file(boss: &BossEncounterDefinition, path: &Path) -> Result<(), String> {
    save_bosses_to_file(std::slice::from_ref(boss), path)
}

/// Save multiple boss definitions to a single TOML file
/// Preserves the existing [area] header if present
pub fn save_bosses_to_file(bosses: &[BossEncounterDefinition], path: &Path) -> Result<(), String> {
    save_bosses_to_file_with_area(bosses, path, None)
}

/// Save multiple boss definitions to a single TOML file, with an explicit [area] header.
/// If `area` is Some, it is written as the [area] header (used when creating custom overlay
/// files that need the area metadata from the bundled source).
/// If `area` is None, the existing [area] header is preserved from the file on disk.
pub fn save_bosses_to_file_with_area(
    bosses: &[BossEncounterDefinition],
    path: &Path,
    area: Option<AreaConfig>,
) -> Result<(), String> {
    let resolved_area = area.or_else(|| {
        if path.exists() {
            fs::read_to_string(path)
                .ok()
                .and_then(|content| toml::from_str::<BossConfig>(&content).ok())
                .and_then(|config| config.area)
        } else {
            None
        }
    });

    let config = BossConfig {
        area: resolved_area,
        bosses: bosses.to_vec(),
    };

    let content = toml::to_string(&config).map_err(|e| format!("Failed to serialize boss config: {}", e))?;

    // Ensure parent directory exists
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create directory {}: {}", parent.display(), e))?;
    }

    crate::atomic_write::write_atomic(path, content.as_bytes())
        .map_err(|e| format!("Failed to write {}: {}", path.display(), e))?;

    Ok(())
}

// ═══════════════════════════════════════════════════════════════════════════════
// Custom File Merging
// ═══════════════════════════════════════════════════════════════════════════════

/// Find the custom overlay file for a bundled file
/// e.g., dxun.toml -> dxun_custom.toml in user config dir
pub fn find_custom_file(bundled_path: &Path, user_dir: &Path) -> Option<PathBuf> {
    find_user_file(bundled_path, user_dir, "_custom.toml")
}

/// The user's `<stem><suffix>` for a bundled file: in its category folder, else the user dir root
pub(super) fn find_user_file(bundled_path: &Path, user_dir: &Path, suffix: &str) -> Option<PathBuf> {
    let name = format!("{}{suffix}", bundled_path.file_stem()?.to_str()?);
    let category = bundled_path.parent()?.file_name();
    category
        .map(|c| user_dir.join(c).join(&name))
        .into_iter()
        .chain([user_dir.join(&name)])
        .find(|p| p.exists())
}

/// Load bosses from a file, merging with custom overlay if the file is bundled.
/// If the file is already in the user config directory, it's loaded directly (no overlay).
pub fn load_bosses_with_custom(
    file_path: &Path,
    user_dir: Option<&Path>,
) -> Result<Vec<BossEncounterDefinition>, String> {
    load_bosses_with_custom_legacy(file_path, user_dir, false)
}

/// As [`load_bosses_with_custom`]; with `legacy` (dynamic boss timers off) the bosses in the bundled
/// `<stem>.legacy.toml` beside the file replace theirs by id before custom edits apply
pub fn load_bosses_with_custom_legacy(
    file_path: &Path,
    user_dir: Option<&Path>,
    legacy: bool,
) -> Result<Vec<BossEncounterDefinition>, String> {
    // Load definitions from the file
    let mut bosses = load_bosses_from_file(file_path)?;
    let replaced = match legacy {
        true => replace_with_legacy(&mut bosses, file_path),
        false => Vec::new(),
    };

    // Only look for custom overlay if this file is NOT already in the user directory
    // (user-created standalone encounters don't need overlays)
    let is_user_file = user_dir.is_some_and(|ud| {
        file_path
            .canonicalize()
            .ok()
            .zip(ud.canonicalize().ok())
            .is_some_and(|(fp, ud)| fp.starts_with(ud))
    });

    if !is_user_file && let Some(user_dir) = user_dir {
        // edits to a legacy boss come from the legacy custom file, the rest from the custom file
        let custom = find_custom_file(file_path, user_dir).and_then(|p| load_custom(&p));
        let legacy_custom = match replaced.is_empty() {
            true => None,
            false => find_user_file(file_path, user_dir, LEGACY_CUSTOM_SUFFIX).and_then(|p| load_custom(&p)),
        };
        let edits: Vec<_> = custom
            .into_iter()
            .flatten()
            .filter(|b| !replaced.contains(&b.id))
            .chain(legacy_custom.into_iter().flatten().filter(|b| replaced.contains(&b.id)))
            .collect();
        if !edits.is_empty() {
            bosses = merge_boss_lists(bosses, edits);
            // Rebuild indexes after merge (custom may have added entities)
            for boss in &mut bosses {
                boss.build_indexes();
            }
        }
    }

    Ok(bosses)
}

/// A user's custom file, logged and skipped when it fails to parse
fn load_custom(path: &Path) -> Option<Vec<BossEncounterDefinition>> {
    load_bosses_from_file(path)
        .inspect(|b| tracing::info!(count = b.len(), path = %path.display(), "Merging custom boss definitions"))
        .inspect_err(|e| tracing::warn!(path = %path.display(), error = %e, "Failed to load custom boss file"))
        .ok()
}

/// Merge two lists of boss definitions by ID
/// Custom entries replace or extend bundled entries
fn merge_boss_lists(
    mut bundled: Vec<BossEncounterDefinition>,
    custom: Vec<BossEncounterDefinition>,
) -> Vec<BossEncounterDefinition> {
    for custom_boss in custom {
        if let Some(base) = bundled.iter_mut().find(|b| b.id == custom_boss.id) {
            // Merge into existing boss
            merge_boss_definition(base, custom_boss);
        } else {
            // New boss from custom file
            bundled.push(custom_boss);
        }
    }
    bundled
}

/// Merge a custom boss definition into a base (bundled) definition
/// Element-level merging: matching IDs replace, new IDs append
pub fn merge_boss_definition(base: &mut BossEncounterDefinition, custom: BossEncounterDefinition) {
    // Merge timers by ID
    merge_by_id(&mut base.timers, custom.timers, |t| &t.id);

    // Merge challenges by ID
    merge_by_id(&mut base.challenges, custom.challenges, |c| &c.id);

    // Merge counters by ID
    merge_by_id(&mut base.counters, custom.counters, |c| &c.id);

    // Merge phases by ID
    merge_by_id(&mut base.phases, custom.phases, |p| &p.id);

    // Merge entities by name (entities use name as ID)
    merge_by_id(&mut base.entities, custom.entities, |e| &e.name);

    // Map order decides which entry an entity is on, so a custom list replaces the whole list
    if !custom.maps.is_empty() {
        base.maps = custom.maps;
    }

    // Merge boss-level fields
    if custom.notes.is_some() {
        base.notes = custom.notes;
    }

    // If custom explicitly disables the boss, propagate that
    if !custom.enabled {
        base.enabled = false;
    }

    // If custom marks boss as final, propagate that
    if custom.is_final_boss {
        base.is_final_boss = true;
    }
    if custom.is_optional_boss {
        base.is_optional_boss = true;
    }
}

/// Generic merge helper: replace matching IDs, append new ones
fn merge_by_id<T, F>(base: &mut Vec<T>, custom: Vec<T>, get_id: F)
where
    F: Fn(&T) -> &String,
{
    for custom_item in custom {
        let custom_id = get_id(&custom_item);
        if let Some(base_item) = base.iter_mut().find(|b| get_id(b) == custom_id) {
            // Replace with custom version
            *base_item = custom_item;
        } else {
            // Append new item
            base.push(custom_item);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsl::{ChallengeCondition, ChallengeMetric, EntityFilter};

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
        assert!(bosses[0].model_path.is_none());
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

        // Check phase trigger parsing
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

        // Verify area populated
        let area = config.area.as_ref().expect("Area should be present");
        assert_eq!(area.name, "Dread Palace");
        assert_eq!(area.area_id, 833575842743088);

        // Check challenge parsing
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
    fn test_load_bestia_fixture() {
        // Load the actual Dread Palace fixture file
        let path = std::path::Path::new("../test-log-files/fixtures/config/dread_palace.toml");
        if !path.exists() {
            eprintln!("Fixture file not found, skipping test");
            return;
        }

        let bosses = load_bosses_from_file(path).expect("Failed to load fixture");
        assert_eq!(bosses.len(), 1);

        let bestia = &bosses[0];
        assert_eq!(bestia.id, "bestia");
        assert_eq!(bestia.name, "Dread Master Bestia");

        // Entity roster (new format)
        assert_eq!(bestia.entities.len(), 4); // Bestia, Larva, Monster, Tentacle
        let boss_ids: Vec<i64> = bestia.boss_npc_ids().collect();
        assert_eq!(boss_ids, vec![3273941900591104_i64]);

        // Phases
        assert_eq!(bestia.phases.len(), 3);
        assert_eq!(bestia.phases[0].id, "monsters");
        assert_eq!(bestia.phases[1].id, "bestia");
        assert_eq!(bestia.phases[2].id, "burn");

        // Counters
        assert_eq!(bestia.counters.len(), 4); // larva_spawns, monster_spawns, monster_deaths, dread_scream

        // Challenges
        assert_eq!(bestia.challenges.len(), 5);
        assert_eq!(bestia.challenges[0].id, "boss_damage");
        assert_eq!(bestia.challenges[1].id, "add_damage");
        assert_eq!(bestia.challenges[2].id, "burn_phase_dps");
        assert_eq!(bestia.challenges[3].id, "boss_damage_taken");
        assert_eq!(bestia.challenges[4].id, "local_player_boss_damage");

        // Timers
        assert_eq!(bestia.timers.len(), 7);

        // Combat start timers
        let soft_enrage = &bestia.timers[0];
        assert_eq!(soft_enrage.id, "soft_enrage");
        assert_eq!(soft_enrage.duration_secs, 495.0);

        let a1 = &bestia.timers[1];
        assert_eq!(a1.id, "a1_tentacle");
        assert_eq!(a1.duration_secs, 15.0);

        // Chained timers
        let a2 = &bestia.timers[2];
        assert_eq!(a2.id, "a2_monster");
        assert!(matches!(
            &a2.trigger,
            crate::timers::TimerTrigger::TimerExpires { timer_id } if timer_id == "a1_tentacle"
        ));

        // Ability-based timers
        let swelling = &bestia.timers[4];
        assert_eq!(swelling.id, "swelling_despair");
        assert!(swelling.can_be_refreshed);
        assert!(matches!(
            &swelling.trigger,
            crate::timers::TimerTrigger::AbilityCast { abilities, .. }
                if abilities.len() == 1 && matches!(&abilities[0], crate::dsl::AbilitySelector::Id(3294098182111232))
        ));

        eprintln!("Successfully loaded Bestia fixture with {} timers", bestia.timers.len());
    }

    #[test]
    fn test_area_index_skips_custom_overlay_files() {
        // Custom overlay files (e.g., r4_anomaly_custom.toml) should NOT be indexed.
        // If they are, they overwrite the bundled entry for the same area_id,
        // causing load_bosses_with_custom to load from the (nearly empty) custom file
        // instead of the bundled file — losing all bosses and phases.
        let dir = std::env::temp_dir().join("baras_test_area_index_skip_custom");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        // Bundled-style file with a boss that has phases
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

        // Custom overlay file with just [area] header (no bosses)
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

        // Should have one entry for the area
        assert_eq!(index.len(), 1);
        let entry = index.get(&833571547775799).unwrap();

        // The entry should point to the bundled file, NOT the custom overlay
        assert_eq!(entry.file_path, bundled);

        // Cleanup
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn legacy_bosses_replace_bundled_ones_when_asked() {
        let dir = std::env::temp_dir().join(format!("baras_test_legacy_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let boss = |id: &str, timer: &str| {
            format!(
                "[[boss]]\nid = \"{id}\"\nname = \"{id}\"\n\n[[boss.timer]]\nid = \"{timer}\"\nname = \"T\"\ntrigger = {{ type = \"combat_start\" }}\nduration_secs = 10.0\n"
            )
        };
        let bundled = dir.join("op.toml");
        fs::write(
            &bundled,
            format!(
                "[area]\nname = \"Op\"\narea_id = 7\n\n{}\n{}",
                boss("rev", "new"),
                boss("other", "kept")
            ),
        )
        .unwrap();
        fs::write(dir.join("op.legacy.toml"), boss("rev", "old")).unwrap();
        let timers = |legacy: bool| -> Vec<(String, String)> {
            load_bosses_with_custom_legacy(&bundled, None, legacy)
                .unwrap()
                .iter()
                .flat_map(|b| b.timers.iter().map(|t| (b.id.clone(), t.id.clone())))
                .collect()
        };
        let pair = |b: &str, t: &str| (b.to_string(), t.to_string());
        assert_eq!(timers(false), vec![pair("rev", "new"), pair("other", "kept")]);
        assert_eq!(timers(true), vec![pair("rev", "old"), pair("other", "kept")]);
        let rev = load_bosses_with_custom_legacy(&bundled, None, true).unwrap().remove(0);
        assert_eq!(
            (rev.area_name.as_str(), rev.area_id),
            ("Op", 7),
            "keeps the bundled area"
        );
        assert_eq!(
            build_area_index(&dir).unwrap().len(),
            1,
            "the legacy file is no area of its own"
        );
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

        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("definitions");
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
}
