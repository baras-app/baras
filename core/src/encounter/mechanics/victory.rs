use crate::combat_log::CombatEvent;
use crate::encounter::lifecycle;
use crate::signal_processor::{GameSignal, trigger_eval};
use crate::state::SessionCache;

/// Check for victory trigger on special encounters (e.g., Coratanni, Terror from Beyond).
/// Updates encounter.lifecycle.victory_triggered when the trigger fires.
/// Supports all trigger types including ability casts, HP thresholds, and composite triggers.
/// Optionally filtered by difficulty (e.g., Trandoshan Squad only has victory trigger on Master).
pub fn check_victory_trigger(event: &CombatEvent, signals: &[GameSignal], cache: &mut SessionCache) {
    let Some(enc) = cache.current_encounter() else {
        return;
    };
    if !lifecycle::victory_trigger_armed(enc) {
        return;
    }
    let Some(boss_def) = enc.active_boss_definition() else {
        return;
    };

    // Build filter context for source/target checking
    let boss_ids = enc.roster.boss_entity_ids();
    let local_player_id = Some(cache.player.id).filter(|&id| id != 0);
    let current_target_id = local_player_id.and_then(|pid| enc.roster.local_player_target_id(pid));
    let filter_ctx = trigger_eval::FilterContext {
        entities: &boss_def.entities,
        local_player_id,
        current_target_id,
        boss_entity_ids: boss_ids.as_ref(),
        entity_positions: enc.roster.entity_positions(),
        pvp_factions: enc.pvp_faction_share(),
    };

    // Check if trigger matches (needs immutable borrow)
    let trigger_fired = if let Some(ref trigger) = boss_def.victory_trigger {
        trigger_eval::check_event_trigger(trigger, event, Some(&filter_ctx))
            || trigger_eval::check_signal_trigger(trigger, signals, &filter_ctx)
    } else {
        false
    };

    // Update state if triggered (needs mutable borrow)
    if trigger_fired && let Some(enc) = cache.current_encounter_mut() {
        enc.lifecycle.victory_triggered = true;
        enc.lifecycle.victory_triggered_at = Some(event.timestamp);
    }
}
