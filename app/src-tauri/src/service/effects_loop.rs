//! Effects, boss health, timers and cue polling loop of a tailed session

use super::OverlayUpdate;
use super::boss_health::build_boss_health_data;
use super::cues::{dispatch, take_cues};
use super::effect_data::{build_cooldowns_data, build_dot_tracker_data, build_effects_data};
use super::raid_frames::{build_raid_frame_data, promote_provisional_slots};
use super::timer_data::build_timer_data;
use crate::audio::AudioSender;
use crate::state::SharedState;
use baras_core::DisplayTarget;
use baras_overlay::OverlayData;
use baras_overlay::icons::IconCache;
use baras_types::OverlayType;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use tokio::sync::mpsc;
use tracing::warn;

/// Polls continuously with an adaptive sleep: fast while an overlay or cue needs
/// it, slow (500ms) when idle
pub(super) async fn effects_loop(
    shared: Arc<SharedState>,
    overlay_tx: mpsc::Sender<OverlayUpdate>,
    audio_tx: AudioSender,
    icon_cache: Option<Arc<IconCache>>,
    stale_alert_cutoff: chrono::NaiveDateTime,
) {
    // Track previous state to avoid redundant updates
    let mut last_raid_effect_count: usize = 0;

    // Track previous state for new overlays to avoid redundant updates
    let mut last_effects_a_count: usize = 0;
    let mut last_effects_b_count: usize = 0;
    let mut last_effects_c_count: usize = 0;
    let mut last_cooldowns_count: usize = 0;
    let mut last_cooldowns_b_count: usize = 0;
    let mut last_dot_tracker_count: usize = 0;

    // Throttle stale-recovery checks to once per second
    let mut last_stale_check = tokio::time::Instant::now();

    // Set by the effect audio pass: keeps the fast poll while an effect
    // still has countdown/offset/expiration audio to play
    let mut effect_audio_pending = false;

    loop {
        // Check which overlays are active to determine sleep interval
        let active = |kind| shared.is_overlay_active(kind);
        let raid_active = active(OverlayType::Raid);
        let boss_active = active(OverlayType::BossHealth);
        // Both timer overlays are built together
        let timer_active = active(OverlayType::TimersA) || active(OverlayType::TimersB);
        let board_active = active(OverlayType::BossPriority);
        let effects_a_active = active(OverlayType::EffectsA);
        let effects_b_active = active(OverlayType::EffectsB);
        let effects_c_active = active(OverlayType::EffectsC);
        let cooldowns_active = active(OverlayType::Cooldowns);
        let cooldowns_b_active = active(OverlayType::CooldownsB);
        let dot_tracker_active = active(OverlayType::DotTracker);
        let in_combat = shared.in_combat.load(Ordering::Relaxed);
        let is_live = shared.is_live_tailing.load(Ordering::SeqCst);

        // Determine if any work needs to be done
        let any_overlay_active = raid_active
            || boss_active
            || timer_active
            || board_active
            || effects_a_active
            || effects_b_active
            || effects_c_active
            || cooldowns_active
            || cooldowns_b_active
            || dot_tracker_active;
        let needs_audio = is_live && (in_combat || raid_active || effect_audio_pending);

        // Adaptive sleep: fast when active, slow when idle
        // 30ms matches tail polling for consistent ~60ms max latency
        let sleep_ms = if any_overlay_active || needs_audio { 30 } else { 500 };
        tokio::time::sleep(std::time::Duration::from_millis(sleep_ms)).await;

        // Liveness facts like a new file getting content change without an event:
        // while hidden, recheck once a second so overlays come back
        if shared.auto_hide.is_auto_hidden() && last_stale_check.elapsed() >= std::time::Duration::from_secs(1) {
            last_stale_check = tokio::time::Instant::now();
            let _ = overlay_tx.try_send(OverlayUpdate::AutoHideInputChanged);
        }

        // Skip processing if nothing needs updating
        if !any_overlay_active && !needs_audio {
            continue;
        }

        // Update whenever there are effects (or always in rearrange mode)
        if raid_active {
            // Only a newly registered player can settle a provisional slot.
            if shared.roster_changed.swap(false, Ordering::Relaxed) {
                promote_provisional_slots(&shared).await;
            }

            let rearranging = shared.rearrange_mode.load(Ordering::Relaxed);
            if let Some(data) = build_raid_frame_data(&shared, rearranging, icon_cache.as_ref()).await {
                let effect_count: usize = data.frames.iter().map(|f| f.effects.len()).sum();
                // Always send in rearrange mode, otherwise only when effects exist/changed
                if (rearranging || effect_count > 0 || last_raid_effect_count > 0)
                    && overlay_tx
                        .try_send(OverlayUpdate::Data(OverlayData::Raid(data)))
                        .is_err()
                {
                    warn!("Overlay channel full, dropped raid effects update");
                }
                last_raid_effect_count = effect_count;
            } else if rearranging {
                // In rearrange mode, send empty data to keep overlay rendering
                if overlay_tx
                    .try_send(OverlayUpdate::Data(OverlayData::Raid(baras_overlay::RaidFrameData {
                        frames: vec![],
                    })))
                    .is_err()
                {
                    warn!("Overlay channel full, dropped raid effects clear");
                }
                last_raid_effect_count = 0;
            } else {
                last_raid_effect_count = 0;
            }
        }
        if effects_a_active {
            let data = build_effects_data(&shared, icon_cache.as_ref(), DisplayTarget::EffectsA).await;
            send_if_shown(
                &overlay_tx,
                &mut last_effects_a_count,
                data,
                |d| d.effects.len(),
                OverlayData::EffectsA,
                "effects A",
            );
        }

        if effects_b_active {
            let data = build_effects_data(&shared, icon_cache.as_ref(), DisplayTarget::EffectsB).await;
            send_if_shown(
                &overlay_tx,
                &mut last_effects_b_count,
                data,
                |d| d.effects.len(),
                OverlayData::EffectsB,
                "effects B",
            );
        }

        if effects_c_active {
            let data = build_effects_data(&shared, icon_cache.as_ref(), DisplayTarget::EffectsC).await;
            send_if_shown(
                &overlay_tx,
                &mut last_effects_c_count,
                data,
                |d| d.effects.len(),
                OverlayData::EffectsC,
                "effects C",
            );
        }

        if cooldowns_active {
            let data = build_cooldowns_data(&shared, icon_cache.as_ref(), DisplayTarget::Cooldowns).await;
            send_if_shown(
                &overlay_tx,
                &mut last_cooldowns_count,
                data,
                |d| d.entries.len(),
                OverlayData::Cooldowns,
                "cooldowns",
            );
        }

        if cooldowns_b_active {
            let data = build_cooldowns_data(&shared, icon_cache.as_ref(), DisplayTarget::CooldownsB).await;
            send_if_shown(
                &overlay_tx,
                &mut last_cooldowns_b_count,
                data,
                |d| d.entries.len(),
                OverlayData::CooldownsB,
                "cooldowns B",
            );
        }

        if dot_tracker_active {
            let data = build_dot_tracker_data(&shared, icon_cache.as_ref()).await;
            send_if_shown(
                &overlay_tx,
                &mut last_dot_tracker_count,
                data,
                |d| d.targets.len(),
                OverlayData::DotTracker,
                "DOT tracker",
            );
        }

        // Boss health: only poll when in combat
        if boss_active
            && in_combat
            && let Some(data) = build_boss_health_data(&shared, icon_cache.as_ref()).await
            && overlay_tx
                .try_send(OverlayUpdate::Data(OverlayData::BossHealth(data)))
                .is_err()
        {
            warn!("Overlay channel full, dropped boss health update");
        }

        // Cues: always in live mode (alerts can fire at combat end, effects count down out of combat)
        effect_audio_pending = false;
        let is_live = shared.is_live_tailing.load(Ordering::SeqCst);
        if is_live {
            let (due, pending) = take_cues(&shared, in_combat).await;
            effect_audio_pending = pending;
            dispatch(due, stale_alert_cutoff, &audio_tx, &overlay_tx);
        }

        // Timers A / B and Boss Priority: only in combat
        if is_live
            && in_combat
            && (timer_active || board_active)
            && let Some(bundle) = build_timer_data(&shared, icon_cache.as_ref(), board_active).await
        {
            if let Some(board) = bundle.boss_priority
                && overlay_tx
                    .try_send(OverlayUpdate::Data(OverlayData::BossPriority(board)))
                    .is_err()
            {
                warn!("Overlay channel full, dropped boss priority update");
            }
            if timer_active {
                if overlay_tx
                    .try_send(OverlayUpdate::Data(OverlayData::TimersA(bundle.timers_a)))
                    .is_err()
                {
                    warn!("Overlay channel full, dropped timers A update");
                }
                if overlay_tx
                    .try_send(OverlayUpdate::Data(OverlayData::TimersB(bundle.timers_b)))
                    .is_err()
                {
                    warn!("Overlay channel full, dropped timers B update");
                }
            }
        }
    }
}

/// Send built overlay data, but only while there is something to show: one
/// empty update goes out after the last non-empty one, then nothing.
fn send_if_shown<D: Default>(
    overlay_tx: &mpsc::Sender<OverlayUpdate>,
    last_count: &mut usize,
    data: Option<D>,
    count: fn(&D) -> usize,
    wrap: fn(D) -> OverlayData,
    what: &str,
) {
    let data = data.unwrap_or_default();
    let shown = count(&data);
    if (shown > 0 || *last_count > 0) && overlay_tx.try_send(OverlayUpdate::Data(wrap(data))).is_err() {
        warn!(overlay = what, "Overlay channel full, dropped update");
    }
    *last_count = shown;
}
