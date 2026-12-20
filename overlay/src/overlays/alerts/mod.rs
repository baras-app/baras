//! Alerts Text Overlay
//!
//! Displays triggered alert text in a chat-like window.
//! Alerts stack from top (newest first) and fade out after their duration.

mod data;
mod samples;

use baras_core::context::AlertsOverlayConfig;

pub use data::{AlertEntry, AlertsData};
use samples::sample_alerts;

use super::samples::rows_that_fit;
use super::{Overlay, OverlayConfigUpdate, OverlayData};
use crate::frame::OverlayFrame;
use crate::platform::{OverlayConfig, PlatformError};
use crate::utils::color_from_rgba;
use crate::widgets::{IconBorder, IconTile, ListLayout, colors, stacked_height};

/// Minimum row height at base size; rows grow with the font beyond it
const BASE_LINE_HEIGHT: f32 = 16.0;
/// Row height and gap between rows, as multiples of the font size
const LINE_HEIGHT_FACTOR: f32 = 1.25;
const ENTRY_SPACING_FACTOR: f32 = 0.35;

/// Alerts text overlay
pub struct AlertsOverlay {
    frame: OverlayFrame,
    config: AlertsOverlayConfig,
    /// Active alerts (managed internally, newest first)
    entries: Vec<AlertEntry>,
}

impl AlertsOverlay {
    /// Create a new alerts overlay
    pub fn new(window_config: OverlayConfig, config: AlertsOverlayConfig) -> Result<Self, PlatformError> {
        let mut frame = OverlayFrame::new(window_config)?;
        frame.set_label("Alerts");

        let mut overlay = Self {
            frame,
            config: config.clone(),
            entries: Vec::new(),
        };
        overlay.set_config(config);
        Ok(overlay)
    }

    /// Update the config
    pub fn set_config(&mut self, config: AlertsOverlayConfig) {
        if config.show_window {
            self.frame.clear_background_alpha();
        } else {
            self.frame.set_background_alpha(0);
        }
        self.config = config;
    }

    /// Add new alerts (prepends to show newest first).
    /// Alerts carrying an id replace the existing entry with that id in-place
    /// rather than stacking — used for live-updating countdown timers.
    pub fn add_alerts(&mut self, new_alerts: Vec<AlertEntry>) {
        for alert in new_alerts.into_iter().rev() {
            // Dedup by id: if an entry with this id already exists, replace it
            // in place (preserving position) so the countdown text updates
            // smoothly without re-sorting or stacking duplicates.
            if let Some(ref id) = alert.id
                && let Some(existing) = self.entries.iter_mut().find(|e| e.id.as_deref() == Some(id.as_str()))
            {
                *existing = alert;
                continue;
            }
            // Prepend new alerts (newest at top)
            self.entries.insert(0, alert);
        }
        // Keep what the window holds
        let capacity = self.capacity();
        self.entries.truncate(capacity);
    }

    /// Remove expired alerts
    fn prune_expired(&mut self) {
        let fade_duration = self.config.fade_duration;
        self.entries.retain(|e| !e.is_expired(fade_duration));
    }

    /// Font size, line height and spacing of one alert
    fn line_metrics(&self) -> (f32, f32, f32) {
        let font_size = self.frame.scaled(self.config.font_size as f32);
        // Follow the font so large alerts don't run into each other
        let line_height = self.frame.scaled(BASE_LINE_HEIGHT).max(font_size * LINE_HEIGHT_FACTOR);
        let spacing = (font_size * ENTRY_SPACING_FACTOR).max(2.0);
        (font_size, line_height, spacing)
    }

