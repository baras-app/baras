//! Preferences cover everything a player can set without changing how a timer works, applied on top of the bundled
//! definition so timer fixes reach every player. Anything structural (triggers, durations, windows) lives on the
//! definition.

mod fields;
pub mod history;

#[cfg(test)]
mod fields_tests;
#[cfg(test)]
mod history_tests;

pub use fields::{COSMETIC_FIELDS, TimerLook, reset_cosmetic};

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::dsl::LoadedBoss;
use crate::game_data::Role;

// ═══════════════════════════════════════════════════════════════════════════
// Preference Types
// ═══════════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PhasePreference {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
}

impl PhasePreference {
    pub fn is_empty(&self) -> bool {
        self.enabled.is_none()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CounterPreference {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
}

impl CounterPreference {
    pub fn is_empty(&self) -> bool {
        self.enabled.is_none()
    }
}

/// An explicit "none" is an empty string (sound, voice, alert text, display text, note), `0` (icon) or `0.0` (alert
/// countdown).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TimerPreference {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_enabled: Option<bool>,

    /// None = all roles
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roles: Option<Vec<Role>>,

    // ─── Cosmetic fields (see `preference_fields`) ────────────────────
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub countdown_start: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub countdown_voice: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alert_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alert_countdown_secs: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 4]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_ability_id: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_at_secs: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_targets: Option<Vec<crate::timers::TimerDisplayTarget>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alert_on: Option<baras_types::AlertTrigger>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_offset: Option<u8>,
    /// Editor-only: never read by a running timer
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl TimerPreference {
    pub fn is_empty(&self) -> bool {
        self.enabled.is_none() && self.audio_enabled.is_none() && self.roles.is_none() && !self.has_cosmetic()
    }
}

/// Keys: `{area_name}.{boss_id}.{timer_id}` for boss timers (e.g. `dxun.red.packmaster_leap`), `{timer_id}` for
/// standalone ones.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TimerPreferences {
    #[serde(default)]
    pub timers: BTreeMap<String, TimerPreference>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub phases: BTreeMap<String, PhasePreference>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub counters: BTreeMap<String, CounterPreference>,
}

impl TimerPreferences {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn load(path: &Path) -> Result<Self, PreferencesError> {
        if !path.exists() {
            return Ok(Self::new());
        }

        let content = std::fs::read_to_string(path).map_err(|e| PreferencesError::Io(path.to_path_buf(), e))?;

        toml::from_str(&content).map_err(|e| PreferencesError::Parse(path.to_path_buf(), e))
    }

