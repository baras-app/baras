use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use baras_types::characters::{
    CHARACTER_NOTE_MAX, CREW_SKILLS, CharacterRecord, CharacterRow, DEFAULT_RESET_HOUR_UTC, DisciplineRating,
    MAX_CLASSES, MAX_CREW_SKILLS, ManualLock, character_key,
};

use crate::history::Rename;
use baras_types::Class;

pub(crate) const CHARACTERS_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharacterStore {
    #[serde(default)]
    pub version: u32,
    #[serde(default = "default_reset_hour")]
    pub reset_hour_utc: u8,
    #[serde(default)]
    pub characters: BTreeMap<String, CharacterRecord>,
    /// Characters the user removed; discovery never brings them back
    #[serde(default)]
    pub hidden: BTreeSet<String>,
    /// Highest rating per character key, kept after its logs are deleted; not a record, so discovery stays unsaved
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub best_ratings: BTreeMap<String, DisciplineRating>,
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
            best_ratings: BTreeMap::new(),
        }
    }
}

pub(crate) fn store_path() -> PathBuf {
    crate::paths::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("characters.json")
}

impl CharacterStore {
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

    pub fn save(&mut self) -> std::io::Result<()> {
        self.version = CHARACTERS_VERSION;
        let bytes = serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?;
        baras_engine::atomic_write::write_atomic(&store_path(), &bytes)
    }

    /// `previous_key` is the entry it replaces after a name/server edit. None for a blank name.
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

    pub fn remove(&mut self, key: &str) {
        self.characters.remove(key);
        self.hidden.insert(key.to_string());
    }

    /// A record already under the new name wins, and a hidden new name stays hidden. True when something moved.
    pub fn apply_renames(&mut self, renames: &[Rename]) -> bool {
        let mut moved = false;
        for r in renames {
            let old = character_key(&r.old_name, &r.old_server);
            let new = character_key(&r.new_name, &r.new_server);
            if !self.best_ratings.contains_key(&new)
                && let Some(rating) = self.best_ratings.remove(&old)
            {
                self.best_ratings.insert(new.clone(), rating);
                moved = true;
            }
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

    /// True when any row's rating beat the kept one
    pub fn keep_ratings(&mut self, rows: &[CharacterRow]) -> bool {
        let mut rose = false;
        for row in rows {
            if let Some(r) = &row.item_rating
                && self
                    .best_ratings
                    .get(&row.key)
                    .is_none_or(|kept| r.item_rating > kept.item_rating)
            {
                self.best_ratings.insert(row.key.clone(), r.clone());
                rose = true;
            }
        }
        rose
    }

    pub fn restore(&mut self, key: &str) -> bool {
        self.hidden.remove(key)
    }

    pub fn set_reset_hour(&mut self, hour: u8) {
        self.reset_hour_utc = hour.min(23);
    }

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

    pub fn toggle_geared(&mut self, key: &str, name: &str) {
        let geared = &mut self.record_mut(key).geared;
        if !geared.remove(name) {
            geared.insert(name.to_string());
        }
    }

    /// Sets the user's intent, not a flip, so a page left open across the reset can't invert it.
    /// Clearing drops only this week's tick; an older one stays as the last completion.
    pub fn set_conquest(&mut self, key: &str, done: bool, now_ms: i64) {
        let reset = super::lockouts::last_weekly_reset(now_ms, self.reset_hour_utc);
        let tick = &mut self.record_mut(key).conquest_ms;
        let this_week = tick.is_some_and(|t| t > reset);
        if done && !this_week {
            *tick = Some(now_ms);
        } else if !done && this_week {
            *tick = None;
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

    fn row(key: &str, rating: u16) -> CharacterRow {
        CharacterRow {
            key: key.into(),
            item_rating: Some(DisciplineRating {
                item_rating: rating,
                discipline: "Hatred".into(),
                date: "2026-12-21".into(),
            }),
            ..Default::default()
        }
    }

    #[test]
    fn keep_ratings_only_rises() {
        let mut s = CharacterStore::default();
        assert!(s.keep_ratings(&[row("A@B", 343)]));
        assert!(!s.keep_ratings(&[row("A@B", 330)]));
        assert_eq!(s.best_ratings["A@B"].item_rating, 343);
        assert!(s.keep_ratings(&[row("A@B", 360)]));
        assert_eq!(s.best_ratings["A@B"].item_rating, 360);
        // Discovered characters stay unsaved
        assert!(s.characters.is_empty());
    }

    #[test]
    fn rename_moves_kept_rating() {
        let mut s = CharacterStore::default();
        s.keep_ratings(&[row("Old@Star Forge", 343)]);
        assert!(s.apply_renames(&[rename("Old", "New")]));
        assert_eq!(s.best_ratings["New@Star Forge"].item_rating, 343);
        assert!(!s.best_ratings.contains_key("Old@Star Forge"));
    }

    // Monday 2025-12-22 12:00 UTC; the weekly reset follows a day later
    const MONDAY_MS: i64 = 1_766_404_800_000;
    const HOUR_MS: i64 = 3_600_000;

    #[test]
    fn set_conquest_sets_then_clears_same_week() {
        let mut s = CharacterStore::default();
        s.set_conquest("A@B", true, MONDAY_MS);
        assert_eq!(s.characters["A@B"].conquest_ms, Some(MONDAY_MS));
        s.set_conquest("A@B", true, MONDAY_MS + HOUR_MS);
        assert_eq!(s.characters["A@B"].conquest_ms, Some(MONDAY_MS));
        s.set_conquest("A@B", false, MONDAY_MS + HOUR_MS);
        assert_eq!(s.characters["A@B"].conquest_ms, None);
    }

    #[test]
    fn set_conquest_across_reset_follows_intent() {
        let mut s = CharacterStore::default();
        s.set_conquest("A@B", true, MONDAY_MS);
        let next_week = MONDAY_MS + 2 * 24 * HOUR_MS;
        // A stale "done" clicked to undo after the reset: last week's tick stays as the last completion
        s.set_conquest("A@B", false, next_week);
        assert_eq!(s.characters["A@B"].conquest_ms, Some(MONDAY_MS));
        s.set_conquest("A@B", true, next_week);
        assert_eq!(s.characters["A@B"].conquest_ms, Some(next_week));
    }
}
