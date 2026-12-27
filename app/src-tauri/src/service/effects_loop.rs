use super::OverlayUpdate;
use super::overlay_frame::{OverlayFrame, Wanted};
use super::raid_frames::promote_provisional_slots;
use super::timer_data::TimerDataBundle;
use crate::mailbox;
use crate::state::SharedState;
use baras_overlay::icons::IconCache;
use baras_overlay::{OverlayData, RaidFrameData};
use std::sync::Arc;
use std::sync::atomic::Ordering;

/// How much each overlay last showed: an empty one is updated once, then left alone
#[derive(Default)]
struct LastShown {
    raid: usize,
    effects_a: usize,
    effects_b: usize,
    effects_c: usize,
    cooldowns: usize,
    cooldowns_b: usize,
    dot_tracker: usize,
}

/// Fast while an overlay is open, slow (500ms) when idle
pub(super) async fn effects_loop(
    shared: Arc<SharedState>,
    overlay_tx: mailbox::Sender<OverlayUpdate>,
    icon_cache: Option<Arc<IconCache>>,
) {
    let mut last = LastShown::default();
    let mut last_stale_check = tokio::time::Instant::now();

    loop {
        let open = Wanted::open_overlays(&shared);
        let in_combat = shared.in_combat.load(Ordering::Relaxed);

        // 30ms matches the log loop for consistent ~60ms max latency
        let sleep_ms = if open.any() { 30 } else { 500 };
        tokio::time::sleep(std::time::Duration::from_millis(sleep_ms)).await;

        // Liveness facts like a new file getting content change without an event, and so does the time
        // out of combat: recheck once a second
        if last_stale_check.elapsed() >= std::time::Duration::from_secs(1) {
            last_stale_check = tokio::time::Instant::now();
            if shared.auto_hide.is_auto_hidden()
                || (!in_combat && shared.config.read().await.overlay_behavior.hide_out_of_combat)
            {
                overlay_tx.send(OverlayUpdate::AutoHideInputChanged);
            }
        }

        if !open.any() {
            continue;
        }

        // Only a newly registered player can settle a provisional slot.
        if open.raid && shared.roster_changed.swap(false, Ordering::Relaxed) {
            promote_provisional_slots(&shared).await;
        }

        let is_live = shared.is_live_tailing.load(Ordering::SeqCst);
        let bars = is_live && in_combat;
        let wanted = Wanted {
            boss_health: open.boss_health && in_combat,
            timers: open.timers && bars,
            boss_priority: open.boss_priority && bars,
            ..open
        };
        let rearranging = shared.rearrange_mode.load(Ordering::Relaxed);
        let frame = if wanted.any() {
            OverlayFrame::read(&shared, wanted, rearranging, icon_cache.as_ref()).await
        } else {
            OverlayFrame::default()
        };
        let timers = send_effects(frame, wanted, rearranging, &mut last, &overlay_tx);

        if let Some(bundle) = timers {
            if let Some(board) = bundle.boss_priority {
                overlay_tx.send(OverlayUpdate::Data(OverlayData::BossPriority(board)));
            }
            if wanted.timers {
                overlay_tx.send(OverlayUpdate::Data(OverlayData::TimersA(bundle.timers_a)));
                overlay_tx.send(OverlayUpdate::Data(OverlayData::TimersB(bundle.timers_b)));
            }
        }
    }
}

/// All but the timers
fn send_effects(
    frame: OverlayFrame,
    wanted: Wanted,
    rearranging: bool,
    last: &mut LastShown,
    overlay_tx: &mailbox::Sender<OverlayUpdate>,
) -> Option<TimerDataBundle> {
    if wanted.raid {
        send_raid_frames(frame.raid, rearranging, &mut last.raid, overlay_tx);
    }
    send_if_shown(
        overlay_tx,
        wanted.effects_a,
        &mut last.effects_a,
        frame.effects_a,
        |d| d.effects.len(),
        OverlayData::EffectsA,
    );
    send_if_shown(
        overlay_tx,
        wanted.effects_b,
        &mut last.effects_b,
        frame.effects_b,
        |d| d.effects.len(),
        OverlayData::EffectsB,
    );
    send_if_shown(
        overlay_tx,
        wanted.effects_c,
        &mut last.effects_c,
        frame.effects_c,
        |d| d.effects.len(),
        OverlayData::EffectsC,
    );
    send_if_shown(
        overlay_tx,
        wanted.cooldowns,
        &mut last.cooldowns,
        frame.cooldowns,
        |d| d.entries.len(),
        OverlayData::Cooldowns,
    );
    send_if_shown(
        overlay_tx,
        wanted.cooldowns_b,
        &mut last.cooldowns_b,
        frame.cooldowns_b,
        |d| d.entries.len(),
        OverlayData::CooldownsB,
    );
    send_if_shown(
        overlay_tx,
        wanted.dot_tracker,
        &mut last.dot_tracker,
        frame.dot_tracker,
        |d| d.targets.len(),
        OverlayData::DotTracker,
    );
    if let Some(data) = frame.boss_health {
        overlay_tx.send(OverlayUpdate::Data(OverlayData::BossHealth(data)));
    }
    frame.timers
}

fn send_raid_frames(
    data: Option<RaidFrameData>,
    rearranging: bool,
    last_count: &mut usize,
    overlay_tx: &mailbox::Sender<OverlayUpdate>,
) {
    let shown: usize = data
        .as_ref()
        .map_or(0, |data| data.frames.iter().map(|f| f.effects.len()).sum());
    if rearranging || shown > 0 || (*last_count > 0 && data.is_some()) {
        // In rearrange mode, send empty data to keep overlay rendering
        let data = data.unwrap_or_else(|| RaidFrameData { frames: Vec::new() });
        overlay_tx.send(OverlayUpdate::Data(OverlayData::Raid(data)));
    }
    *last_count = shown;
}

/// One empty update goes out after the last non-empty one, then nothing.
fn send_if_shown<D: Default>(
    overlay_tx: &mailbox::Sender<OverlayUpdate>,
    wanted: bool,
    last_count: &mut usize,
    data: Option<D>,
    count: fn(&D) -> usize,
    wrap: fn(D) -> OverlayData,
) {
    if !wanted {
        return;
    }
    let data = data.unwrap_or_default();
    let shown = count(&data);
    if shown > 0 || *last_count > 0 {
        overlay_tx.send(OverlayUpdate::Data(wrap(data)));
    }
    *last_count = shown;
}
