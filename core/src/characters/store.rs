//! `~/.config/baras/characters.json`: the user-owned half of every character.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use baras_types::characters::{
    CHARACTER_NOTE_MAX, CREW_SKILLS, CharacterRecord, DEFAULT_RESET_HOUR_UTC, MAX_CLASSES, MAX_CREW_SKILLS, ManualLock,
    character_key,
};

use crate::game_data::Class;
use crate::history::Rename;

pub(crate) const CHARACTERS_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharacterStore {
    #[serde(default)]
    pub version: u32,
    /// Hour (UTC) of the daily and weekly reset
    #[serde(default = "default_reset_hour")]
    pub reset_hour_utc: u8,
    /// Keyed by `name@server` (see `character_key`)
    #[serde(default)]
    pub characters: BTreeMap<String, CharacterRecord>,
    /// Characters the user removed; discovery never brings them back
    #[serde(default)]
    pub hidden: BTreeSet<String>,
}

fn default_reset_hour() -> u8 {
    DEFAULT_RESET_HOUR_UTC
}

impl Default for CharacterStore {
    fn default() -> Self {
        Self {
            version: CHARACTERS_VERSION,
            reset_hour_utc: DEFAULT_RESET_HOUR_UTC,
            characters: BTreeMap::new(),
            hidden: BTreeSet::new(),
        }
    }
}

/// `~/.config/baras/characters.json`
pub(crate) fn store_path() -> PathBuf {
    crate::paths::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("characters.json")
}