    pub fn save(&self, path: &Path) -> Result<(), PreferencesError> {
        // A file with a mistake holds settings this value does not
        Self::load(path)?;
        let cleaned = self.without_empty();

        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| PreferencesError::Io(path.to_path_buf(), e))?;
        }

        let content = toml::to_string_pretty(&cleaned).map_err(PreferencesError::Serialize)?;

        crate::atomic_write::write_atomic(path, content.as_bytes())
            .map_err(|e| PreferencesError::Io(path.to_path_buf(), e))
    }

    pub fn get(&self, key: &str) -> Option<&TimerPreference> {
        self.timers.get(key)
    }

    pub fn set(&mut self, key: String, pref: TimerPreference) {
        if pref.is_empty() {
            self.timers.remove(&key);
        } else {
            self.timers.insert(key, pref);
        }
    }

    pub fn update_enabled(&mut self, key: &str, enabled: bool) {
        let pref = self.timers.entry(key.to_string()).or_default();
        pref.enabled = Some(enabled);
    }

    pub fn update_audio_enabled(&mut self, key: &str, enabled: bool) {
        let pref = self.timers.entry(key.to_string()).or_default();
        pref.audio_enabled = Some(enabled);
    }

    /// None = all roles
    pub fn update_roles(&mut self, key: &str, roles: Option<Vec<Role>>) {
        let pref = self.timers.entry(key.to_string()).or_default();
        pref.roles = roles;
    }

    pub fn clear(&mut self, key: &str) {
        self.timers.remove(key);
    }

    // ─── Phase preference helpers ─────────────────────────────────────

    pub fn get_phase(&self, key: &str) -> Option<&PhasePreference> {
        self.phases.get(key)
    }

    pub fn update_phase_enabled(&mut self, key: &str, enabled: bool) {
        let pref = self.phases.entry(key.to_string()).or_default();
        pref.enabled = Some(enabled);
    }

    // ─── Counter preference helpers ───────────────────────────────────

    pub fn get_counter(&self, key: &str) -> Option<&CounterPreference> {
        self.counters.get(key)
    }

    pub fn update_counter_enabled(&mut self, key: &str, enabled: bool) {
        let pref = self.counters.entry(key.to_string()).or_default();
        pref.enabled = Some(enabled);
    }

    /// Switches off the phases and counters the player turned off in the editor
    pub fn apply_switches(&self, bosses: &mut [LoadedBoss]) {
        if self.phases.is_empty() && self.counters.is_empty() {
            return;
        }
        for boss in bosses.iter_mut().map(|b| &mut b.def) {
            for phase in &mut boss.phases {
                let key = boss_phase_key(&boss.area_name, &boss.name, &phase.id);
                if let Some(enabled) = self.get_phase(&key).and_then(|p| p.enabled) {
                    phase.enabled = enabled;
                }
            }
            for counter in &mut boss.counters {
                let key = boss_counter_key(&boss.area_name, &boss.name, &counter.id);
                if let Some(enabled) = self.get_counter(&key).and_then(|p| p.enabled) {
                    counter.enabled = enabled;
                }
            }
        }
    }

    fn without_empty(&self) -> Self {
        Self {
            timers: self
                .timers
                .iter()
                .filter(|(_, v)| !v.is_empty())
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
            phases: self
                .phases
                .iter()
                .filter(|(_, v)| !v.is_empty())
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
            counters: self
                .counters
                .iter()
                .filter(|(_, v)| !v.is_empty())
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
        }
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// Key Generation
// ═══════════════════════════════════════════════════════════════════════════

pub fn boss_timer_key(area_name: &str, boss_name: &str, timer_id: &str) -> String {
    format!(
        "{}.{}.{}",
        normalize_key_part(area_name),
        normalize_key_part(boss_name),
        normalize_key_part(timer_id)
    )
}

pub fn standalone_timer_key(timer_id: &str) -> String {
    normalize_key_part(timer_id)
}

pub fn boss_phase_key(area_name: &str, boss_name: &str, phase_id: &str) -> String {
    format!(
        "{}.{}.{}",
        normalize_key_part(area_name),
        normalize_key_part(boss_name),
        normalize_key_part(phase_id)
    )
}

pub fn boss_counter_key(area_name: &str, boss_name: &str, counter_id: &str) -> String {
    format!(
        "{}.{}.{}",
        normalize_key_part(area_name),
        normalize_key_part(boss_name),
        normalize_key_part(counter_id)
    )
}

fn normalize_key_part(s: &str) -> String {
    s.to_lowercase().replace(' ', "_")
}

use crate::timers::TimerDefinition;

impl TimerPreferences {
    pub fn key_for_definition(def: &TimerDefinition) -> String {
        if let Some(ref boss_name) = def.boss {
            // area_name is the first encounter name
            let area_name = def.encounters.first().map(|s| s.as_str()).unwrap_or("unknown");
            boss_timer_key(area_name, boss_name, &def.id)
        } else {
            standalone_timer_key(&def.id)
        }
    }

    pub fn is_enabled(&self, def: &TimerDefinition) -> bool {
        // Checked per definition per signal: skip building the key when there is nothing to look up
        if self.timers.is_empty() {
            return def.enabled;
        }
        let key = Self::key_for_definition(def);
        self.timers.get(&key).and_then(|p| p.enabled).unwrap_or(def.enabled)
    }

    pub fn is_audio_enabled(&self, def: &TimerDefinition) -> bool {
        let key = Self::key_for_definition(def);
        self.timers
            .get(&key)
            .and_then(|p| p.audio_enabled)
            .unwrap_or(def.audio.enabled)
    }

    /// None current_role (unknown) shows all; None roles pref = the definition's default roles (empty = all).
    pub fn is_role_visible(&self, def: &TimerDefinition, current_role: Option<Role>) -> bool {
        let Some(role) = current_role else {
            return true;
        };
        let key = Self::key_for_definition(def);
        match self.timers.get(&key).and_then(|p| p.roles.as_ref()) {
            Some(roles) => roles.contains(&role),
            None => def.default_roles.is_empty() || def.default_roles.contains(&role),
        }
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// Error Types
// ═══════════════════════════════════════════════════════════════════════════

#[derive(Debug, Error)]
pub enum PreferencesError {
    #[error("IO error at {0}")]
    Io(PathBuf, #[source] std::io::Error),

    #[error("parse error in {0}")]
    Parse(PathBuf, #[source] toml::de::Error),

    #[error("serialization error")]
    Serialize(#[from] toml::ser::Error),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boss_timer_key_format() {
        let key = boss_timer_key("Dxun", "red", "packmaster_leap");
        assert_eq!(key, "dxun.red.packmaster_leap");
    }

    #[test]
    fn boss_timer_key_normalizes_spaces() {
        let key = boss_timer_key("The Ravagers", "Master Blaster", "Ion Cutter");
        assert_eq!(key, "the_ravagers.master_blaster.ion_cutter");
    }

    #[test]
    fn standalone_timer_key_format() {
        let key = standalone_timer_key("my_custom_timer");
        assert_eq!(key, "my_custom_timer");
    }

    #[test]
    fn empty_preference_detection() {
        let pref = TimerPreference::default();
        assert!(pref.is_empty());

        let pref = TimerPreference {
            enabled: Some(false),
            ..Default::default()
        };
        assert!(!pref.is_empty());
    }

    #[test]
    fn preference_update_methods() {
        let mut prefs = TimerPreferences::new();

        prefs.update_enabled("test.timer", false);
        assert_eq!(prefs.get("test.timer").unwrap().enabled, Some(false));

        prefs.update_audio_enabled("test.timer", false);
        assert_eq!(prefs.get("test.timer").unwrap().audio_enabled, Some(false));
    }

    #[test]
    fn a_switched_off_phase_and_counter_are_disabled_in_the_definitions() {
        let toml = r#"
            id = "red"
            name = "Red"
            area_name = "Dxun"
            [[phases]]
            id = "burn"
            name = "Burn"
            trigger = { type = "combat_start" }
            [[counters]]
            id = "adds"
            name = "Adds"
            increment_on = { type = "combat_start" }
        "#;
        let mut bosses = [LoadedBoss::new(toml::from_str(toml).unwrap())];
        let mut prefs = TimerPreferences::new();
        prefs.update_phase_enabled(&boss_phase_key("Dxun", "Red", "burn"), false);
        prefs.update_counter_enabled(&boss_counter_key("Dxun", "Red", "adds"), false);

        prefs.apply_switches(&mut bosses);
        assert!(!bosses[0].phases[0].enabled);
        assert!(!bosses[0].counters[0].enabled);
    }

    #[test]
    fn clear_removes_preference() {
        let mut prefs = TimerPreferences::new();
        prefs.update_enabled("test.timer", false);
        assert!(prefs.get("test.timer").is_some());

        prefs.clear("test.timer");
        assert!(prefs.get("test.timer").is_none());
    }
}
