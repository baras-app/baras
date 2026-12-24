use crate::state::MutexExt;
use crate::state::SharedState;
use baras_core::context::GameTime;
use baras_core::timers::{BarState, BossBoard, TimerBar, TimerDisplayTarget};
use baras_overlay::icons::{IconCache, IconData};
use baras_overlay::{BossPriorityAbility, BossPriorityData, BossPriorityRow, TimerData, TimerEntry};
use chrono::NaiveDateTime;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

pub(super) struct TimerDataBundle {
    pub(super) timers_a: TimerData,
    pub(super) timers_b: TimerData,
    /// Only when the boss priority overlay is open and the boss has a board
    pub(super) boss_priority: Option<BossPriorityData>,
}

fn bar_key(definition_id: &str, instance_id: Option<i64>) -> u64 {
    let mut hasher = std::hash::DefaultHasher::new();
    (definition_id, instance_id).hash(&mut hasher);
    hasher.finish()
}

/// Call in combat only. A timer appears on every overlay in its `display_targets`.
pub(super) async fn build_timer_data(
    shared: &Arc<SharedState>,
    icon_cache: Option<&Arc<IconCache>>,
    board_active: bool,
) -> Option<TimerDataBundle> {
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

    let timer_mgr = session.timer_manager()?;
    let timer_mgr = timer_mgr.locked();

    let interp_time = session.timers_now();

    // an empty board when the model has none (boss dead, wipe), so the overlay never keeps a stale one
    let boss_priority = board_active.then(|| {
        timer_mgr
            .boss_board()
            .zip(interp_time)
            .map(|(board, now)| board_data(board, now.naive(), icon_cache))
            .unwrap_or_default()
    });

    let mut entries_a = Vec::new();
    let mut entries_b = Vec::new();
    if let Some(now) = interp_time {
        for mut bar in timer_mgr.bars(now) {
            let key = bar_key(&bar.id, bar.instance);
            let icon = bar
                .icon_ability_id
                .and_then(|ability_id| icon_cache.and_then(|cache| cache.get_icon(ability_id)));
            let designed = bar.show_at_secs;
            for (target, entries) in [
                (TimerDisplayTarget::TimersA, &mut entries_a),
                (TimerDisplayTarget::TimersB, &mut entries_b),
            ] {
                bar.show_at_secs = lead_in(target).show_at(designed, bar.show_at_from_pref);
                if bar.display_targets.contains(&target) && bar.is_visible(now) {
                    entries.push(timer_entry(&bar, now, key, icon.clone()));
                }
            }
        }
    }

    Some(TimerDataBundle {
        timers_a: TimerData { entries: entries_a },
        timers_b: TimerData { entries: entries_b },
        boss_priority,
    })
}

fn timer_entry(bar: &TimerBar, now: GameTime, key: u64, icon: Option<IconData>) -> TimerEntry {
    TimerEntry {
        key,
        name: bar.name.clone(),
        remaining_secs: bar.remaining(now),
        total_secs: bar.total_secs(),
        color: bar.color,
        icon_ability_id: bar.icon_ability_id,
        icon,
        upcoming: bar.state == BarState::Held,
        window_secs: bar.forecast.map_or(0.0, |f| f.window_secs),
        dropped: matches!(bar.state, BarState::Canceled { .. }),
        tie: bar.forecast.and_then(|f| f.shared_turn).unwrap_or(0),
    }
}

/// Seconds from `now`
fn board_data(board: &BossBoard, now: NaiveDateTime, icons: Option<&Arc<IconCache>>) -> BossPriorityData {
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
