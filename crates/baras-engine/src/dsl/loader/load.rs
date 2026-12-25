use crate::shown;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::{fs, io};

use super::index::{ANY_AREA_ID, AreaIndex, definition_files};
use crate::dsl::{
    AreaConfig, AreaType, BossConfig, BossEncounterDefinition, DslError, Level, LoadedBoss, Problem, parse_boss_config,
};

#[derive(Debug, Clone)]
pub struct BossWithPath {
    pub boss: BossEncounterDefinition,
    pub file_path: PathBuf,
    pub category: String, // "operations", "flashpoints", "lair_bosses"
}

pub(crate) fn load_area_bosses(index: &AreaIndex, area_id: i64, user_dir: Option<&Path>) -> Option<Vec<LoadedBoss>> {
    let entry = index.get(&area_id).or_else(|| index.get(&ANY_AREA_ID))?;
    load_bosses_with_custom(&entry.file_path, user_dir)
        .map(|bosses| LoadedBoss::for_file(bosses, &entry.file_path))
        .map_err(
            |e| tracing::warn!(area_id, path = %shown(&entry.file_path), error = %e, "Bosses of the area not loaded: its fights get no boss, phases or timers"),
        )
        .ok()
}

pub fn load_bosses_from_file(path: &Path) -> Result<Vec<BossEncounterDefinition>, String> {
    let bosses = parse_bosses_file(path)?;
    refuse_dynamic_state(&bosses).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(bosses)
}

pub(in crate::dsl) fn refuse_dynamic_state(bosses: &[BossEncounterDefinition]) -> Result<(), DslError> {
    for boss in bosses {
        if let Some(timer) = boss.dynamic_timer_conflicts().first() {
            return Err(DslError::DynamicTimerFeedsState {
                boss: boss.id.clone(),
                timer: timer.to_string(),
            });
        }
    }
    Ok(())
}

/// A definition file or a boss model, from disk or from the ones inside the program
pub(crate) fn read_definition(path: &Path) -> io::Result<Cow<'static, str>> {
    #[cfg(feature = "bundled")]
    if let Some(text) = crate::dsl::bundled::text(path) {
        return Ok(Cow::Borrowed(text));
    }
    fs::read_to_string(path).map(Cow::Owned)
}

/// The boss model that belongs to a definition file
pub(crate) fn model_path_for(definition: &Path) -> PathBuf {
    definition.with_extension("model.json")
}

pub(in crate::dsl) fn definition_exists(path: &Path) -> bool {
    #[cfg(feature = "bundled")]
    if crate::dsl::bundled::text(path).is_some() {
        return true;
    }
    path.exists()
}

pub(crate) fn read_boss_config(path: &Path) -> Result<BossConfig, String> {
    let content = read_definition(path).map_err(|e| format!("Failed to read {}: {}", path.display(), e))?;
    parse_boss_config(&content).map_err(|e| match e {
        DslError::Newer { .. } => format!("{}: {e}", path.display()),
        e => format!("Failed to parse {}: {e}", path.display()),
    })
}

pub(in crate::dsl) fn parse_bosses_file(path: &Path) -> Result<Vec<BossEncounterDefinition>, String> {
    let config = read_boss_config(path)?;
    Ok(bosses_in_area(config.bosses, config.area.as_ref()))
}

pub(in crate::dsl) fn bosses_in_area(
    mut bosses: Vec<BossEncounterDefinition>,
    area: Option<&AreaConfig>,
) -> Vec<BossEncounterDefinition> {
    if let Some(area) = area {
        for boss in &mut bosses {
            if boss.area_name.is_empty() {
                boss.area_name = area.name.clone();
            }
            if boss.area_id == 0 {
                boss.area_id = area.area_id;
            }
            boss.area_type = area.area_type;
        }
    }
    bosses
}

pub fn load_area_config(path: &Path) -> Result<Option<AreaConfig>, String> {
    Ok(read_boss_config(path)?.area)
}

pub fn load_bosses_with_paths(dir: &Path) -> Result<Vec<BossWithPath>, String> {
    let mut results = Vec::new();
    let mut problems = Vec::new();
    for path in definition_files(dir)? {
        match load_bosses_from_file(&path) {
            Ok(file_bosses) => {
                let category = load_area_config(&path)
                    .ok()
                    .flatten()
                    .map(|a| a.area_type.to_category())
                    .unwrap_or(AreaType::OpenWorld.to_category())
                    .to_string();

                results.extend(file_bosses.into_iter().map(|boss| BossWithPath {
                    boss,
                    file_path: path.clone(),
                    category: category.clone(),
                }));
            }
            Err(e) => problems.push(Problem::of_file(&path, Level::Error, "unreadable", e)),
        }
    }
    problems.iter().for_each(Problem::log);
    Ok(results)
}

// ═══════════════════════════════════════════════════════════════════════════════
// Custom File Merging
// ═══════════════════════════════════════════════════════════════════════════════

