//! Alerts Text Overlay
//!
//! Displays triggered alert text in a chat-like window.
//! Alerts stack from top (newest first) and fade out after their duration.

use std::sync::Arc;
use std::time::Instant;

use baras_core::context::AlertsOverlayConfig;

use super::samples::{SAMPLE_ICON_ID, rows_that_fit, sample_icon};
use super::{Overlay, OverlayConfigUpdate, OverlayData};
use crate::frame::OverlayFrame;
use crate::platform::{OverlayConfig, PlatformError};
use crate::utils::{color_from_rgba, shared_scaled_icons};
use crate::widgets::colors;

/// A single alert entry for display
#[derive(Debug, Clone)]
pub struct AlertEntry {
    /// Stable identifier for dedup. When two alerts share the same
    /// `Some(id)`, the newer one replaces the older one in-place instead of
    /// stacking. Used for live-updating countdown alerts.
    pub id: Option<String>,
    /// Alert display text
    pub text: String,
    /// Text color (RGBA)
    pub color: [u8; 4],
    /// When this alert was created
    pub created_at: Instant,
    /// Duration to show at full opacity (seconds)
    pub duration_secs: f32,
    /// When `Some`, this entry represents a live-updating countdown whose
    /// natural lifetime is the carried value (in seconds from `created_at`).
    /// Once `created_at.elapsed()` exceeds this, the entry is suppressed
    /// instantly — no fade. None means use the normal duration+fade flow.
    pub remaining_secs: Option<f32>,
    /// Optional ability ID for icon lookup
    pub icon_ability_id: Option<u64>,
    /// Pre-loaded icon RGBA data (width, height, rgba_bytes)
    pub icon: Option<Arc<(u32, u32, Vec<u8>)>>,
}

impl AlertEntry {
    /// Create a new alert entry with current timestamp
    pub fn new(text: String, color: [u8; 4], duration_secs: f32) -> Self {
        Self {
            id: None,
            text,
            color,
            created_at: Instant::now(),
            duration_secs,
            remaining_secs: None,
            icon_ability_id: None,
            icon: None,
        }
    }

    /// Calculate opacity based on elapsed time and fade duration
    /// Returns 1.0 during duration, then fades to 0.0 over fade_duration.
    /// Countdown-bound entries (`remaining_secs.is_some()`) skip the fade —
    /// they're either fully visible or suppressed.
    pub fn opacity(&self, fade_duration: f32) -> f32 {
        let elapsed = self.created_at.elapsed().as_secs_f32();
        if let Some(remaining) = self.remaining_secs {
            return if elapsed >= remaining { 0.0 } else { 1.0 };
        }
        if elapsed < self.duration_secs {
            1.0 // Full opacity during main duration
        } else {
            let fade_elapsed = elapsed - self.duration_secs;
            (1.0 - fade_elapsed / fade_duration).max(0.0)
        }
    }

    /// Check if this alert has fully expired (past duration + fade).
    /// For countdown-bound entries, expired the moment `remaining_secs`
    /// elapses since `created_at`.
    pub fn is_expired(&self, fade_duration: f32) -> bool {
        let elapsed = self.created_at.elapsed().as_secs_f32();
        if let Some(remaining) = self.remaining_secs {
            return elapsed >= remaining;
        }
        elapsed > self.duration_secs + fade_duration
    }
}

/// Data sent from service to alerts overlay
/// Contains new alerts to append (not replace)
#[derive(Debug, Clone, Default)]
pub struct AlertsData {
    /// New alerts to display
    pub entries: Vec<AlertEntry>,
}

/// Base dimensions for scaling calculations
const BASE_WIDTH: f32 = 220.0;
const BASE_HEIGHT: f32 = 120.0;

/// Minimum row height at base size; rows grow with the font beyond it
const BASE_LINE_HEIGHT: f32 = 16.0;
/// Row height and gap between rows, as multiples of the font size
const LINE_HEIGHT_FACTOR: f32 = 1.25;
const ENTRY_SPACING_FACTOR: f32 = 0.35;

