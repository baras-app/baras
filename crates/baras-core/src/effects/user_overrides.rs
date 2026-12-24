//! User effect overrides (`definitions/effects.toml`).
//! An entry whose `id` matches a bundled effect stores only the top-level keys
//! that differ from bundled (each replaces the bundled value whole), plus
//! `reset = [..]` for bundled keys the user cleared. Any other entry is a full
//! custom definition. v1 files held full copies and are migrated on load.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;
use toml::{Table, Value};

use super::{DefinitionSet, EFFECTS_DSL_VERSION, EffectDefinition};
use crate::dsl::first_version;

/// Layout of this file (sparse entries since 2), apart from the language its entries are written in
const FILE_VERSION: u32 = 2;
const RESET_KEY: &str = "reset";

#[derive(Debug, Error)]
pub enum UserEffectsError {
    #[error("IO error at {0}")]
    Io(PathBuf, #[source] std::io::Error),
    #[error("parse error in {0}")]
    Parse(PathBuf, #[source] toml::de::Error),
    #[error("{0} was saved by a newer version of BARAS (format {1}); update to edit it")]
    Newer(PathBuf, u32),
    #[error("serialization error")]
    Serialize(#[from] toml::ser::Error),
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct UserEffectsFile {
    #[serde(default)]
    version: u32,
    #[serde(default = "first_version")]
    dsl_version: u32,
    #[serde(default, rename = "effect")]
    entries: Vec<Table>,
}

#[derive(Deserialize)]
struct FileVersions {
    #[serde(default)]
    version: u32,
    #[serde(default = "first_version")]
    dsl_version: u32,
}

/// The version that is too new and the one supported. Read on its own: a newer file may not parse as this
/// version's shape
pub(crate) fn newer(content: &str) -> Option<(u32, u32)> {
    let file = toml::from_str::<FileVersions>(content).ok()?;
    [(file.version, FILE_VERSION), (file.dsl_version, EFFECTS_DSL_VERSION)]
        .into_iter()
        .find(|(version, supported)| version > supported)
}

fn refuse_newer(path: &Path, content: &str) -> Result<(), UserEffectsError> {
    match newer(content) {
        Some((version, _)) => Err(UserEffectsError::Newer(path.to_path_buf(), version)),
        None => Ok(()),
    }
}

/// An entry as it would load
pub(crate) struct Preview {
    pub id: String,
    /// Fields of the bundled effect it changes or clears
    pub changes: Vec<String>,
    pub effect: Result<EffectDefinition, toml::de::Error>,
}

/// Reads the file without migrating or writing it
pub(crate) fn preview(content: &str, bundled: &DefinitionSet) -> Result<Vec<Preview>, toml::de::Error> {
    let file: UserEffectsFile = toml::from_str(content)?;
    let preview = |entry: &Table| {
        let id = entry_id(entry).unwrap_or_default().to_string();
        let base = bundled.get(&id);
        let changed = entry.keys().filter(|k| *k != "id" && *k != RESET_KEY).cloned();
        let cleared = entry.get(RESET_KEY).and_then(Value::as_array).into_iter().flatten();
        let changes = match base {
            Some(_) => changed
                .chain(cleared.filter_map(|k| Some(format!("no {}", k.as_str()?))))
                .collect(),
            None => Vec::new(),
        };
        Preview {
            effect: merge(entry, base),
            id,
            changes,
        }
    };
    Ok(file.entries.iter().map(preview).collect())
}

#[derive(Debug, Clone, Default)]
pub struct UserEffects {
    entries: Vec<Table>,
}

impl UserEffects {
    pub fn default_path() -> Option<PathBuf> {
        crate::paths::definitions_dir().map(|p| p.join("effects.toml"))
    }

    pub fn load(path: &Path, bundled: &DefinitionSet) -> Result<Self, UserEffectsError> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let content = std::fs::read_to_string(path).map_err(|e| UserEffectsError::Io(path.to_path_buf(), e))?;
        refuse_newer(path, &content)?;
        let file: UserEffectsFile = match toml::from_str(&content) {
            Ok(f) => f,
            Err(e) => {
                let _ = std::fs::rename(path, path.with_extension("toml.bak"));
                return Err(UserEffectsError::Parse(path.to_path_buf(), e));
            }
        };

        match file.version {
            FILE_VERSION => Ok(Self { entries: file.entries }),
            // A hand-written file without a version holds full or sparse entries; the migration takes both
            0 | 1 if bundled.is_empty() => {
                tracing::warn!("Bundled effects missing, deferring the user effects migration");
                Ok(Self { entries: file.entries })
            }
            0 | 1 => {
                let migrated = Self::migrate_v1(file.entries, bundled);
                std::fs::copy(path, path.with_extension("toml.v1.bak"))
                    .map_err(|e| UserEffectsError::Io(path.to_path_buf(), e))?;
                migrated.save(path)?;
                tracing::info!(
                    count = migrated.entries.len(),
                    "Migrated user effects to sparse overrides"
                );
                Ok(migrated)
            }
            version => Err(UserEffectsError::Newer(path.to_path_buf(), version)),
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), UserEffectsError> {
        if let Ok(content) = std::fs::read_to_string(path) {
            refuse_newer(path, &content)?;
        }
        if self.entries.is_empty() {
            if path.exists() {
                std::fs::remove_file(path).map_err(|e| UserEffectsError::Io(path.to_path_buf(), e))?;
            }
            return Ok(());
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| UserEffectsError::Io(path.to_path_buf(), e))?;
        }
        let file = UserEffectsFile {
            version: FILE_VERSION,
            dsl_version: EFFECTS_DSL_VERSION,
            entries: self.entries.clone(),
        };
        let content = toml::to_string_pretty(&file)?;
        crate::atomic_write::write_atomic(path, content.as_bytes())
            .map_err(|e| UserEffectsError::Io(path.to_path_buf(), e))
    }

    fn migrate_v1(entries: Vec<Table>, bundled: &DefinitionSet) -> Self {
        let mut out = Self::default();
        for table in entries {
            match Value::Table(table.clone()).try_into::<EffectDefinition>() {
                Ok(def) => out.upsert(&def, bundled.get(&def.id)),
                Err(e) => {
                    tracing::warn!(error = %e, "Keeping unparseable v1 user effect as-is");
                    out.entries.push(table);
                }
            }
        }
        out
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn contains(&self, id: &str) -> bool {
        self.position(id).is_some()
    }

    fn position(&self, id: &str) -> Option<usize> {
        self.entries.iter().position(|t| entry_id(t) == Some(id))
    }

    pub fn upsert(&mut self, def: &EffectDefinition, bundled: Option<&EffectDefinition>) {
        let entry = match bundled {
            Some(b) => diff(def, b),
            None => to_table(def),
        };
        match (self.position(&def.id), entry) {
            (Some(i), Some(e)) => self.entries[i] = e,
            (None, Some(e)) => self.entries.push(e),
            (Some(i), None) => {
                self.entries.remove(i);
            }
            (None, None) => {}
        }
    }

    pub fn remove(&mut self, id: &str) -> bool {
        self.position(id).map(|i| self.entries.remove(i)).is_some()
    }

    pub fn resolve(&self, bundled: &DefinitionSet) -> Vec<EffectDefinition> {
        self.entries
            .iter()
            .filter_map(|entry| {
                let id = entry_id(entry)?;
                let base = bundled.get(id);
                if base.is_none() && entry.contains_key(RESET_KEY) {
                    tracing::warn!(id, "Skipping user override of a bundled effect that no longer exists");
                    return None;
                }
                merge(entry, base)
                    .inspect_err(|e| tracing::warn!(id, error = %e, "Skipping invalid user effect"))
                    .ok()
            })
            .collect()
    }

    pub fn apply(&self, bundled: &DefinitionSet) -> DefinitionSet {
        let mut set = bundled.clone();
        set.add_definitions(self.resolve(bundled), true);
        set
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// Diff / merge
// ═══════════════════════════════════════════════════════════════════════════

fn entry_id(t: &Table) -> Option<&str> {
    t.get("id").and_then(Value::as_str)
}

fn to_table(def: &EffectDefinition) -> Option<Table> {
    Table::try_from(def)
        .inspect_err(|e| tracing::error!(id = def.id, error = %e, "Failed to serialize effect"))
        .ok()
}

/// Tables diffed one level down (cleared sub-keys reset as `key.sub`), so the
/// `audio.enabled` toggle does not pin the bundled sound, offset and countdown
const NESTED_KEYS: &[&str] = &["audio"];

fn diff_table(user: &Table, base: &Table, prefix: &str, out: &mut Table, reset: &mut Vec<Value>) {
    for (k, v) in user.iter().filter(|(k, _)| *k != "id") {
        match (v, base.get(k)) {
            (Value::Table(sub), Some(Value::Table(base_sub)))
                if prefix.is_empty() && NESTED_KEYS.contains(&k.as_str()) =>
            {
                let mut sub_out = Table::new();
                diff_table(sub, base_sub, k, &mut sub_out, reset);
                if !sub_out.is_empty() {
                    out.insert(k.clone(), Value::Table(sub_out));
                }
            }
            (v, b) if b != Some(v) => {
                out.insert(k.clone(), v.clone());
            }
            _ => {}
        }
    }
    let path = |k: &str| match prefix {
        "" => k.to_string(),
        p => format!("{p}.{k}"),
    };
    reset.extend(
        base.keys()
            .filter(|k| !user.contains_key(*k))
            .map(|k| Value::String(path(k))),
    );
}

fn diff(def: &EffectDefinition, bundled: &EffectDefinition) -> Option<Table> {
    let (user, base) = (to_table(def)?, to_table(bundled)?);
    let mut out = Table::new();
    out.insert("id".into(), Value::String(def.id.clone()));
    let mut reset = Vec::new();
    diff_table(&user, &base, "", &mut out, &mut reset);
    if out.len() == 1 && reset.is_empty() {
        return None;
    }
    // Every bundled override carries `reset` (possibly empty) so it stays
    // recognizable as an override if the bundled effect disappears
    out.insert(RESET_KEY.into(), Value::Array(reset));
    Some(out)
}

fn merge(entry: &Table, bundled: Option<&EffectDefinition>) -> Result<EffectDefinition, toml::de::Error> {
    let mut table = bundled.and_then(to_table).unwrap_or_default();
    if let Some(reset) = entry.get(RESET_KEY).and_then(Value::as_array) {
        for key in reset.iter().filter_map(Value::as_str) {
            match key.split_once('.') {
                Some((k, sub)) => {
                    if let Some(Value::Table(t)) = table.get_mut(k) {
                        t.remove(sub);
                    }
                }
                None => {
                    table.remove(key);
                }
            }
        }
    }
    for (k, v) in entry.iter().filter(|(k, _)| *k != RESET_KEY) {
        match (table.get_mut(k), v) {
            (Some(Value::Table(base)), Value::Table(sub)) if NESTED_KEYS.contains(&k.as_str()) => {
                base.extend(sub.clone());
            }
            _ => {
                table.insert(k.clone(), v.clone());
            }
        }
    }
    Value::Table(table).try_into()
}

pub fn eq_ignoring_toggles(a: &EffectDefinition, b: &EffectDefinition) -> bool {
    let mut a = a.clone();
    a.enabled = b.enabled;
    a.audio.enabled = b.audio.enabled;
    to_table(&a) == to_table(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bundled() -> DefinitionSet {
        let src = r#"
            version = 1
            [[effect]]
            id = "probe"
            name = "Probe"
            color = [1, 2, 3, 255]
            duration_secs = 20.0
            [effect.trigger]
            type = "effect_applied"
            effects = [42]
        "#;
        let cfg: super::super::DefinitionConfig = toml::from_str(src).unwrap();
        let mut set = DefinitionSet::new();
        set.add_definitions(cfg.effects, false);
        set
    }

    #[test]
    fn toggle_and_reset_round_trip() {
        let set = bundled();
        let mut def = set.get("probe").unwrap().clone();
        def.enabled = false;
        def.color = None;

        let mut user = UserEffects::default();
        user.upsert(&def, set.get("probe"));
        let entry = &user.entries[0];
        assert_eq!(entry.len(), 3, "{entry:?}"); // id, enabled, reset
        assert_eq!(entry["reset"].as_array().unwrap(), &vec![Value::from("color")]);

        let resolved = &user.resolve(&set)[0];
        assert!(!resolved.enabled && resolved.color.is_none());
        assert_eq!(resolved.duration_secs, Some(20.0));

        let mut back = resolved.clone();
        back.enabled = true;
        back.color = Some([1, 2, 3, 255]);
        user.upsert(&back, set.get("probe"));
        assert!(user.is_empty());
    }

    #[test]
    fn a_file_from_a_newer_version_is_refused_and_left_alone() {
        let dir = std::env::temp_dir().join(format!("baras-newer-effects-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("effects.toml");
        for content in [
            format!("version = {}\n[[effect]]\nid = \"probe\"\n", FILE_VERSION + 1),
            format!("version = {}\n[effect]\nprobe = {{}}\n", FILE_VERSION + 1),
            format!("version = {FILE_VERSION}\ndsl_version = {}\n", EFFECTS_DSL_VERSION + 1),
        ] {
            std::fs::write(&path, &content).unwrap();
            assert!(matches!(
                UserEffects::load(&path, &bundled()),
                Err(UserEffectsError::Newer(..))
            ));
            assert!(UserEffects::default().save(&path).is_err());
            assert_eq!(std::fs::read_to_string(&path).unwrap(), content);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn toggles_are_not_material() {
        let set = bundled();
        let base = set.get("probe").unwrap();
        let mut def = base.clone();
        def.enabled = false;
        def.audio.enabled = true;
        assert!(eq_ignoring_toggles(&def, base));
        def.duration_secs = Some(5.0);
        assert!(!eq_ignoring_toggles(&def, base));
    }
}
