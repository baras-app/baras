//! Timer overlay data with audio events

use crate::state::MutexExt;
use crate::state::SharedState;
use baras_core::timers::FiredAlert;
use baras_overlay::{TimerData, TimerEntry};
use std::hash::{Hash, Hasher};
use std::sync::Arc;
use std::sync::atomic::Ordering;

/// Named bundle returned by `build_timer_data_with_audio`.
pub(super) struct TimerDataBundle {
    pub(super) timers_a: TimerData,
    pub(super) timers_b: TimerData,
    pub(super) countdowns: Vec<(String, u8, String)>,
    pub(super) alerts: Vec<FiredAlert>,
}

fn bar_key(definition_id: &str, target_entity_id: Option<i64>) -> u64 {
    let mut hasher = std::hash::DefaultHasher::new();
    (definition_id, target_entity_id).hash(&mut hasher);
    hasher.finish()
}

/// Build timer data with audio events (countdowns and alerts).
///
/// Fans out each timer to all of its `display_targets` (TimersA and/or TimersB),
/// so a single timer can appear on both overlays simultaneously.
pub(super) async fn build_timer_data_with_audio(
    shared: &Arc<SharedState>,
    icon_cache: Option<&Arc<baras_overlay::icons::IconCache>>,
) -> Option<TimerDataBundle> {
    use baras_core::timers::TimerDisplayTarget;

    // each overlay's lead-in setting, read before the session locks
    let lead_ins = {
        let config = shared.config.read().await;
        let o = &config.overlay_settings;
        (o.timers_a_overlay.lead_in, o.timers_b_overlay.lead_in)
    };
    let lead_in = |target: TimerDisplayTarget| match target {
        TimerDisplayTarget::TimersB => lead_ins.1,
        _ => lead_ins.0,
    };

    let session_guard = shared.session.read().await;
    let session = session_guard.as_ref()?;
    let session = session.read().await;

    // Get active timers from timer manager (Live mode only, mutable for countdown checking)
    let timer_mgr = session.timer_manager()?;
    let mut timer_mgr = timer_mgr.locked();

    // Always take alerts (even after combat ends, timer expirations need to play)
    let mut alerts = timer_mgr.take_fired_alerts();

    // Check for audio offset alerts (early warning sounds before timer expires)
    let offset_alerts = timer_mgr.check_audio_offsets();
    alerts.extend(offset_alerts);

    // Also get alerts from effect tracker (effect start/end alerts)
    if let Some(effect_tracker) = session.effect_tracker() {
        let mut tracker = effect_tracker.locked();
        alerts.extend(tracker.take_fired_alerts());
    }

    // If not in combat, return only alerts (no countdown checks)
    let in_combat = shared.in_combat.load(Ordering::SeqCst);
    if !in_combat {
        return Some(TimerDataBundle {
            timers_a: TimerData::default(),
            timers_b: TimerData::default(),
            countdowns: Vec::new(),
            alerts,
        });
    }

    // Check for countdowns to announce (uses realtime internally)
    let countdowns = timer_mgr.check_all_countdowns();

    // Compute interpolated game time once for all timers
    let interp_time = timer_mgr.interpolated_game_time();

    let mut entries_a = Vec::new();
    let mut entries_b = Vec::new();
    // the boss's next cast on one overlay: the model-driven bar shown there closest to its zero, with
    // every bar sharing its block
    let next_pick = |target: TimerDisplayTarget| -> Option<(u64, u8)> {
        let t = interp_time?;
        timer_mgr
            .active_timers()
            .into_iter()
            .filter(|timer| timer.model && !timer.role_hidden && !timer.is_dropped() && timer.displays_on(target))
            .map(|timer| (timer.shown_remaining_secs(t), timer))
            .filter(|(left, timer)| {
                *left <= baras_types::NEXT_PICK_SECS
                    && (*left > 0.0 || timer.is_held(t))
                    && lead_in(target).shows(*left, timer.show_at_secs, timer.show_at_from_pref)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, timer)| (bar_key(&timer.definition_id, timer.target_entity_id), timer.block))
    };
    let (next_a, next_b) = (
        next_pick(TimerDisplayTarget::TimersA),
        next_pick(TimerDisplayTarget::TimersB),
    );

    for timer in timer_mgr.active_timers() {
        // Skip timers hidden by role filtering
        if timer.role_hidden {
            continue;
        }
        let timer_key = bar_key(&timer.definition_id, timer.target_entity_id);

        // what the player sees: a model-driven bar may hold at zero as "~0"
        let remaining = interp_time.map(|t| timer.shown_remaining_secs(t)).unwrap_or(0.0);
        let held = interp_time.is_some_and(|t| timer.is_held(t));
        let dropped = timer.is_dropped();

        // Load icon from cache if ability ID is set
        let icon = timer
            .icon_ability_id
            .and_then(|ability_id| icon_cache.and_then(|cache| cache.get_icon(ability_id)));

        // Timers A / B: progress-bar entries for active timers inside each overlay's lead-in
        if !(remaining > 0.0 || held || dropped) {
            continue;
        }
        let is_next = |pick: Option<(u64, u8)>| {
            pick.is_some_and(|(key, tie)| key == timer_key || (tie != 0 && tie == timer.block))
        };
        for (target, entries, next) in [
            (TimerDisplayTarget::TimersA, &mut entries_a, next_a),
            (TimerDisplayTarget::TimersB, &mut entries_b, next_b),
        ] {
            let show_at = lead_in(target).show_at(timer.show_at_secs, timer.show_at_from_pref);
            if !timer.displays_on(target) || !baras_core::timers::ActiveTimer::is_visible_at(remaining, show_at) {
                continue;
            }
            entries.push(TimerEntry {
                key: timer_key,
                name: timer.name.clone(),
                remaining_secs: remaining,
                // a bar with a lead-in fills over it; else the bar as shown (an absorbed
                // forecast move must not rescale it)
                total_secs: if show_at > 0.0 {
                    show_at
                } else {
                    timer.shown_total_secs()
                },
                color: timer.color,
                icon_ability_id: timer.icon_ability_id,
                icon: icon.clone(),
                upcoming: held,
                window_secs: timer.window_secs(),
                dropped,
                tie: timer.block,
                next: is_next(next),
            });
        }
    }

    Some(TimerDataBundle {
        timers_a: TimerData { entries: entries_a },
        timers_b: TimerData { entries: entries_b },
        countdowns,
        alerts,
    })
}
