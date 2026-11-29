//! Notes Overlay
//!
//! Displays encounter notes in a text overlay.
//! Notes are written in Markdown format and displayed with basic formatting.

use super::{Overlay, OverlayConfigUpdate, OverlayData};
use crate::frame::OverlayFrame;
use crate::platform::{OverlayConfig, PlatformError};
use crate::utils::color_from_rgba;

mod parse;
use parse::{NotesLine, TextSpan, parse_lines};

/// Configuration for the notes overlay (matches baras_types::NotesOverlayConfig)
#[derive(Debug, Clone)]
pub struct NotesConfig {
    /// Font size for notes text
    pub font_size: u8,
    /// Font color for notes text (RGBA)
    pub font_color: [u8; 4],
    pub dynamic_background: bool,
}

impl Default for NotesConfig {
    fn default() -> Self {
        Self {
            font_size: 14,
            font_color: [255, 255, 255, 255],
            dynamic_background: false,
        }
    }
}

/// Data sent from service to notes overlay
#[derive(Debug, Clone, Default)]
pub struct NotesData {
    /// The notes text (Markdown format)
    pub text: String,
    /// Boss/encounter name for the header
    pub boss_name: String,
}

/// Base dimensions for scaling calculations
const BASE_WIDTH: f32 = 400.0;
const BASE_HEIGHT: f32 = 300.0;

/// Base layout values (at BASE_WIDTH x BASE_HEIGHT)
const BASE_LINE_HEIGHT: f32 = 18.0;
const BASE_PADDING: f32 = 8.0;
const BASE_HEADER_SPACING: f32 = 6.0;

const SAMPLE_BOSS: &str = "Boss Name";
const SAMPLE_TEXT: &str = "Stack on the tank before the cast\n1. Interrupt **Lightning Burst**\n2. Spread for *Static Field*\n- Healers save a cooldown for enrage";

/// Notes text overlay
pub struct NotesOverlay {
    frame: OverlayFrame,
    config: NotesConfig,
    /// Current notes data
    data: NotesData,
    /// Cached parsed lines for rendering
    lines: Vec<NotesLine>,
    european_number_format: bool,
}

impl NotesOverlay {
    /// Create a new notes overlay
    pub fn new(window_config: OverlayConfig, config: NotesConfig) -> Result<Self, PlatformError> {
        let mut frame = OverlayFrame::new(window_config, BASE_WIDTH, BASE_HEIGHT)?;
        frame.set_label("Notes");

        Ok(Self {
            frame,
            config,
            data: NotesData::default(),
            lines: Vec::new(),
            european_number_format: false,
        })
    }

    /// Update the config
    pub fn set_config(&mut self, config: NotesConfig) {
        self.config = config;
    }

    /// Set the notes data and parse it for rendering
    pub fn set_data(&mut self, data: NotesData) {
        self.data = data;
        self.lines = parse_lines(&self.data.text);
    }

    /// Clear the notes
    pub fn clear(&mut self) {
        self.data = NotesData::default();
        self.lines.clear();
    }

    /// Render the overlay; in move mode with no note set, a sample stands in
    pub fn render(&mut self) {
        if self.frame.is_in_move_mode() && self.data.text.is_empty() && self.data.boss_name.is_empty() {
            let sample = NotesData {
                text: SAMPLE_TEXT.to_string(),
                boss_name: SAMPLE_BOSS.to_string(),
            };
            let live = std::mem::replace(&mut self.data, sample);
            let live_lines = std::mem::take(&mut self.lines);
            self.lines = parse_lines(&self.data.text);
            self.render_layout();
            self.data = live;
            self.lines = live_lines;
        } else {
            self.render_layout();
        }
    }