pub fn find_custom_file(bundled_path: &Path, user_dir: &Path) -> Option<PathBuf> {
    find_user_file(bundled_path, user_dir, "_custom.toml")
}

fn find_user_file(bundled_path: &Path, user_dir: &Path, suffix: &str) -> Option<PathBuf> {
    let name = format!("{}{suffix}", bundled_path.file_stem()?.to_str()?);
    let category = bundled_path.parent()?.file_name();
    category
        .map(|c| user_dir.join(c).join(&name))
        .into_iter()
        .chain([user_dir.join(&name)])
        .find(|p| p.exists())
        .or_else(|| in_a_subfolder(user_dir, &name))
}

/// The app ships its definitions in one folder, so there `bundled_path` does not say which subfolder to look in
fn in_a_subfolder(dir: &Path, name: &str) -> Option<PathBuf> {
    let mut found: Vec<PathBuf> = fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|entry| entry.path().join(name))
        .filter(|p| p.is_file())
        .collect();
    found.sort();
    found.into_iter().next()
}

pub fn load_bosses_with_custom(
    file_path: &Path,
    user_dir: Option<&Path>,
) -> Result<Vec<BossEncounterDefinition>, String> {
    let (bosses, problems) = load_merged(file_path, user_dir)?;
    problems.iter().for_each(Problem::log);
    Ok(bosses)
}

/// As [`load_bosses_with_custom`], with the overlays that were skipped instead of log lines
pub fn load_merged(
    file_path: &Path,
    user_dir: Option<&Path>,
) -> Result<(Vec<BossEncounterDefinition>, Vec<Problem>), String> {
    let mut problems = Vec::new();
    let mut bosses = load_bosses_from_file(file_path)?;

    let is_user_file = user_dir.is_some_and(|ud| {
        file_path
            .canonicalize()
            .ok()
            .zip(ud.canonicalize().ok())
            .is_some_and(|(fp, ud)| fp.starts_with(ud))
    });

    if !is_user_file
        && let Some(user_dir) = user_dir
        && let Some(custom) = find_custom_file(file_path, user_dir).and_then(|p| load_custom(&p, &mut problems))
    {
        bosses = merge_boss_lists(bosses, custom);
    }

    Ok((bosses, problems))
}

fn load_custom(path: &Path, problems: &mut Vec<Problem>) -> Option<Vec<BossEncounterDefinition>> {
    load_bosses_from_file(path)
        .inspect(|b| tracing::info!(count = b.len(), path = %shown(path), "Merging custom boss definitions"))
        .map_err(|e| problems.push(Problem::of_file(path, Level::Error, "unreadable", e)))
        .ok()
}

fn merge_boss_lists(
    mut bundled: Vec<BossEncounterDefinition>,
    custom: Vec<BossEncounterDefinition>,
) -> Vec<BossEncounterDefinition> {
    for custom_boss in custom {
        if let Some(base) = bundled.iter_mut().find(|b| b.id == custom_boss.id) {
            merge_boss_definition(base, custom_boss);
        } else {
            bundled.push(custom_boss);
        }
    }
    bundled
}

pub fn merge_boss_definition(base: &mut BossEncounterDefinition, mut custom: BossEncounterDefinition) {
    merge_by_id(&mut base.timers, custom.timers, |t| &t.id);

    merge_by_id(&mut base.challenges, custom.challenges, |c| &c.id);

    merge_by_id(&mut base.counters, custom.counters, |c| &c.id);

    merge_by_id(&mut base.phases, custom.phases, |p| &p.id);

    // Copies saved before the field existed would otherwise stop the boss from ever being killed
    for entity in custom.entities.iter_mut().filter(|e| e.is_kill_target.is_none()) {
        entity.is_kill_target = base
            .entities
            .iter()
            .find(|e| e.name == entity.name)
            .and_then(|e| e.is_kill_target);
    }
    merge_by_id(&mut base.entities, custom.entities, |e| &e.name);

    // Map order decides which entry an entity is on, so a custom list replaces the whole list
    if !custom.maps.is_empty() {
        base.maps = custom.maps;
    }

    if custom.notes.is_some() {
        base.notes = custom.notes;
    }

    if !custom.enabled {
        base.enabled = false;
    }

    if custom.is_final_boss {
        base.is_final_boss = true;
    }
    if custom.is_optional_boss {
        base.is_optional_boss = true;
    }
}

fn merge_by_id<T, F>(base: &mut Vec<T>, custom: Vec<T>, get_id: F)
where
    F: Fn(&T) -> &String,
{
    for custom_item in custom {
        let custom_id = get_id(&custom_item);
        if let Some(base_item) = base.iter_mut().find(|b| get_id(b) == custom_id) {
            *base_item = custom_item;
        } else {
            base.push(custom_item);
        }
    }
}
