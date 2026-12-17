//! Personal Stats Overlay
//!
//! Displays the primary player's combat statistics as text items.
//! Supports both single-value rows (info stats, APM) and compound
//! multi-value rows (damage group, healing group, etc.).

mod data;
mod values;

use baras_core::context::{PersonalOverlayConfig, PersonalStat};

pub use data::PersonalStats;

use super::{Overlay, OverlayConfigUpdate, OverlayData};
use crate::frame::OverlayFrame;
use crate::platform::{OverlayConfig, PlatformError};
use crate::utils::{clamp_font_scale, color_from_rgba};
use crate::widgets::{CompoundRow, LabeledValue, TextRow, TextRows, TextRowsStyle};
use tiny_skia::Color;
use values::{StatRow, category_color, pull_count_len};

/// Base dimensions for scaling calculations (text scales with width only;
/// BASE_HEIGHT only feeds the frame's default scale_factor)
const BASE_WIDTH: f32 = 200.0;
const BASE_HEIGHT: f32 = 180.0;
const BASE_FONT_SIZE: f32 = 13.0;
const BASE_LINE_HEIGHT: f32 = 18.0;
const BASE_PADDING: f32 = 8.0;
const BASE_SEPARATOR_THICKNESS: f32 = 2.0;
/// Row font relative to the base font size
const ROW_FONT_RATIO: f32 = 0.85;

/// Personal stats overlay showing player metrics as text
pub struct PersonalOverlay {
    frame: OverlayFrame,
    config: PersonalOverlayConfig,
    stats: PersonalStats,
    /// Fed by operation timer ticks, independent of combat metric updates
    operation_time_secs: u64,
    european_number_format: bool,
}

impl PersonalOverlay {
    /// Create a new personal overlay
    pub fn new(window_config: OverlayConfig, config: PersonalOverlayConfig) -> Result<Self, PlatformError> {
        let mut frame = OverlayFrame::window_scaled(window_config, BASE_WIDTH, BASE_HEIGHT)?;
        frame.set_label("Personal Stats");

        Ok(Self {
            frame,
            config,
            stats: PersonalStats::default(),
            operation_time_secs: 0,
            european_number_format: false,
        })
    }

    /// Update the config
    pub fn set_config(&mut self, config: PersonalOverlayConfig) {
        self.config = config;
    }

    /// Update the stats
    pub fn set_stats(&mut self, stats: PersonalStats) {
        self.stats = stats;
    }

    /// The visible stats as rows. Drops legacy and hidden stats, plus
    /// separators that would lead the list or double up (e.g. when every row
    /// between two separators is hidden).
    fn build_rows(&self) -> Vec<TextRow> {
        let font_color = self.frame.text_color();
        let label_color = self.config.label_color.map_or(font_color, color_from_rgba);
        let mut rows = Vec::with_capacity(self.config.visible_stats.len());

        for &stat in &self.config.visible_stats {
            if stat.is_legacy() {
                continue;
            }
            if stat == PersonalStat::Separator {
                if matches!(rows.last(), Some(r) if !matches!(r, TextRow::Separator)) {
                    rows.push(TextRow::Separator);
                }
                continue;
            }
            let row = self
                .stats
                .row(stat, self.operation_time_secs, self.european_number_format);
            // No difficulty (open world) is always hidden: the encounter name already says it
            if row.is_empty() && (self.config.hide_empty_values || stat == PersonalStat::Difficulty) {
                continue;
            }
            let value_color = if self.config.auto_color_values && !stat.is_info() {
                category_color(stat, font_color)
            } else {
                font_color
            };
            rows.push(text_row(stat, row, label_color, value_color));
        }
        rows
    }

    /// Render the overlay
    pub fn render(&mut self) {
        // Width-only scaling: rows are laid out horizontally, so a taller
        // window adds rows of room, not bigger text.
        let scale = self.frame.width() as f32 / BASE_WIDTH;
        let style = TextRowsStyle {
            padding: BASE_PADDING * scale,
            font_size: BASE_FONT_SIZE * clamp_font_scale(self.config.font_scale) * scale * ROW_FONT_RATIO,
            line_height: BASE_LINE_HEIGHT * scale * self.config.line_spacing.clamp(0.7, 1.5),
            separator_thickness: (BASE_SEPARATOR_THICKNESS * scale).max(1.0),
        };

        let rows = self.build_rows();
        let rows = TextRows::fit(&mut self.frame, rows, style);
        self.frame
            .begin_content(self.config.dynamic_background, 0.0, rows.height);
        rows.draw(&mut self.frame);
        self.frame.end_frame();
    }
}

fn text_row(stat: PersonalStat, row: StatRow, label_color: Color, value_color: Color) -> TextRow {
    let mut values: Vec<_> = row.values.into_iter().map(|v| v.value).collect();
    if values.len() > 1 {
        let compound = CompoundRow::new(row.label, values)
            .with_label_color(label_color)
            .with_value_color(value_color);
        // Phase names vary wildly in width; keep them out of the shared grid
        return match stat {
            PersonalStat::PhaseGroup => TextRow::OwnGrid(compound),
            _ => TextRow::Grid(compound),
        };
    }

    let text = values.pop().map(|v| v.value).unwrap_or_default();
    if row.label.is_empty() {
        let tail_len = match stat {
            PersonalStat::EncounterName => pull_count_len(&text),
            _ => 0,
        };
        return TextRow::Heading {
            text,
            color: value_color,
            tail_len,
        };
    }
    TextRow::Labeled(
        LabeledValue::new(row.label, text)
            .with_label_color(label_color)
            .with_value_color(value_color)
            .with_label_bold(false),
    )
}

// ─────────────────────────────────────────────────────────────────────────────
// Overlay Trait Implementation
// ─────────────────────────────────────────────────────────────────────────────

impl Overlay for PersonalOverlay {
    fn update_data(&mut self, data: OverlayData) -> bool {
        match data {
            OverlayData::Personal(stats) => {
                self.set_stats(stats);
                true
            }
            OverlayData::OperationTimer(timer) => {
                let changed = self.operation_time_secs != timer.elapsed_secs;
                self.operation_time_secs = timer.elapsed_secs;
                changed && self.config.visible_stats.contains(&PersonalStat::OperationTime)
            }
            _ => false,
        }
    }

    fn update_config(&mut self, config: OverlayConfigUpdate) {
        if let OverlayConfigUpdate::Personal(personal_config, european) = config {
            self.set_config(personal_config);
            self.european_number_format = european;
        }
    }

    fn render(&mut self) {
        PersonalOverlay::render(self);
    }

    fn frame(&self) -> &OverlayFrame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut OverlayFrame {
        &mut self.frame
    }
}
