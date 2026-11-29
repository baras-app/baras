//! PvP Scorecard Overlay
//!
//! The local player's own scoreboard line for the current/last warzone match
//! or arena round, as raw totals in the in-game scoreboard's order.

use baras_types::formatting;

use super::{Overlay, OverlayConfigUpdate, OverlayData};
use crate::frame::OverlayFrame;
use crate::platform::{OverlayConfig, PlatformError};
use crate::utils::color_from_rgba;
use crate::widgets::{Header, LabeledValue, colors};
use tiny_skia::Color;

// ─────────────────────────────────────────────────────────────────────────────
// Data & Config
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct PvpScorecardConfig {
    pub show_title: bool,
    pub font_scale: f32,
    pub font_color: [u8; 4],
    pub label_color: [u8; 4],
    pub dynamic_background: bool,
}

impl From<&baras_types::PvpScorecardOverlayConfig> for PvpScorecardConfig {
    fn from(c: &baras_types::PvpScorecardOverlayConfig) -> Self {
        Self {
            show_title: c.show_title,
            font_scale: c.font_scale,
            font_color: c.font_color,
            label_color: c.label_color,
            dynamic_background: c.dynamic_background,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PvpScorecardData {
    /// Header text, e.g. "Arena · Orbital Station"
    pub title: String,
    pub medals: u32,
    pub damage: i64,
    pub healing: i64,
    pub protection: i64,
    pub damage_taken: i64,
    pub killing_blows: u32,
    pub participation_kills: u32,
    pub deaths: u32,
}

// ─────────────────────────────────────────────────────────────────────────────
// Overlay
// ─────────────────────────────────────────────────────────────────────────────

const BASE_WIDTH: f32 = 220.0;
const BASE_HEIGHT: f32 = 180.0;
const BASE_FONT_SIZE: f32 = 14.0;
const BASE_PADDING: f32 = 6.0;
const BASE_HEADER_SPACING: f32 = 3.0;
const LINE_RATIO: f32 = 1.35;
const ROW_COUNT: usize = 7;
/// Labels are secondary: smaller and regular weight
const LABEL_SCALE: f32 = 0.8;

pub struct PvpScorecardOverlay {
    frame: OverlayFrame,
    config: PvpScorecardConfig,
    /// None = no PvP fight to show (before any PvP, or after a PvE fight)
    data: Option<PvpScorecardData>,
    european_number_format: bool,
}

impl PvpScorecardOverlay {
    pub fn new(window_config: OverlayConfig, config: PvpScorecardConfig) -> Result<Self, PlatformError> {
        let mut frame = OverlayFrame::new(window_config, BASE_WIDTH, BASE_HEIGHT)?;
        frame.set_label("PvP Scorecard");
        Ok(Self {
            frame,
            config,
            data: None,
            european_number_format: false,
        })
    }

    pub fn set_config(&mut self, config: PvpScorecardConfig) {
        self.config = config;
    }

    fn number(&self, n: i64) -> String {
        let n = n.clamp(0, i32::MAX as i64) as i32;
        formatting::format_thousands_eu(&formatting::format_thousands(n), self.european_number_format)
    }

    /// Label, value and value color, colored like the personal overlay's categories
    fn rows(&self, d: &PvpScorecardData, plain: Color) -> [(&'static str, String, Color); ROW_COUNT] {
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
        let padding = self.frame.scaled(BASE_PADDING);
        let font_size = self.frame.scaled(BASE_FONT_SIZE) * self.config.font_scale.clamp(0.3, 3.0);
        let header_font_size = font_size * 0.9;
        let header_spacing = self.frame.scaled(BASE_HEADER_SPACING);
        let line_height = font_size * LINE_RATIO;

        // Nothing to show: no background either (move mode still shows the bounds)
        let Some(data) = self.data.clone() else {
            self.frame.begin_frame_with_content_height(0.0);
            self.frame.end_frame();
            return;
        };

        let header_height = if self.config.show_title {
            Header::height(header_font_size, header_spacing, self.frame.scale_factor())
        } else {
            0.0
        };
        if self.config.dynamic_background {
            let content = padding * 2.0 + header_height + line_height * ROW_COUNT as f32;
            self.frame.begin_frame_with_content_height(content);
        } else {
            self.frame.begin_frame();
        }

        let width = self.frame.width() as f32 - padding * 2.0;
        let value_color = color_from_rgba(self.config.font_color);
        let label_color = color_from_rgba(self.config.label_color);

        let mut y = padding;
        if self.config.show_title {
            y = Header::new(&data.title).with_color(value_color).render(
                &mut self.frame,
                padding,
                y,
                width,
                header_font_size,
                header_spacing,
            );
        }

        for (label, value, color) in self.rows(&data, value_color) {
            // y is the row's top edge; text draws at its baseline
            LabeledValue::new(label, value)
                .with_label_color(label_color)
                .with_label_bold(false)
                .with_label_scale(LABEL_SCALE)
                .with_value_color(color)
                .render(&mut self.frame, padding, y + font_size, width, font_size);
            y += line_height;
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