    fn render_layout(&mut self) {
        let padding = BASE_PADDING;
        let line_height = self.frame.scaled(BASE_LINE_HEIGHT);
        let header_spacing = self.frame.scaled(BASE_HEADER_SPACING);
        let font_size = self.frame.scaled(self.config.font_size as f32);
        let header_font_size = font_size * 1.1;

        // Calculate content height for dynamic background
        if self.config.dynamic_background {
            let mut content_h = padding;
            if !self.data.boss_name.is_empty() {
                content_h += header_font_size + header_spacing * 2.0;
            }
            for line in &self.lines {
                if line.is_divider {
                    content_h += font_size + line_height * 0.3;
                } else if line.is_blank() {
                    content_h += line_height * 0.5;
                } else {
                    content_h += line_height;
                }
            }
            content_h += padding;
            self.frame.begin_frame_with_content_height(content_h);
        } else {
            self.frame.begin_frame();
        }

        // If no data, show placeholder
        if self.data.text.is_empty() && self.data.boss_name.is_empty() {
            self.frame.draw_text_glowed(
                "No notes",
                padding,
                padding + font_size,
                font_size,
                color_from_rgba([128, 128, 128, 128]),
            );
            self.frame.end_frame();
            return;
        }

        let mut y = padding;

        // Draw boss name header if present
        if !self.data.boss_name.is_empty() {
            y += header_font_size;
            self.frame.draw_text_glowed(
                &self.data.boss_name,
                padding,
                y,
                header_font_size,
                color_from_rgba([255, 220, 100, 255]), // Yellow/gold for header
            );
            y += header_spacing * 2.0;
        }

        // Draw notes lines
        let divider_color = color_from_rgba([100, 100, 100, 200]);

        let col_gap = font_size;
        let mut col_widths: Vec<f32> = Vec::new();

        for (i, line) in self.lines.iter().enumerate() {
            // Handle dividers - draw as a line of dashes
            if line.is_divider {
                y += font_size;
                // Check bounds
                if y > self.frame.height() as f32 - padding {
                    break;
                }
                // Draw divider as repeated dash characters
                self.frame.draw_text_glowed(
                    "────────────────────────────",
                    padding,
                    y,
                    font_size * 0.8,
                    divider_color,
                );
                y += line_height * 0.3;
                continue;
            }

            // Handle empty lines (spacing)
            if line.is_blank() {
                y += line_height * 0.5;
                continue;
            }

            y += font_size;

            // Check if we've exceeded the visible area
            if y > self.frame.height() as f32 - padding {
                break;
            }

            let color = if line.is_header {
                // Section headers in a slightly different color (light blue)
                [200, 200, 255, 255]
            } else {
                self.config.font_color
            };

            let size = if line.is_header { font_size * 1.05 } else { font_size };

            if line.is_table_row() {
                // First row of a table: size every column to its widest cell
                if i == 0 || !self.lines[i - 1].is_table_row() {
                    col_widths.clear();
                    for row in self.lines[i..].iter().take_while(|l| l.is_table_row()) {
                        for (c, cell) in row.cells.iter().enumerate() {
                            let w = spans_width(&mut self.frame, cell, size);
                            match col_widths.get_mut(c) {
                                Some(max) => *max = max.max(w),
                                None => col_widths.push(w),
                            }
                        }
                    }
                }
                let mut x = padding;
                for (cell, w) in line.cells.iter().zip(&col_widths) {
                    draw_spans(&mut self.frame, cell, x, y, size, color, false);
                    x += w + col_gap;
                }
            } else {
                draw_spans(&mut self.frame, &line.spans, padding, y, size, color, line.is_header);
            }

            y += line_height - font_size;
        }

        // End frame (resize indicator, commit)
        self.frame.end_frame();
    }
}

/// Draw spans left to right from `x`; headers are always bold
fn draw_spans(
    frame: &mut OverlayFrame,
    spans: &[TextSpan],
    mut x: f32,
    y: f32,
    size: f32,
    color: [u8; 4],
    header: bool,
) {
    for span in spans.iter().filter(|s| !s.text.is_empty()) {
        let bold = span.bold || header;
        frame.draw_text_styled(&span.text, x, y, size, color_from_rgba(color), bold, span.italic);
        x += frame.measure_text_styled(&span.text, size, bold, span.italic).0;
    }
}

fn spans_width(frame: &mut OverlayFrame, spans: &[TextSpan], size: f32) -> f32 {
    spans
        .iter()
        .map(|s| frame.measure_text_styled(&s.text, size, s.bold, s.italic).0)
        .sum()
}

// ─────────────────────────────────────────────────────────────────────────────
// Overlay Trait Implementation
// ─────────────────────────────────────────────────────────────────────────────

impl Overlay for NotesOverlay {
    fn update_data(&mut self, data: OverlayData) -> bool {
        if let OverlayData::Notes(notes_data) = data {
            let was_empty = self.data.text.is_empty();
            let is_empty = notes_data.text.is_empty();
            let changed = self.data.text != notes_data.text || self.data.boss_name != notes_data.boss_name;

            if changed {
                self.set_data(notes_data);
                true
            } else {
                // Return true if we went from empty to non-empty or vice versa
                was_empty != is_empty
            }
        } else {
            false
        }
    }

    fn update_config(&mut self, config: OverlayConfigUpdate) {
        if let OverlayConfigUpdate::Notes(notes_config, european) = config {
            self.set_config(notes_config);
            self.european_number_format = european;
        }
    }

    fn render(&mut self) {
        NotesOverlay::render(self);
    }

    fn frame(&self) -> &OverlayFrame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut OverlayFrame {
        &mut self.frame
    }
}
