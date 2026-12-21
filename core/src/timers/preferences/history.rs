//! Every shipped version of each bundled boss timer.
//!
//! Generated at release from all tags (`just timer-history`) and shipped as
//! `definitions/encounters/timer_history.json`. A player's custom copy whose structure equals any
//! shipped version was not edited by the player (it predates a timer fix), and a cosmetic value equal
//! to any shipped value is an old bundled default, not a preference.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::dsl::BossTimerDefinition;

/// File name beside the bundled encounter definitions
pub const TIMER_HISTORY_FILE: &str = "timer_history.json";

/// FNV-1a 64 over the value's JSON text. Never `DefaultHasher`: shipped indexes must hash the same
/// in every build
pub(crate) fn stable_hash(value: &Value) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in value.to_string().bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

/// The timer's preference values by field name (`COSMETIC_FIELDS`, plus `enabled` and
/// `audio_enabled`), as JSON
pub fn preference_values(t: &BossTimerDefinition) -> [(&'static str, Value); 15] {
    let v = |x: serde_json::Result<Value>| x.unwrap_or(Value::Null);
    [
        ("audio_file", v(serde_json::to_value(&t.audio.file))),
        ("countdown_start", v(serde_json::to_value(t.audio.countdown_start))),
        ("countdown_voice", v(serde_json::to_value(&t.audio.countdown_voice))),
        ("alert_text", v(serde_json::to_value(&t.alert_text))),
        ("alert_countdown_secs", v(serde_json::to_value(t.alert_countdown_secs))),
        ("color", v(serde_json::to_value(t.color))),
        ("icon_ability_id", v(serde_json::to_value(t.icon_ability_id))),
        ("show_at_secs", v(serde_json::to_value(t.show_at_secs))),
        ("display_targets", v(serde_json::to_value(&t.display_targets))),
        ("display_text", v(serde_json::to_value(&t.display_text))),
        ("alert_on", v(serde_json::to_value(t.alert_on))),
        ("audio_offset", v(serde_json::to_value(t.audio.offset))),
        ("note", v(serde_json::to_value(&t.note))),
        ("enabled", Value::Bool(t.enabled)),
        ("audio_enabled", Value::Bool(t.audio.enabled)),
    ]
}

/// Hash of everything but the preference fields (cosmetic, enabled, audio on/off, roles)
pub fn structural_hash(t: &BossTimerDefinition) -> u64 {
    let mut t = t.clone();
    t.audio.file = None;
    t.audio.countdown_start = 0;
    t.audio.countdown_voice = None;
    t.audio.enabled = false;
    t.alert_text = None;
    t.alert_countdown_secs = None;
    t.color = [0; 4];
    t.icon_ability_id = None;
    t.show_at_secs = 0.0;
    t.display_targets.clear();
    t.display_text = None;
    t.alert_on = Default::default();
    t.audio.offset = 0;
    t.note = None;
    t.enabled = true;
    t.roles.clear();
    stable_hash(&serde_json::to_value(&t).unwrap_or(Value::Null))
}

/// Shipped versions of one timer
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TimerVersions {
    #[serde(default)]
    pub structure: Vec<u64>,
    #[serde(default)]
    pub cosmetic: BTreeMap<String, Vec<u64>>,
}

/// Shipped versions of every bundled boss timer, keyed `boss_id/timer_id`
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TimerHistory {
    #[serde(default)]
    pub timers: BTreeMap<String, TimerVersions>,
}

fn key(boss_id: &str, timer_id: &str) -> String {
    format!("{boss_id}/{timer_id}")
}

fn insert(list: &mut Vec<u64>, hash: u64) {
    if let Err(at) = list.binary_search(&hash) {
        list.insert(at, hash);
    }
}

impl TimerHistory {
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Record one shipped version of a timer
    pub fn add(&mut self, boss_id: &str, t: &BossTimerDefinition) {
        let versions = self.timers.entry(key(boss_id, &t.id)).or_default();
        insert(&mut versions.structure, structural_hash(t));
        for (field, value) in preference_values(t) {
            insert(
                versions.cosmetic.entry(field.to_string()).or_default(),
                stable_hash(&value),
            );
        }
    }

    /// The timer's structure equals some shipped version
    pub fn is_shipped_structure(&self, boss_id: &str, t: &BossTimerDefinition) -> bool {
        self.timers
            .get(&key(boss_id, &t.id))
            .is_some_and(|v| v.structure.binary_search(&structural_hash(t)).is_ok())
    }

    /// `value` (as in [`preference_values`]) is a value some shipped version had for `field`
    pub(crate) fn is_shipped_value(&self, boss_id: &str, timer_id: &str, field: &str, value: &Value) -> bool {
        self.timers
            .get(&key(boss_id, timer_id))
            .and_then(|v| v.cosmetic.get(field))
            .is_some_and(|hashes| hashes.binary_search(&stable_hash(value)).is_ok())
    }
}
