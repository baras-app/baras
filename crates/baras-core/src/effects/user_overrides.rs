//! User effect overrides (`definitions/effects.toml`).
//! An entry whose `id` matches a bundled effect stores only the top-level keys
//! that differ from bundled (each replaces the bundled value whole), plus
//! `reset = [..]` for bundled keys the user cleared. Any other entry is a full
//! custom definition. v1 files held full copies and are migrated on load.
//! People edit this file by hand: one that cannot be read is an error and stays as it is, never an empty set.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;
use toml::{Table, Value};

use super::{DefinitionSet, EFFECTS_DSL_VERSION, EffectDefinition};
use crate::dsl::check::refuse_bad_effects;
use crate::dsl::{DslError, first_version};

/// Layout of this file (sparse entries since 2), apart from the language its entries are written in
pub(crate) const FILE_VERSION: u32 = 2;
pub(crate) const FILE_NAME: &str = "effects.toml";
const RESET_KEY: &str = "reset";

#[derive(Debug, Error)]
pub enum UserEffectsError {
    #[error("could not read or write {0}: {1}")]
    Io(PathBuf, #[source] std::io::Error),
    #[error("{0} has a mistake. It is left as it is, and your effects in it are not used until it is fixed: {1}")]
    Parse(PathBuf, #[source] toml::de::Error),
    #[error("{0} was saved by a newer version of BARAS (format {1}); update to edit it")]
    Newer(PathBuf, u32),
    #[error("serialization error")]
    Serialize(#[from] toml::ser::Error),
}

/// Saving writes only these fields: `[[effects]]` must not read as an empty file
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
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

/// None when there is no file yet
fn read_file(path: &Path) -> Result<Option<UserEffectsFile>, UserEffectsError> {
    let content = match std::fs::read_to_string(path) {
        Ok(content) => content,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(UserEffectsError::Io(path.to_path_buf(), e)),
    };
    if let Some((version, _)) = newer(&content) {
        return Err(UserEffectsError::Newer(path.to_path_buf(), version));
    }
    toml::from_str(&content)
        .map(Some)
        .map_err(|e| UserEffectsError::Parse(path.to_path_buf(), e))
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
        crate::paths::definitions_dir().map(|p| p.join(FILE_NAME))
    }

    /// Migrates a version 1 file on disk, after a copy of it
    pub fn load(path: &Path, bundled: &DefinitionSet) -> Result<Self, UserEffectsError> {
        let (user, is_migrated) = Self::open(path, bundled)?;
        if is_migrated {
            std::fs::copy(path, path.with_extension("toml.v1.bak"))
                .map_err(|e| UserEffectsError::Io(path.to_path_buf(), e))?;
            user.save(path)?;
            tracing::info!(count = user.entries.len(), "Migrated user effects to sparse overrides");
        }
        Ok(user)
    }

    /// As [`Self::load`], and writes nothing
    pub fn read(path: &Path, bundled: &DefinitionSet) -> Result<Self, UserEffectsError> {
        Ok(Self::open(path, bundled)?.0)
    }

    /// With whether the file is still in the old layout
    fn open(path: &Path, bundled: &DefinitionSet) -> Result<(Self, bool), UserEffectsError> {
        let file = read_file(path)?.unwrap_or(UserEffectsFile {
            version: FILE_VERSION,
            ..Default::default()
        });
        if file.version == FILE_VERSION {
            return Ok((Self { entries: file.entries }, false));
        }
        // A hand-written file without a version holds full or sparse entries; the migration takes both
        if bundled.is_empty() {
            tracing::warn!("Bundled effects missing, deferring the user effects migration");
            return Ok((Self { entries: file.entries }, false));
        }
        Ok((Self::migrate_v1(file.entries, bundled), true))
    }

    /// Refuses to replace a file it cannot read
    pub fn save(&self, path: &Path) -> Result<(), UserEffectsError> {
        read_file(path)?;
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
            let upserted = Value::Table(table.clone())
                .try_into::<EffectDefinition>()
                .map_err(DslError::from)
                .and_then(|def| out.upsert(&def, bundled.get(&def.id)));
            match upserted {
                Ok(()) => {}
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

    pub fn upsert(&mut self, def: &EffectDefinition, bundled: Option<&EffectDefinition>) -> Result<(), DslError> {
        refuse_bad_effects(std::slice::from_ref(def))?;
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
        Ok(())
    }

    pub fn remove(&mut self, id: &str) -> bool {
        self.position(id).map(|i| self.entries.remove(i)).is_some()
    }

    pub fn resolve(&self, bundled: &DefinitionSet) -> Vec<EffectDefinition> {
        let (effects, skipped) = self.resolve_with_skipped(bundled);
        for (id, reason) in skipped {
            tracing::warn!(id, reason, "Skipping a user effect");
        }
        effects
    }

    /// The effects, and the id of every entry that gives none with the reason
    pub(crate) fn resolve_with_skipped(
        &self,
        bundled: &DefinitionSet,
    ) -> (Vec<EffectDefinition>, Vec<(String, String)>) {
        let (mut effects, mut skipped) = (Vec::new(), Vec::new());
        for entry in &self.entries {
            match resolve_entry(entry, bundled) {
                Ok(effect) => effects.push(effect),
                Err(reason) => skipped.push((entry_id(entry).unwrap_or("effect without an id").to_string(), reason)),
            }
        }
        (effects, skipped)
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

fn resolve_entry(entry: &Table, bundled: &DefinitionSet) -> Result<EffectDefinition, String> {
    let base = entry_id(entry).and_then(|id| bundled.get(id));
    if base.is_none() && entry.contains_key(RESET_KEY) {
        return Err("it changes a bundled effect that does not exist".to_string());
    }
    let effect = merge(entry, base).map_err(|e| e.message().to_string())?;
    refuse_bad_effects(std::slice::from_ref(&effect)).map_err(|e| e.to_string())?;
    Ok(effect)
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
        user.upsert(&def, set.get("probe")).unwrap();
        let entry = &user.entries[0];
        assert_eq!(entry.len(), 3, "{entry:?}"); // id, enabled, reset
        assert_eq!(entry["reset"].as_array().unwrap(), &vec![Value::from("color")]);

        let resolved = &user.resolve(&set)[0];
        assert!(!resolved.enabled && resolved.color.is_none());
        assert_eq!(resolved.duration_secs, Some(20.0));

        let mut back = resolved.clone();
        back.enabled = true;
        back.color = Some([1, 2, 3, 255]);
        user.upsert(&back, set.get("probe")).unwrap();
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
    fn a_file_with_a_mistake_is_an_error_and_never_touched() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE_NAME);
        let mut mine = UserEffects::default();
        let mut def = bundled().get("probe").unwrap().clone();
        def.enabled = false;
        mine.upsert(&def, bundled().get("probe")).unwrap();
        for content in [
            "version = 2\n[[effect]]\nid = \"probe\"\ncolor = [1, 2\n",
            "version = 1\n[[effect]]\nid = \n",
            "version = 2\n[[effects]]\nid = \"probe\"\nenabled = false\n",
            "version = 2\neffect = \"probe\"\n",
        ] {
            std::fs::write(&path, content).unwrap();
            assert!(matches!(
                UserEffects::load(&path, &bundled()),
                Err(UserEffectsError::Parse(..))
            ));
            assert!(mine.save(&path).is_err());
            assert!(UserEffects::default().save(&path).is_err());
            assert_eq!(std::fs::read_to_string(&path).unwrap(), content);
            assert_eq!(
                std::fs::read_dir(dir.path()).unwrap().count(),
                1,
                "no backup, no rename"
            );
        }
        std::fs::write(&path, [0xff, 0xfe]).unwrap();
        assert!(UserEffects::load(&path, &bundled()).is_err());
        assert!(mine.save(&path).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), [0xff, 0xfe]);
    }

    #[test]
    fn reading_an_old_file_gives_what_loading_it_does_and_leaves_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE_NAME);
        let content = r#"version = 1
[[effect]]
id = "probe"
name = "Mine"
duration_secs = 20.0
trigger = { type = "effect_applied", effects = [42] }
"#;
        std::fs::write(&path, content).unwrap();
        let read = UserEffects::read(&path, &bundled()).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), content);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);

        let loaded = UserEffects::load(&path, &bundled()).unwrap();
        assert_eq!(read.entries, loaded.entries);
        let backup = path.with_extension("toml.v1.bak");
        assert_eq!(std::fs::read_to_string(backup).unwrap(), content);
        let effect = &UserEffects::load(&path, &bundled()).unwrap().resolve(&bundled())[0];
        assert_eq!((effect.name.as_str(), effect.color), ("Mine", None));
    }

    #[test]
    fn a_number_no_effect_can_use_is_not_saved_and_not_used() {
        let mut def = bundled().get("probe").unwrap().clone();
        def.duration_secs = Some(f32::INFINITY);
        let mut user = UserEffects::default();
        assert!(user.upsert(&def, bundled().get("probe")).is_err());
        assert!(user.is_empty());

        user.entries = vec![toml::from_str("id = \"probe\"\nduration_secs = -5.0").unwrap()];
        let (effects, skipped) = user.resolve_with_skipped(&bundled());
        assert!(effects.is_empty());
        assert!(skipped[0].1.contains("duration_secs = -5"), "{skipped:?}");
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