impl CharacterStore {
    /// Missing or unreadable file → empty store (and a warning, never a panic).
    pub fn load() -> Self {
        let path = store_path();
        match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|e| {
                tracing::warn!(path = %path.display(), error = %e, "Unreadable characters.json; starting empty");
                Self::default()
            }),
            Err(_) => Self::default(),
        }
    }

    /// Atomic write (tmp + rename)
    pub fn save(&mut self) -> std::io::Result<()> {
        self.version = CHARACTERS_VERSION;
        let bytes = serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?;
        crate::atomic_write::write_atomic(&store_path(), &bytes)
    }

    /// Normalize and store a record; `previous_key` is the entry it replaces
    /// when the name or server was edited. Returns the stored key, or None
    /// for a blank name.
    pub fn upsert(&mut self, mut record: CharacterRecord, previous_key: Option<&str>) -> Option<String> {
        record.name = record.name.trim().to_string();
        record.server = record.server.trim().to_string();
        if record.name.is_empty() {
            return None;
        }
        record.classes.retain(|c| Class::from_name(c).is_some());
        record.classes.dedup();
        record.classes.truncate(MAX_CLASSES);
        record.crew_skills.retain(|s| CREW_SKILLS.contains(&s.as_str()));
        record.crew_skills.dedup();
        record.crew_skills.truncate(MAX_CREW_SKILLS);
        record.guild = record.guild.trim().to_string();
        record.note = record.note.trim().chars().take(CHARACTER_NOTE_MAX).collect();
        record.timers.retain(|_, n| *n != 0);

        let key = character_key(&record.name, &record.server);
        if let Some(prev) = previous_key.filter(|p| *p != key) {
            // Carry manual locks across a rename unless the edit set its own
            if let Some(old) = self.characters.remove(prev)
                && record.manual_locks.is_empty()
            {
                record.manual_locks = old.manual_locks;
            }
        }
        self.hidden.remove(&key);
        self.characters.insert(key.clone(), record);
        Some(key)
    }

    /// Drop the record and keep the character out of discovery
    pub fn remove(&mut self, key: &str) {
        self.characters.remove(key);
        self.hidden.insert(key.to_string());
    }

    /// Move each renamed or transferred character's record to its new key.
    /// A record already under the new name wins, and a hidden new name stays
    /// hidden. True when something moved.
    pub fn apply_renames(&mut self, renames: &[Rename]) -> bool {
        let mut moved = false;
        for r in renames {
            let old = character_key(&r.old_name, &r.old_server);
            let new = character_key(&r.new_name, &r.new_server);
            if self.characters.contains_key(&new) || self.hidden.contains(&new) {
                continue;
            }
            if let Some(mut record) = self.characters.remove(&old) {
                record.name.clone_from(&r.new_name);
                record.server.clone_from(&r.new_server);
                self.characters.insert(new, record);
                moved = true;
            }
        }
        moved
    }

    pub fn restore(&mut self, key: &str) -> bool {
        self.hidden.remove(key)
    }

    pub fn set_reset_hour(&mut self, hour: u8) {
        self.reset_hour_utc = hour.min(23);
    }

    /// The character's record, created blank if it has none yet
    fn record_mut(&mut self, key: &str) -> &mut CharacterRecord {
        self.characters.entry(key.to_string()).or_insert_with(|| {
            let (name, server) = key.rsplit_once('@').unwrap_or((key, ""));
            CharacterRecord {
                name: name.to_string(),
                server: server.to_string(),
                ..Default::default()
            }
        })
    }

    /// Mark or unmark a discipline as geared. Leaves `hidden` alone.
    pub fn toggle_geared(&mut self, key: &str, name: &str) {
        let geared = &mut self.record_mut(key).geared;
        if !geared.remove(name) {
            geared.insert(name.to_string());
        }
    }

    pub fn add_manual_lock(&mut self, key: &str, lock: ManualLock) {
        let record = self.record_mut(key);
        record
            .manual_locks
            .retain(|l| !(l.operation == lock.operation && l.tier == lock.tier));
        record.manual_locks.push(lock);
    }

    pub fn clear_manual_lock(&mut self, key: &str, operation: &str, tier: &str) {
        if let Some(record) = self.characters.get_mut(key) {
            record
                .manual_locks
                .retain(|l| !(l.operation == operation && l.tier == tier));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggle_geared_creates_flips_and_stays_hidden() {
        let mut store = CharacterStore::default();
        store.remove("A@B");
        store.toggle_geared("A@B", "Seer");
        assert_eq!(store.characters["A@B"].name, "A");
        assert!(store.characters["A@B"].geared.contains("Seer"));
        assert!(store.hidden.contains("A@B"));
        store.toggle_geared("A@B", "Seer");
        assert!(store.characters["A@B"].geared.is_empty());
    }

    fn rename(old: &str, new: &str) -> Rename {
        Rename {
            old_name: old.into(),
            old_server: "Star Forge".into(),
            new_name: new.into(),
            new_server: "Star Forge".into(),
        }
    }

    fn record(name: &str, guild: &str) -> CharacterRecord {
        CharacterRecord {
            name: name.into(),
            server: "Star Forge".into(),
            guild: guild.into(),
            ..Default::default()
        }
    }

    #[test]
    fn rename_moves_the_record_to_an_empty_key() {
        let mut s = CharacterStore::default();
        s.upsert(record("Old", "Ice"), None);
        assert!(s.apply_renames(&[rename("Old", "New")]));
        let r = &s.characters["New@Star Forge"];
        assert_eq!((r.name.as_str(), r.guild.as_str()), ("New", "Ice"));
        assert!(!s.characters.contains_key("Old@Star Forge"));
        assert!(!s.apply_renames(&[rename("Old", "New")]));
    }

    #[test]
    fn rename_keeps_an_existing_new_record() {
        let mut s = CharacterStore::default();
        s.upsert(record("Old", "A"), None);
        s.upsert(record("New", "B"), None);
        assert!(!s.apply_renames(&[rename("Old", "New")]));
        assert_eq!(s.characters["New@Star Forge"].guild, "B");
        assert_eq!(s.characters["Old@Star Forge"].guild, "A");
    }

    #[test]
    fn rename_chain_keeps_the_latest_record() {
        let mut s = CharacterStore::default();
        s.upsert(record("A", "oldest"), None);
        s.upsert(record("B", "latest"), None);
        // Latest old name first, as the index lists them
        assert!(s.apply_renames(&[rename("B", "C"), rename("A", "C")]));
        assert_eq!(s.characters["C@Star Forge"].guild, "latest");
        assert_eq!(s.characters["A@Star Forge"].guild, "oldest");
    }

    #[test]
    fn rename_leaves_hidden_alone() {
        let mut s = CharacterStore::default();
        s.remove("Old@Star Forge");
        assert!(!s.apply_renames(&[rename("Old", "New")]));
        assert!(s.hidden.contains("Old@Star Forge") && !s.hidden.contains("New@Star Forge"));
        // A hidden new name is not brought back by the old one's record
        s.upsert(record("Kept", "A"), None);
        s.remove("Gone@Star Forge");
        assert!(!s.apply_renames(&[rename("Kept", "Gone")]));
        assert!(s.characters.contains_key("Kept@Star Forge"));
    }
}
