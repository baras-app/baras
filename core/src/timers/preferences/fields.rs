//! Cosmetic timer fields a player sets as preferences, applied on top of the bundled definition.
//!
//! A field is cosmetic when changing it cannot affect another timer, a phase, a counter or the boss
//! model. Optional definition values are stored with an explicit "none": an empty string for text,
//! `0` for the icon and `0.0` for the alert countdown, so clearing a value is not read as unset.

use super::{TimerPreference, TimerPreferences};
use crate::dsl::BossTimerDefinition;
use crate::timers::{TimerDefinition, TimerDisplayTarget};

/// Preference field names, as serialized and as the editor reports them
pub const COSMETIC_FIELDS: [&str; 13] = [
    "audio_file",
    "audio_offset",
    "countdown_start",
    "countdown_voice",
    "alert_text",
    "alert_countdown_secs",
    "color",
    "icon_ability_id",
    "show_at_secs",
    "display_targets",
    "display_text",
    "alert_on",
    "note",
];

// ─── Explicit-none encoding ────────────────────────────────────────────────

fn encode_text(v: &Option<String>) -> String {
    v.clone().unwrap_or_default()
}

fn decode_text(v: &str) -> Option<String> {
    (!v.is_empty()).then(|| v.to_string())
}

fn decode_icon(v: u64) -> Option<u64> {
    (v != 0).then_some(v)
}

fn decode_countdown(v: f32) -> Option<f32> {
    (v != 0.0).then_some(v)
}

/// `Some(edited)` when it differs from `base`
fn changed<T: PartialEq + Clone>(base: &T, edited: &T) -> Option<T> {
    (base != edited).then(|| edited.clone())
}

/// The text on the bar: the display text, else the name
fn shown_text(t: &BossTimerDefinition) -> &str {
    t.display_text.as_deref().unwrap_or(&t.name)
}

/// Display text compared as shown: none when the bar reads the same, `""` (the timer's own name)
/// when it was cleared on the bundled name, else the shown text itself. A renamed copy's name is not
/// the timer's own name once the copy is gone
fn display_text_diff(base: &BossTimerDefinition, edited: &BossTimerDefinition) -> Option<String> {
    let shown = shown_text(edited);
    if shown == shown_text(base) {
        return None;
    }
    if edited.display_text.is_none() && edited.name == base.name {
        return Some(String::new());
    }
    Some(shown.to_string())
}

// ═══════════════════════════════════════════════════════════════════════════
// TimerPreference
// ═══════════════════════════════════════════════════════════════════════════

impl TimerPreference {
    /// The cosmetic fields of `edited` that differ from `base`
    pub fn from_diff(base: &BossTimerDefinition, edited: &BossTimerDefinition) -> TimerPreference {
        TimerPreference {
            audio_file: (base.audio.file != edited.audio.file).then(|| encode_text(&edited.audio.file)),
            countdown_start: changed(&base.audio.countdown_start, &edited.audio.countdown_start),
            countdown_voice: (base.audio.countdown_voice != edited.audio.countdown_voice)
                .then(|| encode_text(&edited.audio.countdown_voice)),
            alert_text: (base.alert_text != edited.alert_text).then(|| encode_text(&edited.alert_text)),
            alert_countdown_secs: (base.alert_countdown_secs != edited.alert_countdown_secs)
                .then(|| edited.alert_countdown_secs.unwrap_or(0.0)),
            color: changed(&base.color, &edited.color),
            icon_ability_id: (base.icon_ability_id != edited.icon_ability_id)
                .then(|| edited.icon_ability_id.unwrap_or(0)),
            show_at_secs: changed(&base.show_at_secs, &edited.show_at_secs),
            display_targets: changed(&base.display_targets, &edited.display_targets),
            display_text: display_text_diff(base, edited),
            alert_on: changed(&base.alert_on, &edited.alert_on),
            audio_offset: changed(&base.audio.offset, &edited.audio.offset),
            note: (base.note != edited.note).then(|| encode_text(&edited.note)),
            ..Default::default()
        }
    }

