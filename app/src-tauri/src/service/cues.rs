use super::OverlayUpdate;
use crate::audio::{AudioEvent, AudioSender};
use crate::mailbox;
use crate::state::{MutexExt, SharedState};
use baras_core::timers::{Cue, CueKind};
use chrono::NaiveDateTime;
use std::sync::Arc;

/// Live mode only
pub(super) async fn take_cues(shared: &Arc<SharedState>) -> (Vec<Cue>, bool) {
    let session_guard = shared.session.read().await;
    let Some(session) = session_guard.as_ref() else {
        return (Vec::new(), false);
    };
    let session = session.read().await;

    let mut cues = Vec::new();
    if let Some(timers) = session.timer_manager() {
        cues = timers.locked().take_cues();
    }
    let mut effect_audio_pending = false;
    if let Some(effects) = session.effect_tracker() {
        let mut tracker = effects.locked();
        cues.extend(tracker.take_cues());
        effect_audio_pending = session.effects_now().is_some_and(|now| tracker.has_pending_audio(now));
    }
    (cues, effect_audio_pending)
}

/// Cues at or before `stale_cutoff` come from lines read before tailing began: they stay quiet.
pub(super) fn dispatch(
    cues: Vec<Cue>,
    stale_cutoff: NaiveDateTime,
    audio_tx: &AudioSender,
    overlay_tx: &mailbox::Sender<OverlayUpdate>,
) {
    let (numbers, others): (Vec<Cue>, Vec<Cue>) = cues
        .into_iter()
        .filter(|cue| cue.time.naive() > stale_cutoff)
        .partition(|cue| matches!(cue.kind, CueKind::Countdown { .. }));
    let mut texts = Vec::new();
    for cue in numbers.into_iter().chain(others) {
        if let Some(event) = AudioEvent::of(&cue) {
            let _ = audio_tx.try_send(event);
        }
        if matches!(cue.kind, CueKind::Text(_)) {
            texts.push(cue);
        }
    }
    if !texts.is_empty() {
        overlay_tx.send(OverlayUpdate::AlertsFired(texts));
    }
}