    fn layout(&self) -> ListLayout<'static> {
        ListLayout::untitled(false, self.config.dynamic_background)
    }

    /// Alerts that fit the window
    fn capacity(&self) -> usize {
        let (_, line_height, spacing) = self.line_metrics();
        rows_that_fit(
            self.layout().available_height(&self.frame),
            line_height,
            spacing,
            usize::MAX,
        )
    }

    /// Render the overlay
    pub fn render(&mut self) {
        self.prune_expired();

        let (font_size, line_height, spacing) = self.line_metrics();
        let capacity = self.capacity();
        let samples = (self.entries.is_empty() && self.frame.is_in_move_mode()).then(|| sample_alerts(capacity));
        let entries = samples.as_ref().unwrap_or(&self.entries);
        let count = entries.len().min(capacity);

        let layout = self.layout();
        let mut y_cursor = layout.begin(&mut self.frame, stacked_height(count, line_height, spacing));
        for entry in entries.iter().take(capacity) {
            draw_alert(&mut self.frame, &self.config, entry, y_cursor, font_size);
            y_cursor += line_height + spacing;
        }
        self.frame.end_frame();
    }
}

/// Optional icon and text, centered together and fading with the alert
fn draw_alert(frame: &mut OverlayFrame, config: &AlertsOverlayConfig, entry: &AlertEntry, y: f32, font_size: f32) {
    let opacity = entry.opacity(config.fade_duration);
    let baseline = y + font_size;
    let icon_size = font_size;
    let icon = entry
        .icon_ability_id
        .zip(entry.icon.as_ref())
        .filter(|_| config.show_icons);
    let icon_width = icon.map_or(0.0, |_| icon_size + frame.scaled(4.0));

    // A countdown is measured with all digits alike and placed on a whole
    // pixel, so the row doesn't shift as its digits change
    let is_countdown = entry.remaining_secs.is_some();
    let text_width = if is_countdown {
        let same_digits = entry.text.replace(|c: char| c.is_ascii_digit(), "8");
        frame.measure_icon_text(&same_digits, font_size)
    } else {
        frame.measure_icon_text(&entry.text, font_size)
    };
    let centered = (frame.width() as f32 - icon_width - text_width) / 2.0;
    let mut x = centered.max(frame.edge_margin());
    if is_countdown {
        x = x.floor();
    }

    if icon.is_some() {
        let tile = IconTile {
            border: IconBorder::Outline,
            ..IconTile::plain(icon)
        };
        frame.with_opacity(opacity, |frame| tile.render(frame, x, y, icon_size));
        x += icon_width;
    }

    // Heavy outline: alerts float over the game world
    let mut color = entry.color;
    color[3] = (color[3] as f32 * opacity) as u8;
    let color = color_from_rgba(color);
    // A countdown's trailing " (secs)" takes the shared countdown colors
    let split = entry.remaining_secs.zip(entry.text.rfind(" ("));
    let Some((remaining, split)) = split else {
        frame.draw_text_heavy(&entry.text, x, baseline, font_size, color, true);
        return;
    };
    let (label, countdown) = entry.text.split_at(split);
    frame.draw_text_heavy(label, x, baseline, font_size, color, true);
    x += frame.measure_icon_text(label, font_size);
    let mut color = colors::countdown(remaining - entry.created_at.elapsed().as_secs_f32());
    color.apply_opacity(opacity);
    frame.draw_text_heavy(countdown, x, baseline, font_size, color, true);
}

// ─────────────────────────────────────────────────────────────────────────────
// Overlay Trait Implementation
// ─────────────────────────────────────────────────────────────────────────────

impl Overlay for AlertsOverlay {
    fn update_data(&mut self, data: OverlayData) -> bool {
        if let OverlayData::Alerts(alerts_data) = data {
            if alerts_data.entries.is_empty() {
                false
            } else {
                self.add_alerts(alerts_data.entries);
                true
            }
        } else {
            false
        }
    }

    fn update_config(&mut self, config: OverlayConfigUpdate) {
        if let OverlayConfigUpdate::Alerts(alerts_config, _) = config {
            self.set_config(alerts_config);
        }
    }

    fn render(&mut self) {
        AlertsOverlay::render(self);
    }

    fn frame(&self) -> &OverlayFrame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut OverlayFrame {
        &mut self.frame
    }

    /// While fading or counting down; an alert at full opacity stays as it is
    fn needs_render(&self) -> bool {
        let fade = self.config.fade_duration;
        self.entries
            .iter()
            .any(|e| e.remaining_secs.is_some() || e.opacity(fade) < 1.0)
    }
}
