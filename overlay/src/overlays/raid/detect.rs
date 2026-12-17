//! Reading player names off the game's raid frames: the button, the capture and its messages

use std::time::Instant;

use tiny_skia::Color;

use super::{RaidOverlay, RaidRegistryAction};

/// Make sure the overlay is fully blanked.
/// 60ms should be save, accounting for compositor and frame delay.
/// We can optimize this and actually ask the compositor, but, a lot of extra work...
const BLANK_SETTLE_MS: u64 = 60;
/// How long the information messages stay on screen
/// I think 8 is sweetspot.
/// Update if needed.
const DETECTION_MESSAGE_SECS: u64 = 8;

impl RaidOverlay {
    fn capture_blanked(&mut self) -> Option<crate::capture::CapturedImage> {
        self.frame.begin_frame();
        self.frame.end_frame();
        std::thread::sleep(std::time::Duration::from_millis(BLANK_SETTLE_MS));

        let result =
            crate::capture::capture_region(self.frame.x(), self.frame.y(), self.frame.width(), self.frame.height());

        self.needs_render = true;

        match result {
            Ok(image) => Some(image),
            Err(e) => {
                tracing::warn!("Raid frame capture failed: {e}");
                let message = match e {
                    crate::capture::CaptureError::PermissionRequired(_) => {
                        self.pending_registry_actions
                            .push(RaidRegistryAction::CapturePermissionRequired);
                        "Screen capture permission required"
                    }
                    crate::capture::CaptureError::Unsupported(_) => {
                        "Capture not supported by this compositor: assign names manually"
                    }
                    _ => "Screen capture failed: assign names manually",
                };
                self.set_detection_message(message.into());
                None
            }
        }
    }

    fn set_detection_message(&mut self, message: String) {
        self.detection_message = Some((message, Instant::now()));
        self.needs_render = true;
    }

    pub(super) fn emit_detect_action(&mut self) {
        // No capture backend (macOS): the button is hidden, and the hotkey
        // lands here too, so it dead-ends in one place.
        if !crate::capture::SUPPORTED {
            return;
        }
        if self.detection_result_rx.is_some() {
            self.set_detection_message("Detection is already running".into());
            return;
        }
        let started_at = Instant::now();
        let Some(image) = self.capture_blanked() else {
            return;
        };

        // Slot bounds are logical; a scaled capture returns more pixels than were
        // asked for, so they follow the same factor. Exactly 1.0 on Windows.
        let scale = image.width as f32 / self.frame.width().max(1) as f32;
        let slots = (0..self.layout.capacity())
            .map(|slot| {
                let (x, y, w, h) = self.slot_bounds(slot);
                (
                    slot,
                    (x * scale).round() as i32,
                    (y * scale).round() as i32,
                    (w * scale).round().max(1.0) as u32,
                    (h * scale).round().max(1.0) as u32,
                )
            })
            .collect();

        let (result_tx, result_rx) = std::sync::mpsc::channel();
        self.detection_result_rx = Some(result_rx);
        self.detection_result_seen = false;
        self.set_detection_message("Reading raid frames...".into());
        self.pending_registry_actions.push(RaidRegistryAction::DetectNames {
            started_at,
            image,
            slots,
            result_tx,
        });
    }

    /// Show messages from a running detection and drop the last one once it has been read
    pub(super) fn poll_detection(&mut self) {
        // Progress messages arrive mid-run ("Downloading OCR models..."), so
        // a message does not end the run — the sender dropping does.
        while let Some(rx) = self.detection_result_rx.as_ref() {
            match rx.try_recv() {
                Ok(message) => {
                    self.detection_result_seen = true;
                    self.set_detection_message(message);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    if !self.detection_result_seen {
                        self.set_detection_message("Detection stopped: assign names manually".into());
                    }
                    self.detection_result_rx = None;
                }
            }
        }
        if self.detection_result_rx.is_none()
            && self.detection_message.as_ref().is_some_and(|(_, shown_at)| {
                shown_at.elapsed() >= std::time::Duration::from_secs(DETECTION_MESSAGE_SECS)
            })
        {
            self.detection_message = None;
            self.needs_render = true;
        }
    }

    pub(super) fn render_detect_button(&mut self) {
        let (x, y, w, h) = self.detect_button_bounds();

        self.frame
            .fill_rounded_rect(x, y, w, h, (w * 0.25).max(2.0), Color::from_rgba8(20, 24, 32, 150));

        let inset = w * 0.22;
        let lens_size = (w - inset * 2.0) * 0.78;
        self.frame.stroke_rounded_rect(
            x + inset,
            y + inset,
            lens_size,
            lens_size,
            lens_size / 2.0,
            (w * 0.09).max(1.2),
            Color::from_rgba8(226, 232, 240, 230),
        );

        let handle = (w * 0.22).max(2.0);
        self.frame.fill_rounded_rect(
            x + inset + lens_size * 0.82,
            y + inset + lens_size * 0.82,
            handle,
            handle,
            handle * 0.4,
            Color::from_rgba8(226, 232, 240, 230),
        );
    }

