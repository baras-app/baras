use crate::game_time::GameTime;

use crate::cue::FiredAlert;
use crate::effects::active::LogNames;
use crate::effects::{AlertTrigger, EffectDefinition};
use crate::game_data::on_side;

pub(super) fn text_alert(def: &EffectDefinition, is_republic: bool, text: String, timestamp: GameTime) -> FiredAlert {
    FiredAlert {
        id: def.id.clone(),
        name: def.name_for(is_republic).to_string(),
        text,
        color: def.color,
        timestamp,
        alert_text_enabled: true,
        audio_enabled: false,
        audio_file: None,
        icon_ability_id: def.icon_ability_id.map(|id| on_side(id, is_republic)),
        remaining_secs: None,
    }
}

/// Without `alert_text` only audio fires: the text carries the definition name for TTS but isn't shown.
pub(in crate::effects) fn instant(
    def: &EffectDefinition,
    is_republic: bool,
    timestamp: GameTime,
    names: LogNames,
    stacks: u8,
) -> FiredAlert {
    let raw_text = def.alert_text.as_deref().unwrap_or_else(|| def.name_for(is_republic));
    FiredAlert {
        alert_text_enabled: def.alert_text.is_some(),
        audio_enabled: def.audio.enabled,
        audio_file: def.audio.file.clone(),
        ..text_alert(def, is_republic, names.format(raw_text, stacks), timestamp)
    }
}

pub(in crate::effects) fn on_apply(
    def: &EffectDefinition,
    is_republic: bool,
    timestamp: GameTime,
    names: LogNames,
    stacks: u8,
) -> Option<FiredAlert> {
    if def.alert_on != AlertTrigger::OnApply {
        return None;
    }
    let text = names.format(def.alert_text.as_ref()?, stacks);
    Some(text_alert(def, is_republic, text, timestamp))
}
