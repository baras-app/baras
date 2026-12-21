use crate::combat_log::CombatEvent;
use crate::encounter::lifecycle;
use crate::signal_processor::{GameSignal, trigger_eval};
use crate::state::SessionCache;

pub fn check_victory_trigger(event: &CombatEvent, signals: &[GameSignal], cache: &mut SessionCache) {
    let enc = cache.current_encounter();
    if !lifecycle::victory_trigger_armed(enc) {
        return;
    }
    let Some(boss_def) = enc.active_boss_definition() else {
        return;
    };

    let filter_ctx = trigger_eval::FilterContext::of(enc, Some(cache.player.id).filter(|&id| id != 0));

    let trigger_fired = if let Some(ref trigger) = boss_def.victory_trigger {
        trigger_eval::check_event_trigger(trigger, event, Some(&filter_ctx))
            || trigger_eval::check_signal_trigger(trigger, signals, &filter_ctx)
    } else {
        false
    };

    if trigger_fired {
        let enc = cache.current_encounter_mut();
        enc.lifecycle.victory_triggered = true;
        enc.lifecycle.victory_triggered_at = Some(event.timestamp);
    }
}
