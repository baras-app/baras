use super::OverlayUpdate;
use crate::audio::{AudioEvent, AudioSender};
use crate::mailbox;
use baras_engine::{Cue, CueKind};

pub(super) fn show_texts(cues: &[Cue], overlay_tx: &mailbox::Sender<OverlayUpdate>) {
    let is_text = |cue: &&Cue| matches!(cue.kind, CueKind::Text(_));
    let texts: Vec<Cue> = cues.iter().filter(is_text).cloned().collect();
    if !texts.is_empty() {
        overlay_tx.send(OverlayUpdate::AlertsFired(texts));
    }
}

/// Countdown numbers first
pub(super) fn play(cues: Vec<Cue>, audio_tx: &AudioSender) {
    let (numbers, others): (Vec<Cue>, Vec<Cue>) = cues
        .into_iter()
        .partition(|cue| matches!(cue.kind, CueKind::Countdown { .. }));
    for event in numbers.iter().chain(&others).filter_map(AudioEvent::of) {
        if audio_tx.try_send(event).is_err() {
            tracing::warn!("Audio cue dropped: too many waiting");
        }
    }
}