fn sample_alerts(n: usize) -> Vec<AlertEntry> {
    const COLORS: [[u8; 4]; 3] = [[255, 80, 80, 255], [255, 210, 50, 255], [255, 255, 255, 255]];
    (0..n)
        .map(|i| AlertEntry {
            icon_ability_id: Some(SAMPLE_ICON_ID),
            icon: Some(sample_icon()),
            ..AlertEntry::new(format!("Alert {}", i + 1), COLORS[i % COLORS.len()], 3600.0)
        })
        .collect()
}

/// Alerts text overlay
pub struct AlertsOverlay {
    frame: OverlayFrame,
    config: AlertsOverlayConfig,
    /// Active alerts (managed internally, newest first)
    entries: Vec<AlertEntry>,
    european_number_format: bool,
}

impl AlertsOverlay {
    /// Create a new alerts overlay
    pub fn new(window_config: OverlayConfig, config: AlertsOverlayConfig) -> Result<Self, PlatformError> {
        let mut frame = OverlayFrame::new(window_config, BASE_WIDTH, BASE_HEIGHT)?;
        frame.set_label("Alerts");

        let mut overlay = Self {
            frame,
            config: config.clone(),
            entries: Vec::new(),
            european_number_format: false,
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

    /// Add new alerts (prepends to show newest first) and pre-cache icons.
    /// Alerts carrying an id replace the existing entry with that id in-place
    /// rather than stacking — used for live-updating countdown timers.
    pub fn add_alerts(&mut self, new_alerts: Vec<AlertEntry>) {
        // Pre-cache icons at current display size before inserting
        // Rounded to match the render-path lookup key
        let icon_size = self.frame.scaled(self.config.font_size as f32).round() as u32;
        for alert in &new_alerts {
            if let (Some(ability_id), Some(icon_arc)) = (alert.icon_ability_id, &alert.icon) {
                let (src_w, src_h, ref src_data) = **icon_arc;
                let _ = shared_scaled_icons().get_or_scale(ability_id, icon_size, src_data, src_w, src_h);
            }
        }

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
        // Trim to max display count
        let max = self.config.max_display as usize;
        if self.entries.len() > max {
            self.entries.truncate(max);
        }
    }

    /// Remove expired alerts
    fn prune_expired(&mut self) {
        let fade_duration = self.config.fade_duration;
        self.entries.retain(|e| !e.is_expired(fade_duration));
    }

    /// Render the overlay
    pub fn render(&mut self) {
        // Remove expired alerts first
        self.prune_expired();

        let padding = self.frame.edge_margin();
        let font_size = self.frame.scaled(self.config.font_size as f32);
        // Follow the font so large alerts don't run into each other
        let line_height = self.frame.scaled(BASE_LINE_HEIGHT).max(font_size * LINE_HEIGHT_FACTOR);
        let entry_spacing = (font_size * ENTRY_SPACING_FACTOR).max(2.0);

        let max_display = self.config.max_display as usize;

        // Compute content height for dynamic background
        let samples;
        let entries: &[AlertEntry] = if self.frame.is_in_move_mode() && self.entries.is_empty() {
            let available = self.frame.height() as f32 - padding * 2.0;
            samples = sample_alerts(rows_that_fit(available, line_height, entry_spacing, max_display));
            &samples
        } else {
            &self.entries
        };
        let num_entries = entries.len().min(max_display);
        let content_height = if num_entries > 0 {
            padding * 2.0 + num_entries as f32 * line_height + (num_entries - 1) as f32 * entry_spacing
        } else {
            0.0
        };

        // Begin frame (clear, background, border)
        if self.config.dynamic_background {
            self.frame.begin_frame_with_content_height(content_height);
        } else {
            self.frame.begin_frame();
        }

        // Nothing to render if no alerts
        if entries.is_empty() {
            self.frame.end_frame();
            return;
        }

        let fade_duration = self.config.fade_duration;
        let show_icons = self.config.show_icons;
        let icon_size = font_size;
        let icon_gap = self.frame.scaled(4.0);
        let icon_size_u32 = icon_size.round() as u32;
        let frame_width = self.frame.width() as f32;

        // Start below top padding + font height (text draws from baseline)
        let mut y = padding + font_size;

        for entry in entries.iter().take(max_display) {
            let opacity = entry.opacity(fade_duration);

            // Apply opacity to the alert's color
            let mut color = entry.color;
            color[3] = (color[3] as f32 * opacity) as u8;

            let has_icon = show_icons && entry.icon_ability_id.is_some() && entry.icon.is_some();

            // Center the icon+text group horizontally within the overlay.
            // For live-updating countdown entries, measure against a
            // digit-normalized form so the row's anchor doesn't shift as
            // digits change width frame-to-frame.
            let measure_text: std::borrow::Cow<'_, str> = if entry.remaining_secs.is_some() {
                std::borrow::Cow::Owned(
                    entry
                        .text
                        .chars()
                        .map(|c| if c.is_ascii_digit() { '8' } else { c })
                        .collect(),
                )
            } else {
                std::borrow::Cow::Borrowed(entry.text.as_str())
            };
            let (text_width, _) = self.frame.measure_text_styled(&measure_text, font_size, true, false);
            let group_width = if has_icon {
                icon_size + icon_gap + text_width
            } else {
                text_width
            };
            // Pixel-snap the group anchor for live-countdown entries so
            // sub-pixel measurement variance can't translate into 1px row
            // jitter when the text re-rasterizes each tick.
            let mut group_x = ((frame_width - group_width) / 2.0).max(padding);
            if entry.remaining_secs.is_some() {
                group_x = group_x.floor();
            }

            let text_x = if has_icon {
                let icon_y = y - icon_size;
                if let Some(ability_id) = entry.icon_ability_id {
                    if let Some(scaled_icon) = shared_scaled_icons().get(ability_id, icon_size_u32) {
                        self.frame.draw_image(
                            &scaled_icon,
                            icon_size_u32,
                            icon_size_u32,
                            group_x,
                            icon_y,
                            icon_size,
                            icon_size,
                        );
                    } else if let Some(ref icon_arc) = entry.icon {
                        let (img_w, img_h, ref rgba) = **icon_arc;
                        self.frame
                            .draw_image(rgba, img_w, img_h, group_x, icon_y, icon_size, icon_size);
                    }
                }
                self.frame.stroke_icon_outline(group_x, icon_y, icon_size, 2.0, opacity);
                group_x + icon_size + icon_gap
            } else {
                group_x
            };

            // Heavy outline (fades with the alert): alerts float over the game world.
            // A countdown's trailing " (secs)" takes the shared countdown colors
            let color = color_from_rgba(color);
            if let Some(remaining) = entry.remaining_secs
                && let Some(split) = entry.text.rfind(" (")
            {
                let (label, countdown) = entry.text.split_at(split);
                self.frame.draw_text_heavy(label, text_x, y, font_size, color, true);
                let (label_width, _) = self.frame.measure_text_styled(label, font_size, true, false);
                let left = remaining - entry.created_at.elapsed().as_secs_f32();
                let mut countdown_color = colors::countdown(left);
                countdown_color.apply_opacity(opacity);
                self.frame
                    .draw_text_heavy(countdown, text_x + label_width, y, font_size, countdown_color, true);
            } else {
                self.frame
                    .draw_text_heavy(&entry.text, text_x, y, font_size, color, true);
            }

            y += line_height + entry_spacing;
        }

        // End frame (resize indicator, commit)
        self.frame.end_frame();
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Overlay Trait Implementation
// ─────────────────────────────────────────────────────────────────────────────

impl Overlay for AlertsOverlay {
    fn update_data(&mut self, data: OverlayData) -> bool {
        if let OverlayData::Alerts(alerts_data) = data {
            if alerts_data.entries.is_empty() {
                // No new alerts, but may need to render for fade updates
                !self.entries.is_empty()
            } else {
                self.add_alerts(alerts_data.entries);
                true
            }
        } else {
            false
        }
    }

    fn update_config(&mut self, config: OverlayConfigUpdate) {
        if let OverlayConfigUpdate::Alerts(alerts_config, european) = config {
            self.set_config(alerts_config);
            self.european_number_format = european;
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

    /// Alerts need continuous render while fading
    fn needs_render(&self) -> bool {
        !self.entries.is_empty()
    }
}
