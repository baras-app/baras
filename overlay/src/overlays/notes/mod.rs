//! Notes Overlay
//!
//! Displays encounter notes in a text overlay.
//! Notes are written in Markdown format and displayed with basic formatting.

mod data;
mod parse;
mod samples;

use super::{Overlay, OverlayConfigUpdate, OverlayData};
use crate::frame::OverlayFrame;
use crate::platform::{OverlayConfig, PlatformError};
use crate::utils::color_from_rgba;
use crate::widgets::Header;
use baras_types::NotesOverlayConfig;
use tiny_skia::Color;

pub use data::NotesData;
use parse::{NotesLine, TextSpan, parse_lines};
use samples::{SAMPLE_BOSS, SAMPLE_TEXT};

/// Base layout values (at 100% scale)
const BASE_LINE_HEIGHT: f32 = 18.0;
const BASE_HEADER_SPACING: f32 = 6.0;
/// Around the text, not scaled
const PADDING: f32 = 8.0;

const TITLE_COLOR: [u8; 4] = [255, 220, 100, 255];
const SECTION_COLOR: [u8; 4] = [200, 200, 255, 255];
const DIVIDER_COLOR: [u8; 4] = [100, 100, 100, 200];
const DIVIDER: &str = "────────────────────────────";

/// Notes text overlay
pub struct NotesOverlay {
    frame: OverlayFrame,
    config: NotesOverlayConfig,
    /// Current notes data
    data: NotesData,
    /// Cached parsed lines for rendering
    lines: Vec<NotesLine>,
}

impl NotesOverlay {
    /// Create a new notes overlay
    pub fn new(window_config: OverlayConfig, config: NotesOverlayConfig) -> Result<Self, PlatformError> {
        let mut frame = OverlayFrame::new(window_config)?;
        frame.set_label("Notes");

        Ok(Self {
            frame,
            config,
            data: NotesData::default(),
            lines: Vec::new(),
        })
    }

    /// Update the config
    pub fn set_config(&mut self, config: NotesOverlayConfig) {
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
        let is_empty = self.data.text.is_empty() && self.data.boss_name.is_empty();
        if is_empty && self.frame.is_in_move_mode() {
            self.render_layout(SAMPLE_BOSS, &parse_lines(SAMPLE_TEXT));
            return;
        }
        let boss_name = std::mem::take(&mut self.data.boss_name);
        let lines = std::mem::take(&mut self.lines);
        self.render_layout(&boss_name, &lines);
        self.data.boss_name = boss_name;
        self.lines = lines;
    }

    fn font_size(&self) -> f32 {
        self.frame.scaled(self.config.font_size as f32)
    }

    fn line_height(&self, line: &NotesLine) -> f32 {
        let line_height = self.frame.scaled(BASE_LINE_HEIGHT);
        if line.is_divider {
            self.font_size() + line_height * 0.3
        } else if line.is_blank() {
            line_height * 0.5
        } else {
            line_height
        }
    }

    fn render_layout(&mut self, boss_name: &str, lines: &[NotesLine]) {
        let font_size = self.font_size();
        let title_font_size = font_size * 1.1;
        let title_spacing = self.frame.scaled(BASE_HEADER_SPACING);
        let show_title = !boss_name.is_empty();
        let title_height = Header::space(show_title, title_font_size, title_spacing, self.frame.scale_factor());
        let lines_height: f32 = lines.iter().map(|line| self.line_height(line)).sum();
        let content_height = title_height + lines_height + PADDING * 2.0;
        self.frame
            .begin_content(self.config.dynamic_background, 0.0, content_height);

        let mut y_cursor = PADDING;
        if show_title {
            let width = self.frame.width() as f32 - PADDING * 2.0;
            y_cursor = Header::new(boss_name).with_color(color_from_rgba(TITLE_COLOR)).render(
                &mut self.frame,
                PADDING,
                y_cursor,
                width,
                title_font_size,
                title_spacing,
            );
        }

        let bottom = self.frame.height() as f32 - PADDING;
        let mut column_widths = Vec::new();
        for (i, line) in lines.iter().enumerate() {
            let baseline = y_cursor + font_size;
            y_cursor += self.line_height(line);
            if line.is_blank() && !line.is_divider {
                continue;
            }
            if baseline > bottom {
                break;
            }
            // First row of a table: size every column to its widest cell
            if line.is_table_row() && !i.checked_sub(1).is_some_and(|above| lines[above].is_table_row()) {
                column_widths = table_column_widths(&mut self.frame, &lines[i..], font_size);
            }
            draw_line(&mut self.frame, line, baseline, font_size, &column_widths);
        }
        self.frame.end_frame();
    }
}

fn draw_line(frame: &mut OverlayFrame, line: &NotesLine, baseline: f32, font_size: f32, column_widths: &[f32]) {
    if line.is_divider {
        let color = color_from_rgba(DIVIDER_COLOR);
        frame.draw_text_glowed(DIVIDER, PADDING, baseline, font_size * 0.8, color);
    } else if line.is_table_row() {
        let color = frame.text_color();
        let mut x_cursor = PADDING;
        for (cell, width) in line.cells.iter().zip(column_widths) {
            draw_spans(frame, cell, x_cursor, baseline, font_size, color);
            // Columns are one character height apart
            x_cursor += width + font_size;
        }
    } else if line.is_header {
        let color = color_from_rgba(SECTION_COLOR);
        draw_spans(frame, &line.spans, PADDING, baseline, font_size * 1.05, color);
    } else {
        let color = frame.text_color();
        draw_spans(frame, &line.spans, PADDING, baseline, font_size, color);
    }
}

/// Widest cell of every column in the table that `lines` starts with
fn table_column_widths(frame: &mut OverlayFrame, lines: &[NotesLine], font_size: f32) -> Vec<f32> {
    let mut widths: Vec<f32> = Vec::new();
    for row in lines.iter().take_while(|line| line.is_table_row()) {
        widths.resize(widths.len().max(row.cells.len()), 0.0);
        for (width, cell) in widths.iter_mut().zip(&row.cells) {
            *width = width.max(spans_width(frame, cell, font_size));
        }
    }
    widths
}

/// Draw spans left to right from `x`
fn draw_spans(frame: &mut OverlayFrame, spans: &[TextSpan], mut x: f32, y: f32, size: f32, color: Color) {
    for span in spans.iter().filter(|s| !s.text.is_empty()) {
        frame.draw_text_with_glow(&span.text, x, y, size, color, span.bold, span.italic);
        x += frame.measure_text_styled(&span.text, size, span.bold, span.italic).0;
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
        if let OverlayConfigUpdate::Notes(notes_config, _) = config {
            self.set_config(notes_config);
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
