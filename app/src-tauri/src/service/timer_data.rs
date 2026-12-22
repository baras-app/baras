use crate::state::MutexExt;
use crate::state::SharedState;
use baras_core::timers::BossBoard;
use baras_overlay::icons::IconCache;
use baras_overlay::{BossPriorityAbility, BossPriorityData, BossPriorityRow, TimerData, TimerEntry};
use std::hash::{Hash, Hasher};
use std::sync::Arc;

pub(super) struct TimerDataBundle {
    pub(super) timers_a: TimerData,
    pub(super) timers_b: TimerData,
    pub(super) timers_focus: TimerData,
    /// Only when the boss priority overlay is open and the boss has a board
    pub(super) boss_priority: Option<BossPriorityData>,
}

fn bar_key(definition_id: &str, instance_id: Option<i64>) -> u64 {
    let mut hasher = std::hash::DefaultHasher::new();
    (definition_id, instance_id).hash(&mut hasher);
    hasher.finish()
}

/// Call in combat only. A timer appears on every overlay in its `display_targets`, and on Focus Timers near its end
pub(super) async fn build_timer_data(
    shared: &Arc<SharedState>,
    icon_cache: Option<&Arc<IconCache>>,
    board_active: bool,
) -> Option<TimerDataBundle> {
    use baras_core::timers::TimerDisplayTarget;

    // read before the session locks
    let (lead_ins, focus_secs) = {
        let config = shared.config.read().await;
        let o = &config.overlay_settings;
        (
            (o.timers_a_overlay.lead_in, o.timers_b_overlay.lead_in),
            o.timers_focus_overlay.focus_secs(),
        )
    };
    let lead_in = |target: TimerDisplayTarget| match target {
        TimerDisplayTarget::TimersB => lead_ins.1,
        _ => lead_ins.0,
    };

    let session_guard = shared.session.read().await;
    let session = session_guard.as_ref()?;
    let session = session.read().await;

    let timer_mgr = session.timer_manager()?;
    let timer_mgr = timer_mgr.locked();

    let interp_time = timer_mgr.interpolated_game_time();

    // an empty board when the model has none (boss dead, wipe), so the overlay never keeps a stale one
    let boss_priority = board_active.then(|| {
        timer_mgr
            .boss_board()
            .zip(interp_time)
            .map(|(board, now)| board_data(board, now, icon_cache))
            .unwrap_or_default()
    });

    let mut entries_a = Vec::new();
    let mut entries_b = Vec::new();
    let mut entries_focus = Vec::new();
    for timer in timer_mgr.active_timers() {
        if timer.role_hidden {
            continue;
        }
        let timer_key = bar_key(&timer.definition_id, timer.instance_id);

        // what the player sees: a model-driven bar may hold at zero as "~0"
        let remaining = interp_time.map(|t| timer.shown_remaining_secs(t)).unwrap_or(0.0);
        let held = interp_time.is_some_and(|t| timer.is_held(t));
        let dropped = timer.is_dropped();

        let icon = timer
            .icon_ability_id
            .and_then(|ability_id| icon_cache.and_then(|cache| cache.get_icon(ability_id)));

        if !(remaining > 0.0 || held || dropped) {
            continue;
        }
        let entry = |total_secs: f32| TimerEntry {
            key: timer_key,
            name: timer.name.clone(),
            remaining_secs: remaining,
            total_secs,
            color: timer.color,
            icon_ability_id: timer.icon_ability_id,
            icon: icon.clone(),
            upcoming: held,
            window_secs: timer.window_secs(),
            dropped,
            tie: timer.block,
        };
        if !dropped
            && !timer.display_targets.is_empty()
            && let Some(total) =
                timer
                    .focus
                    .bar_total(focus_secs, timer.show_at_secs, remaining, timer.shown_total_secs())
        {
            entries_focus.push(entry(total));
        }
        for (target, entries) in [
            (TimerDisplayTarget::TimersA, &mut entries_a),
            (TimerDisplayTarget::TimersB, &mut entries_b),
        ] {
            let show_at = lead_in(target).show_at(timer.show_at_secs, timer.show_at_from_pref);
            if !timer.displays_on(target) || !baras_core::timers::ActiveTimer::is_visible_at(remaining, show_at) {
                continue;
            }
            // a bar with a lead-in fills over it; else the bar as shown (an absorbed
            // forecast move must not rescale it)
            entries.push(entry(if show_at > 0.0 {
                show_at
            } else {
                timer.shown_total_secs()
            }));
        }
    }

    Some(TimerDataBundle {
        timers_a: TimerData { entries: entries_a },
        timers_b: TimerData { entries: entries_b },
        timers_focus: TimerData { entries: entries_focus },
        boss_priority,
    })
}

/// Seconds from `now`
fn board_data(board: &BossBoard, now: chrono::NaiveDateTime, icons: Option<&Arc<IconCache>>) -> BossPriorityData {
    let t = now.signed_duration_since(board.start).num_milliseconds() as f64 / 1000.0;
    let ability = |a: &baras_types::BoardAbility| BossPriorityAbility {
        name: a.name.clone(),
        icon_ability_id: a.icon_ability_id,
        color: a.color,
        icon: icons.and_then(|c| c.get_icon(a.icon_ability_id)),
    };
    let until = |at: f64| at.is_finite().then(|| (at - t).max(0.0) as f32);
    BossPriorityData {
        // a cancel restarted the countdown: the bar fills from it
        since_cast: (t - board
            .canceled_at
            .or(board.turn.as_ref().map(|turn| turn.1))
            .unwrap_or(0.0)) as f32,
        canceled_ago: board.canceled_at.map(|c| (t - c) as f32),
        hold_in: board.turn.as_ref().map_or(0.0, |turn| (turn.2 - t).max(0.0)) as f32,
        next_in: board.next.map(|n| (n - t) as f32),
        rows: board
            .rows
            .iter()
            .map(|r| BossPriorityRow {
                ability: ability(&r.ability),
                prio: r.prio,
                ready_in: until(r.off_cooldown),
                free_in: until(r.free),
                // before its first cast, the opening delay runs from the pull
                cooldown_secs: (r.off_cooldown - r.last.unwrap_or(0.0)).max(0.0) as f32,
            })
            .collect(),
    }
}