    /// Whether any cosmetic field is set
    pub fn has_cosmetic(&self) -> bool {
        self.audio_file.is_some()
            || self.countdown_start.is_some()
            || self.countdown_voice.is_some()
            || self.alert_text.is_some()
            || self.alert_countdown_secs.is_some()
            || self.color.is_some()
            || self.icon_ability_id.is_some()
            || self.show_at_secs.is_some()
            || self.display_targets.is_some()
            || self.display_text.is_some()
            || self.alert_on.is_some()
            || self.audio_offset.is_some()
            || self.note.is_some()
    }

    /// Unset one field by name (`COSMETIC_FIELDS`, `enabled` or `audio_enabled`); false if unknown
    pub fn clear_field(&mut self, field: &str) -> bool {
        match field {
            "audio_file" => self.audio_file = None,
            "countdown_start" => self.countdown_start = None,
            "countdown_voice" => self.countdown_voice = None,
            "alert_text" => self.alert_text = None,
            "alert_countdown_secs" => self.alert_countdown_secs = None,
            "color" => self.color = None,
            "icon_ability_id" => self.icon_ability_id = None,
            "show_at_secs" => self.show_at_secs = None,
            "display_targets" => self.display_targets = None,
            "display_text" => self.display_text = None,
            "alert_on" => self.alert_on = None,
            "audio_offset" => self.audio_offset = None,
            "note" => self.note = None,
            "enabled" => self.enabled = None,
            "audio_enabled" => self.audio_enabled = None,
            _ => return false,
        }
        true
    }

    /// The cosmetic fields this preference sets, by name
    pub fn cosmetic_fields(&self) -> Vec<&'static str> {
        let mut probe = self.clone();
        COSMETIC_FIELDS
            .into_iter()
            .filter(|f| {
                let before = probe.clone();
                probe.clear_field(f);
                probe != before
            })
            .collect()
    }

    /// Replace every cosmetic field with `from`'s (unset where `from` leaves it unset)
    pub fn replace_cosmetic(&mut self, from: &TimerPreference) {
        let keep = (self.enabled, self.audio_enabled, self.roles.take());
        *self = TimerPreference {
            enabled: keep.0,
            audio_enabled: keep.1,
            roles: keep.2,
            ..from.clone()
        };
    }

    /// Take each field of `other` that this preference leaves unset
    pub fn fill_unset(&mut self, other: &TimerPreference) {
        fn fill<T: Clone>(mine: &mut Option<T>, theirs: &Option<T>) {
            if mine.is_none() {
                mine.clone_from(theirs);
            }
        }
        fill(&mut self.enabled, &other.enabled);
        fill(&mut self.audio_enabled, &other.audio_enabled);
        fill(&mut self.roles, &other.roles);
        fill(&mut self.audio_file, &other.audio_file);
        fill(&mut self.countdown_start, &other.countdown_start);
        fill(&mut self.countdown_voice, &other.countdown_voice);
        fill(&mut self.alert_text, &other.alert_text);
        fill(&mut self.alert_countdown_secs, &other.alert_countdown_secs);
        fill(&mut self.color, &other.color);
        fill(&mut self.icon_ability_id, &other.icon_ability_id);
        fill(&mut self.show_at_secs, &other.show_at_secs);
        fill(&mut self.display_targets, &other.display_targets);
        fill(&mut self.display_text, &other.display_text);
        fill(&mut self.alert_on, &other.alert_on);
        fill(&mut self.audio_offset, &other.audio_offset);
        fill(&mut self.note, &other.note);
    }

    /// Write every set cosmetic field onto `t`
    pub fn apply_to(&self, t: &mut BossTimerDefinition) {
        if let Some(v) = &self.audio_file {
            t.audio.file = decode_text(v);
        }
        if let Some(v) = self.countdown_start {
            t.audio.countdown_start = v;
        }
        if let Some(v) = &self.countdown_voice {
            t.audio.countdown_voice = decode_text(v);
        }
        if let Some(v) = &self.alert_text {
            t.alert_text = decode_text(v);
        }
        if let Some(v) = self.alert_countdown_secs {
            t.alert_countdown_secs = decode_countdown(v);
        }
        if let Some(v) = self.color {
            t.color = v;
        }
        if let Some(v) = self.icon_ability_id {
            t.icon_ability_id = decode_icon(v);
        }
        if let Some(v) = self.show_at_secs {
            t.show_at_secs = v;
        }
        if let Some(v) = &self.display_targets {
            t.display_targets = v.clone();
        }
        if let Some(v) = &self.display_text {
            t.display_text = decode_text(v);
        }
        if let Some(v) = self.alert_on {
            t.alert_on = v;
        }
        if let Some(v) = self.audio_offset {
            t.audio.offset = v;
        }
        if let Some(v) = &self.note {
            t.note = decode_text(v);
        }
    }
}