    pub(super) fn render_detection_message(&mut self) {
        let Some((message, _)) = &self.detection_message else {
            return;
        };
        // Wrapping needs the frame mutably, so the message cannot stay borrowed.
        let message = message.clone();
        let font_size = self.frame.scaled(9.0).clamp(8.0, 12.0);

        // Panel is inset 3px from the overlay edge and pads its text by 6px.
        let panel_max = self.frame.width() as f32 - 6.0;
        let lines = self.wrap_lines(&message, font_size, panel_max - 12.0);
        if lines.is_empty() {
            return;
        }

        let mut text_width: f32 = 0.0;
        let mut line_height: f32 = font_size;
        for line in &lines {
            let (w, h) = self.frame.measure_text(line, font_size);
            text_width = text_width.max(w);
            line_height = line_height.max(h);
        }

        let width = (text_width + 12.0).min(panel_max);
        let height = line_height * lines.len() as f32 + 8.0;
        let (_, button_y, _, button_height) = self.detect_button_bounds();
        let x = self.frame.width() as f32 - width - 3.0;
        let y = button_y + button_height + 3.0;

        self.frame
            .fill_rounded_rect(x, y, width, height, 4.0, Color::from_rgba8(20, 24, 32, 225));
        for (i, line) in lines.iter().enumerate() {
            self.frame.draw_text_styled(
                line,
                x + 6.0,
                y + 4.0 + font_size + i as f32 * line_height,
                font_size,
                Color::from_rgba8(240, 244, 250, 255),
                false,
                false,
            );
        }
    }

    pub(super) fn fits(&mut self, text: &str, font_size: f32, max_width: f32) -> bool {
        self.frame.measure_text(text, font_size).0 <= max_width
    }

    /// Break a message into lines that fit `max_width`.
    ///
    /// Breaks at commas if possible, otherwise spaces.
    fn wrap_lines(&mut self, text: &str, font_size: f32, max_width: f32) -> Vec<String> {
        let text = text.trim();
        if text.is_empty() {
            return Vec::new();
        }
        if self.fits(text, font_size, max_width) {
            return vec![text.to_string()];
        }

        let mut lines = Vec::new();
        let mut current = String::new();

        for clause in comma_clauses(text) {
            let candidate = if current.is_empty() {
                clause.clone()
            } else {
                format!("{current} {clause}")
            };
            if current.is_empty() || self.fits(&candidate, font_size, max_width) {
                current = candidate;
            } else {
                lines.push(std::mem::replace(&mut current, clause));
            }
        }
        if !current.is_empty() {
            lines.push(current);
        }

        // A clause that still overflows gets broken on spaces instead.
        let mut wrapped = Vec::with_capacity(lines.len());
        for line in lines {
            if self.fits(&line, font_size, max_width) {
                wrapped.push(line);
            } else {
                wrapped.extend(self.wrap_words(&line, font_size, max_width));
            }
        }
        wrapped
    }

    /// Break on spaces.
    // A too-long word will overflow.
    fn wrap_words(&mut self, text: &str, font_size: f32, max_width: f32) -> Vec<String> {
        let mut lines = Vec::new();
        let mut current = String::new();

        for word in text.split_whitespace() {
            let candidate = if current.is_empty() {
                word.to_string()
            } else {
                format!("{current} {word}")
            };
            if current.is_empty() || self.fits(&candidate, font_size, max_width) {
                current = candidate;
            } else {
                lines.push(std::mem::replace(&mut current, word.to_string()));
            }
        }

        if !current.is_empty() {
            lines.push(current);
        }
        lines
    }
}

/// Split a message after each comma, keeping the comma.
///
/// Whitespace is dropped.
fn comma_clauses(text: &str) -> Vec<String> {
    let mut clauses = Vec::new();
    let mut start = 0;

    for (index, c) in text.char_indices() {
        if c == ',' {
            let end = index + c.len_utf8();
            let clause = text[start..end].trim();
            if !clause.is_empty() {
                clauses.push(clause.to_string());
            }
            start = end;
        }
    }

    let tail = text[start..].trim();
    if !tail.is_empty() {
        clauses.push(tail.to_string());
    }
    clauses
}
