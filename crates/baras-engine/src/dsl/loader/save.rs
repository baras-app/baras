use std::fs;
use std::path::Path;

use crate::dsl::rules::refuse_bad_bosses;
use crate::dsl::version::{parse_unchecked, refuse_newer};
use crate::dsl::{AreaConfig, BossConfig, BossEncounterDefinition, ENCOUNTER_DSL_VERSION};

pub fn save_bosses_to_file(bosses: &[BossEncounterDefinition], path: &Path) -> Result<(), String> {
    save_bosses_to_file_with_area(bosses, path, None)
}

/// `Some(area)` is written as the header (custom files taking the bundled source's metadata);
/// `None` preserves the header on disk.
pub fn save_bosses_to_file_with_area(
    bosses: &[BossEncounterDefinition],
    path: &Path,
    area: Option<AreaConfig>,
) -> Result<(), String> {
    let on_disk = fs::read_to_string(path).ok();
    if let Some(content) = &on_disk {
        refuse_newer(content).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    refuse_bad_bosses(bosses).map_err(|e| format!("Not saved. {e}"))?;
    let resolved_area = area.or_else(|| parse_unchecked(on_disk.as_deref()?).ok()?.area);

    let config = BossConfig {
        version: ENCOUNTER_DSL_VERSION,
        area: resolved_area,
        bosses: bosses.to_vec(),
    };

    let content = toml::to_string(&config).map_err(|e| format!("Failed to serialize boss config: {}", e))?;

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create directory {}: {}", parent.display(), e))?;
    }

    crate::atomic_write::write_atomic(path, content.as_bytes())
        .map_err(|e| format!("Failed to write {}: {}", path.display(), e))?;

    Ok(())
}