/// Copy every preference field (cosmetic, enabled, audio on/off, roles) from `base` onto `t`
pub fn reset_cosmetic(t: &mut BossTimerDefinition, base: &BossTimerDefinition) {
    t.audio.file = base.audio.file.clone();
    t.audio.countdown_start = base.audio.countdown_start;
    t.audio.countdown_voice = base.audio.countdown_voice.clone();
    t.alert_text = base.alert_text.clone();
    t.alert_countdown_secs = base.alert_countdown_secs;
    t.color = base.color;
    t.icon_ability_id = base.icon_ability_id;
    t.show_at_secs = base.show_at_secs;
    t.display_targets = base.display_targets.clone();
    t.display_text = base.display_text.clone();
    t.alert_on = base.alert_on;
    t.audio.offset = base.audio.offset;
    t.note = base.note.clone();
    t.enabled = base.enabled;
    t.audio.enabled = base.audio.enabled;
    t.roles = base.roles.clone();
}

// ═══════════════════════════════════════════════════════════════════════════
// Resolved values for a running timer
// ═══════════════════════════════════════════════════════════════════════════

/// A timer's cosmetic values with the player's preferences applied
#[derive(Debug, Clone, PartialEq)]
pub struct TimerLook {
    /// Shown on the bar: the display text, else the timer's name
    pub name: String,
    pub alert_on: baras_types::AlertTrigger,
    pub audio_offset: u8,
    pub color: [u8; 4],
    pub icon_ability_id: Option<u64>,
    pub show_at_secs: f32,
    /// The lead-in is the player's own: overlay-wide lead-in settings leave it alone
    pub show_at_from_pref: bool,
    pub display_targets: Vec<TimerDisplayTarget>,
    pub alert_text: Option<String>,
    pub alert_countdown_secs: Option<f32>,
    pub audio_file: Option<String>,
    pub countdown_start: u8,
    pub countdown_voice: Option<String>,
}

impl TimerPreferences {
    /// The definition's cosmetic values with this player's preferences applied
    pub fn look(&self, def: &TimerDefinition) -> TimerLook {
        let key = Self::key_for_definition(def);
        let p = self.timers.get(&key);
        let pick = |f: fn(&TimerPreference) -> Option<&String>, own: &Option<String>| {
            p.and_then(f).map_or_else(|| own.clone(), |v| decode_text(v))
        };
        let name = match p.and_then(|p| p.display_text.as_deref()) {
            Some("") => def.own_name.clone(),
            Some(v) => v.to_string(),
            None => def.name.clone(),
        };
        TimerLook {
            name,
            alert_on: p.and_then(|p| p.alert_on).unwrap_or(def.alert_on),
            audio_offset: p.and_then(|p| p.audio_offset).unwrap_or(def.audio.offset),
            color: p.and_then(|p| p.color).unwrap_or(def.color),
            icon_ability_id: p
                .and_then(|p| p.icon_ability_id)
                .map_or(def.icon_ability_id, decode_icon),
            show_at_secs: p.and_then(|p| p.show_at_secs).unwrap_or(def.show_at_secs),
            show_at_from_pref: p.is_some_and(|p| p.show_at_secs.is_some()),
            display_targets: p
                .and_then(|p| p.display_targets.clone())
                .unwrap_or_else(|| def.display_targets.clone()),
            alert_text: pick(|p| p.alert_text.as_ref(), &def.alert_text),
            alert_countdown_secs: p
                .and_then(|p| p.alert_countdown_secs)
                .map_or(def.alert_countdown_secs, decode_countdown),
            audio_file: pick(|p| p.audio_file.as_ref(), &def.audio.file),
            countdown_start: p.and_then(|p| p.countdown_start).unwrap_or(def.audio.countdown_start),
            countdown_voice: pick(|p| p.countdown_voice.as_ref(), &def.audio.countdown_voice),
        }
    }
}
