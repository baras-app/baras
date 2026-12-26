use baras_types::AlertMoment;

use super::fired;
use crate::effects::active::LogNames;
use crate::effects::{EffectKey, EffectTracker};
use crate::game_time::GameTime;

impl EffectTracker {
    /// The trigger fired. Said right away and not in the sweep: an instant alert has no running effect
    pub(in crate::effects) fn alert_start(
        &mut self,
        key: EffectKey,
        is_republic: bool,
        names: LogNames,
        stacks: u8,
        at: GameTime,
    ) {
        let def = self.definitions.def(key.def);
        for (nth, alert) in def.live_alerts.iter().enumerate() {
            if (def.is_alert || alert.on == AlertMoment::Start)
                && self.players.local_build().meets_all(&alert.conditions)
                && self.timing.try_alert(key, nth, alert, at)
            {
                let running = self.active_effects.get(&key);
                let spoken = running.map_or_else(|| def.name_for(is_republic), |effect| effect.display_text.as_str());
                self.cues
                    .push_nth(nth, fired(def, alert, is_republic, names, stacks, spoken, at));
            }
        }
    }
}
