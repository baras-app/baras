//! PvP Scorecard Overlay
//!
//! The local player's own scoreboard line for the current/last warzone match
//! or arena round, as raw totals in the in-game scoreboard's order.

mod data;

use baras_types::{PvpScorecardOverlayConfig, formatting};

pub use data::PvpScorecardData;

use super::{Overlay, OverlayConfigUpdate, OverlayData};
use crate::frame::OverlayFrame;
use crate::platform::{OverlayConfig, PlatformError};
use crate::utils::color_from_rgba;
use crate::widgets::{Header, LabeledValue, colors};
use tiny_skia::Color;

// ─────────────────────────────────────────────────────────────────────────────
// Overlay
// ─────────────────────────────────────────────────────────────────────────────

const BASE_WIDTH: f32 = 220.0;
const BASE_HEIGHT: f32 = 180.0;
const BASE_FONT_SIZE: f32 = 14.0;
const BASE_PADDING: f32 = 6.0;
const BASE_HEADER_SPACING: f32 = 3.0;
const LINE_RATIO: f32 = 1.35;
/// Labels are secondary: smaller and regular weight
const LABEL_SCALE: f32 = 0.8;

pub struct PvpScorecardOverlay {
    frame: OverlayFrame,
    config: PvpScorecardOverlayConfig,
    /// None = no PvP fight to show (before any PvP, or after a PvE fight)
    data: Option<PvpScorecardData>,
    european_number_format: bool,
}

impl PvpScorecardOverlay {
    pub fn new(window_config: OverlayConfig, config: PvpScorecardOverlayConfig) -> Result<Self, PlatformError> {
        let mut frame = OverlayFrame::window_scaled(window_config, BASE_WIDTH, BASE_HEIGHT)?;
        frame.set_label("PvP Scorecard");
        Ok(Self {
            frame,
            config,
            data: None,
            european_number_format: false,
        })
    }

    pub fn set_config(&mut self, config: PvpScorecardOverlayConfig) {
        self.config = config;
    }

    fn number(&self, n: i64) -> String {
        let n = n.clamp(0, i32::MAX as i64) as i32;
        formatting::format_thousands_eu(&formatting::format_thousands(n), self.european_number_format)
    }

    /// Label, value and value color, colored like the personal overlay's categories
    fn rows(&self, d: &PvpScorecardData, plain: Color) -> [(&'static str, String, Color); 7] {
        [
            ("Medals", d.medals.to_string(), colors::yellow()),
            ("Damage", self.number(d.damage), colors::stat_damage()),
            ("Healing", self.number(d.healing), colors::stat_healing()),
            ("Protection", self.number(d.protection), colors::stat_threat()),
            ("Damage Taken", self.number(d.damage_taken), colors::stat_mitigation()),
            (
                "Kills",
                format!("{} / {}", d.killing_blows, d.participation_kills),
                plain,
            ),
            ("Deaths", d.deaths.to_string(), plain),
        ]
    }

    pub fn render(&mut self) {
        // Nothing to show: no background either (move mode still shows the bounds)
        let Some(data) = &self.data else {
            self.frame.begin_content(true, 0.0, 0.0);
            self.frame.end_frame();
            return;
        };

        let padding = self.frame.scaled(BASE_PADDING);
        let width = self.frame.width() as f32 - padding * 2.0;
        let font_size = self.frame.scaled(BASE_FONT_SIZE) * self.config.font_scale.clamp(0.3, 3.0);
        let line_height = font_size * LINE_RATIO;
        let title_font_size = font_size * 0.9;
        let title_spacing = self.frame.scaled(BASE_HEADER_SPACING);
        let scale = self.frame.scale_factor();
        let title_height = Header::space(self.config.show_title, title_font_size, title_spacing, scale);

        let text_color = self.frame.text_color();
        let label_color = self.config.label_color.map_or(text_color, color_from_rgba);
        let rows = self.rows(data, text_color);
        let content_height = padding * 2.0 + title_height + line_height * rows.len() as f32;
        self.frame
            .begin_content(self.config.dynamic_background, 0.0, content_height);

        let mut y_cursor = padding;
        if self.config.show_title {
            y_cursor = Header::new(&data.title).with_color(text_color).render(
                &mut self.frame,
                padding,
                y_cursor,
                width,
                title_font_size,
                title_spacing,
            );
        }
        for (label, value, color) in rows {
            LabeledValue::new(label, value)
                .with_label_color(label_color)
                .with_label_bold(false)
                .with_label_scale(LABEL_SCALE)
                .with_value_color(color)
                .render(&mut self.frame, padding, y_cursor + font_size, width, font_size);
            y_cursor += line_height;
        }
        self.frame.end_frame();
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Overlay Trait Implementation
// ─────────────────────────────────────────────────────────────────────────────

impl Overlay for PvpScorecardOverlay {
    fn update_data(&mut self, data: OverlayData) -> bool {
        if let OverlayData::PvpScorecard(card) = data
            && card != self.data
        {
            self.data = card;
            true
        } else {
            false
        }
    }

    fn update_config(&mut self, config: OverlayConfigUpdate) {
        if let OverlayConfigUpdate::PvpScorecard(cfg, european) = config {
            self.set_config(cfg);
            self.european_number_format = european;
        }
    }

    fn render(&mut self) {
        PvpScorecardOverlay::render(self);
    }

    fn frame(&self) -> &OverlayFrame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut OverlayFrame {
        &mut self.frame
    }
}
