//! A column of text rows sharing one font size and one value grid
//!
//! [`TextRows::fit`] shrinks the text until every row fits the width and works
//! out the positions; [`TextRows::draw`] draws them.

use tiny_skia::Color;

use crate::frame::OverlayFrame;
use crate::widgets::{CompoundLayout, CompoundRow, LabeledValue, colors};

/// Heading text relative to the other rows
const HEADING_RATIO: f32 = 1.1;
/// Smallest size heading text shrinks to before truncating
const MIN_HEADING_SCALE: f32 = 0.55;
/// Minimum line height relative to the font size before rows would overlap
const MIN_LINE_RATIO: f32 = 1.1;

pub enum TextRow {
    Separator,
    /// Bold text without a label
    Heading {
        text: String,
        color: Color,
        /// Bytes at the end of the text that truncation keeps
        tail_len: usize,
    },
    Labeled(LabeledValue),
    /// Lines its values up with the other grid rows
    Grid(CompoundRow),
    /// Keeps its own column widths
    OwnGrid(CompoundRow),
}

#[derive(Debug, Clone, Copy)]
pub struct TextRowsStyle {
    pub padding: f32,
    /// Row font size before shrinking to fit
    pub font_size: f32,
    /// Grows when the text would overlap the next row
    pub line_height: f32,
    pub separator_thickness: f32,
}

pub struct TextRows {
    /// Each row with its text baseline, or its top edge for separators
    rows: Vec<(TextRow, f32)>,
    grid: CompoundLayout,
    row_font: f32,
    heading_font: f32,
    style: TextRowsStyle,
    /// Total height with the padding above and below
    pub height: f32,
}

impl TextRows {
    pub fn fit(frame: &mut OverlayFrame, rows: Vec<TextRow>, style: TextRowsStyle) -> Self {
        let width = content_width(frame, &style);
        let grid_rows = rows.iter().filter_map(|row| match row {
            TextRow::Grid(compound) => Some(compound),
            _ => None,
        });
        let grid = CompoundLayout::new(frame, grid_rows, width, style.font_size);

        // Every row follows the grid, so the text renders at one size
        let row_font = grid.fitted_font_size();
        let full_heading_font = row_font * HEADING_RATIO;
        let heading_font = fit_headings(frame, &rows, width, full_heading_font);

        let line_height = style.line_height.max(style.font_size * MIN_LINE_RATIO);
        let separator_height = line_height * 0.5;
        // Positions ignore how far headings shrank, so rows don't jitter
        let font_of = |row: &TextRow| match row {
            TextRow::Heading { .. } => full_heading_font,
            _ => row_font,
        };

        let mut y_cursor = style.padding + rows.first().map_or(full_heading_font, font_of);
        let mut bottom = style.padding;
        let place = |row: TextRow| {
            let y = if matches!(row, TextRow::Separator) {
                // Halfway between the baselines around it, raised to look centered
                let (above, below) = (y_cursor - line_height, y_cursor + separator_height);
                let center = (above + below) * 0.5 - row_font * 0.25;
                let top = center - style.separator_thickness * 0.5;
                bottom = top + style.separator_thickness;
                y_cursor = below;
                top
            } else {
                let baseline = y_cursor;
                bottom = baseline + font_of(&row) * 0.3;
                y_cursor += line_height;
                baseline
            };
            (row, y)
        };
        let rows = rows.into_iter().map(place).collect();

        Self {
            rows,
            grid,
            row_font,
            heading_font,
            style,
            height: bottom + style.padding,
        }
    }

    pub fn draw(&self, frame: &mut OverlayFrame) {
        let x = self.style.padding;
        let width = content_width(frame, &self.style);
        for (row, y) in &self.rows {
            match row {
                TextRow::Separator => {
                    frame.fill_rect(x, *y, width, self.style.separator_thickness, colors::separator_line());
                }
                TextRow::Heading { text, color, tail_len } => {
                    let text = frame.truncate_keeping_tail(text, *tail_len, width, self.heading_font, true);
                    frame.draw_text_with_glow(&text, x, *y, self.heading_font, *color, true, false);
                }
                TextRow::Labeled(labeled) => labeled.render(frame, x, *y, width, self.row_font),
                TextRow::Grid(compound) => compound.render(frame, x, *y, width, &self.grid),
                TextRow::OwnGrid(compound) => {
                    let own = CompoundLayout::new(frame, [compound], width, self.row_font);
                    compound.render(frame, x, *y, width, &own);
                }
            }
        }
    }
}

fn content_width(frame: &OverlayFrame, style: &TextRowsStyle) -> f32 {
    frame.width() as f32 - style.padding * 2.0
}

/// One size for all headings: the smallest any of them needs to fit
fn fit_headings(frame: &mut OverlayFrame, rows: &[TextRow], width: f32, full_font: f32) -> f32 {
    let mut font = full_font;
    for row in rows {
        if let TextRow::Heading { text, .. } = row {
            let (text_width, _) = frame.measure_text_styled(text, full_font, true, false);
            if text_width > width {
                font = font.min((full_font * width / text_width).max(full_font * MIN_HEADING_SCALE));
            }
        }
    }
    font
}
