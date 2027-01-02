use baras_types::{EffectAlert, SPEAK_TEXT};

use crate::cue::FiredAlert;
use crate::effects::EffectDefinition;
use crate::effects::active::LogNames;
use crate::game_data::on_side;
use crate::game_time::GameTime;

/// `spoken` is what a sound without a file says when the alert has no text
pub(super) fn fired(
    def: &EffectDefinition,
    alert: &EffectAlert,
    is_republic: bool,
    names: LogNames,
    stacks: u8,
    spoken: &str,
    at: GameTime,
) -> FiredAlert {
    let name = def.name_for(is_republic);
    let shown = alert.shown_text(name);
    FiredAlert {
        id: def.id.clone(),
        name: name.to_string(),
        text: names.format(shown.unwrap_or(spoken), stacks),
        color: def.color,
        timestamp: at,
        alert_text_enabled: shown.is_some(),
        audio_enabled: alert.sound.is_some(),
        audio_file: alert.sound.clone().filter(|sound| sound != SPEAK_TEXT),
        icon_ability_id: def.icon_ability_id.map(|id| on_side(id, is_republic)),
        remaining_secs: None,
    }
}
