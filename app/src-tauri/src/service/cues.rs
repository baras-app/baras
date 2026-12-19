//! Timer and effect cues: drained once per poll, then played and shown

use super::OverlayUpdate;
use crate::audio::{AudioEvent, AudioSender};
use crate::state::{MutexExt, SharedState};
use baras_core::timers::Cue;
use chrono::NaiveDateTime;
use std::sync::Arc;
use tokio::sync::mpsc;
use tracing::warn;

/// The cues due on this poll (live mode only), and whether an effect has audio
/// coming up. Timer countdown numbers are only spoken in combat.
pub(super) async fn take_cues(shared: &Arc<SharedState>, in_combat: bool) -> (Vec<Cue>, bool) {
    let session_guard = shared.session.read().await;
    let Some(session) = session_guard.as_ref() else {
        return (Vec::new(), false);
    };
    let session = session.read().await;

    let mut cues = Vec::new();
    if let Some(timers) = session.timer_manager() {
        cues = timers.locked().take_cues(in_combat);
    }
    let mut effect_audio_pending = false;
    if let Some(effects) = session.effect_tracker() {
        let mut tracker = effects.locked();
        cues.extend(tracker.take_cues());
        effect_audio_pending = tracker.has_pending_audio();
    }
    (cues, effect_audio_pending)
}

/// Play each cue's sound and send the alert texts to the alerts overlay. Alerts at
/// or before `stale_cutoff` come from lines read before tailing began: they stay quiet.
pub(super) fn dispatch(
    cues: Vec<Cue>,
    stale_cutoff: NaiveDateTime,
    audio_tx: &AudioSender,
    overlay_tx: &mpsc::Sender<OverlayUpdate>,
) {
    let mut texts = Vec::new();
    for cue in cues {
        if let Cue::Alert(alert) = &cue
            && alert.timestamp <= stale_cutoff
        {
            continue;
        }
        if let Some(event) = AudioEvent::of(&cue) {
            let _ = audio_tx.try_send(event);
        }
        if let Cue::Alert(alert) = cue
            && alert.alert_text_enabled
        {
            texts.push(alert);
        }
    }
    if !texts.is_empty() && overlay_tx.try_send(OverlayUpdate::AlertsFired(texts)).is_err() {
        warn!("Overlay channel full, dropped timer alerts");
    }
}
