//! One alert and one sound per effect, as files had it before `alerts`. Read as a list that says the same

use baras_types::{AlertMoment, AlertTrigger, AudioConfig, EffectAlert, NO_SOUND, SPEAK_TEXT};
use serde::Deserialize;
use toml::{Table, Value};

use super::EffectDefinition;

const KEYS: [&str; 3] = ["alert_text", "alert_on", "alert_countdown_secs"];
const AUDIO_KEYS: [&str; 5] = ["file", "offset", "countdown_start", "countdown_voice", "alert_text"];

const DEFAULT_VOICE: &str = "Amy";

#[derive(Deserialize)]
struct OldAlert {
    #[serde(default)]
    alert_text: Option<String>,
    #[serde(default)]
    alert_on: AlertTrigger,
    #[serde(default)]
    alert_countdown_secs: Option<f32>,
    #[serde(default)]
    audio: AudioConfig,
}

impl OldAlert {
    fn sound(&self) -> Option<String> {
        let AudioConfig {
            enabled,
            file,
            offset,
            countdown_start,
            ..
        } = &self.audio;
        match file {
            Some(file) => Some(file.clone()).filter(|file| file != NO_SOUND),
            None => (*enabled || *offset > 0 || *countdown_start > 0).then(|| SPEAK_TEXT.to_string()),
        }
    }

    fn into_list(self, is_alert: bool) -> Vec<EffectAlert> {
        let sound = self.sound();
        let Self {
            alert_text: text,
            alert_on,
            alert_countdown_secs: secs,
            audio,
        } = self;
        let says = |on, text: Option<String>, sound: Option<String>| {
            (text.is_some() || sound.is_some()).then(|| EffectAlert {
                text,
                sound,
                ..EffectAlert::new(on)
            })
        };
        if is_alert {
            return says(AlertMoment::Start, text, sound).into_iter().collect();
        }

        let mut list = Vec::new();
        let mut end_text = None;
        match alert_on {
            AlertTrigger::None => {}
            AlertTrigger::OnApply => list.extend(says(AlertMoment::Start, text, None)),
            AlertTrigger::OnExpire => end_text = text,
            // Without a text it showed the name. A number that is none is left for the loader to refuse
            AlertTrigger::Countdown => list.extend(secs.filter(|secs| *secs != 0.0).map(|secs| EffectAlert {
                text,
                secs: Some(secs),
                ..EffectAlert::new(AlertMoment::Countdown)
            })),
        }
        let (end_sound, early_sound) = match audio.offset {
            0 => (sound, None),
            _ => (None, sound),
        };
        list.extend(says(AlertMoment::End, end_text, end_sound));
        list.extend(early_sound.map(|sound| EffectAlert {
            secs: Some(f32::from(audio.offset)),
            sound: Some(sound),
            ..EffectAlert::new(AlertMoment::Countdown)
        }));
        if audio.countdown_start > 0 {
            list.push(EffectAlert {
                secs: Some(f32::from(audio.countdown_start)),
                countdown_voice: Some(audio.countdown_voice.unwrap_or_else(|| DEFAULT_VOICE.to_string())),
                ..EffectAlert::new(AlertMoment::Countdown)
            });
        }
        list
    }
}

fn is_old(effect: &Table) -> bool {
    let audio = effect.get("audio").and_then(Value::as_table);
    KEYS.iter().any(|key| effect.contains_key(*key))
        || audio.is_some_and(|audio| AUDIO_KEYS.iter().any(|key| audio.contains_key(*key)))
}

/// Puts `alerts` in place of the old fields, and nothing when they said nothing. `alerts` that are there win.
/// `is_alert`: of the bundled effect the entry changes
pub(super) fn upgrade(effect: &mut Table, is_alert: bool) -> Result<(), toml::de::Error> {
    if !is_old(effect) {
        return Ok(());
    }
    let old: OldAlert = Value::Table(effect.clone()).try_into()?;
    for key in KEYS {
        effect.remove(key);
    }
    let had_audio = match effect.get_mut("audio") {
        Some(Value::Table(audio)) => {
            AUDIO_KEYS.iter().for_each(|key| {
                audio.remove(*key);
            });
            true
        }
        _ => false,
    };
    if effect.contains_key("alerts") {
        return Ok(());
    }

    let is_alert = effect.get("is_alert").and_then(Value::as_bool).unwrap_or(is_alert);
    let is_on = old.audio.enabled;
    let alerts = old.into_list(is_alert);
    if had_audio || !alerts.is_empty() {
        // A sound that is on and has nothing to play would speak
        let is_on = is_on && alerts.iter().any(EffectAlert::is_audible);
        let audio = Table::from_iter([("enabled".to_string(), Value::Boolean(is_on))]);
        effect.insert("audio".to_string(), Value::Table(audio));
    }
    if !alerts.is_empty() {
        let values: Result<Vec<Value>, _> = alerts.into_iter().map(Value::try_from).collect();
        let values = values.map_err(<toml::de::Error as serde::de::Error>::custom)?;
        effect.insert("alerts".to_string(), Value::Array(values));
    }
    Ok(())
}

/// `effects` were read from `content`, which leaves the old fields out
pub(super) fn upgrade_file(content: &str, effects: &mut [EffectDefinition]) -> Result<(), toml::de::Error> {
    if !["alert_", "audio"].iter().any(|word| content.contains(word)) {
        return Ok(());
    }
    let file: Table = toml::from_str(content)?;
    let entries = file.get("effect").and_then(Value::as_array).into_iter().flatten();
    for (entry, effect) in entries.zip(effects) {
        if let Some(entry) = entry.as_table().filter(|entry| is_old(entry)) {
            let mut entry = entry.clone();
            upgrade(&mut entry, false)?;
            *effect = Value::Table(entry).try_into()?;
        }
    }
    Ok(())
}
