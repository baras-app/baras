//! One-shot glow when an icon becomes ready (a cooldown coming off cooldown)

use std::time::{Duration, Instant};

use crate::frame::OverlayFrame;
use crate::widgets::colors;

const PULSE: Duration = Duration::from_millis(600);

/// Pulses in flight, keyed by entry id. Only a handful run at once, so a Vec
#[derive(Default)]
pub(crate) struct ReadyPulses {
    started: Vec<(u64, Instant)>,
}

impl ReadyPulses {
    /// Start a pulse for each id that just became ready
    pub(crate) fn start(&mut self, ids: impl IntoIterator<Item = u64>) {
        let now = Instant::now();
        for id in ids {
            self.started.retain(|(other, _)| *other != id);
            self.started.push((id, now));
        }
    }

    /// Drop finished pulses at the start of a render. True when one ended, so
    /// the overlay repaints once more to clear the pulse's last frame
    pub(crate) fn prune(&mut self) -> bool {
        let before = self.started.len();
        self.started.retain(|(_, t)| t.elapsed() < PULSE);
        self.started.len() != before
    }

    /// Whether the overlay must keep redrawing: a pulse is playing, or one has
    /// ended and its last frame is still on screen until `prune`
    pub(crate) fn is_animating(&self) -> bool {
        !self.started.is_empty()
    }

    /// Whether this id's pulse is still playing
    pub(crate) fn is_playing(&self, id: u64) -> bool {
        self.started
            .iter()
            .any(|(other, t)| *other == id && t.elapsed() < PULSE)
    }

    /// How far this id's pulse has played (0 to 1), if it's playing
    fn phase(&self, id: u64) -> Option<f32> {
        self.started
            .iter()
            .find(|(other, _)| *other == id)
            .map(|(_, t)| t.elapsed().as_secs_f32() / PULSE.as_secs_f32())
            .filter(|t| *t < 1.0)
    }

    /// Flash strength for bar layouts: 1 as the pulse starts, fading to 0
    pub(crate) fn flash(&self, id: u64) -> f32 {
        self.phase(id).map_or(0.0, |t| 1.0 - t)
    }

    /// A ring around the icon that grows outward and fades over the pulse
    pub fn draw(&self, frame: &mut OverlayFrame, id: u64, x: f32, y: f32, size: f32, radius: f32) {
        let Some(t) = self.phase(id) else {
            return;
        };
        let scale = frame.scale_factor();
        let spread = (1.0 + 4.0 * t) * scale;
        let width = 2.0 * scale;
        let mut color = colors::cooldown_ready();
        color.apply_opacity(1.0 - t);
        frame.stroke_rounded_rect(
            x - spread,
            y - spread,
            size + spread * 2.0,
            size + spread * 2.0,
            radius + spread,
            width,
            color,
        );
    }
}
