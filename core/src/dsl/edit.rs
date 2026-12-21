//! Reading definition files for the encounter editor, which writes them back. A file the editor
//! cannot read is never treated as empty: that would overwrite the user's edits

use std::path::Path;

use super::BossEncounterDefinition;
use super::loader::parse_bosses_file;

/// The bosses in a file the editor is about to write back: none when it does not exist yet, an
/// error (refuse the edit) when it cannot be read. Opens files the live loader rejects for a
/// dynamic timer conflict, so the editor can fix them
pub fn load_bosses_for_edit(path: &Path) -> Result<Vec<BossEncounterDefinition>, String> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    parse_bosses_file(path).map_err(|e| format!("Not saved, so your edits in it are kept. {e}"))
}

/// A custom entry holding nothing but the boss's identity: no items and no boss-level edits
pub fn is_bare_boss_entry(boss: &BossEncounterDefinition) -> bool {
    let identity = BossEncounterDefinition {
        id: boss.id.clone(),
        name: boss.name.clone(),
        area_name: boss.area_name.clone(),
        area_id: boss.area_id,
        area_type: boss.area_type,
        ..Default::default()
    };
    let as_toml = |b: &BossEncounterDefinition| toml::to_string(b).ok();
    as_toml(boss).is_some_and(|t| Some(t) == as_toml(&identity))
}

#[cfg(test)]
#[path = "edit_tests.rs"]
mod tests;

/// Lowercase ID from a display name: alphanumeric runs joined by single underscores
pub fn slugify(name: &str) -> String {
    name.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .collect::<String>()
        .split('_')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("_")
}
