//! Places a list: title on top, rows below it, background behind both

use crate::frame::OverlayFrame;
use crate::widgets::Header;

#[derive(Debug, Clone, Copy)]
pub(crate) struct ListLayout<'a> {
    pub title: Option<&'a str>,
    pub title_font_size: f32,
    /// Space above and below the title's line
    pub title_spacing: f32,
    /// Draw the title as a row this tall, `title_spacing` below it, instead of
    /// a text line with its separator
    pub title_row: Option<f32>,
    /// Keeps rows, and the title above them, at the bottom of the window
    pub stack_from_bottom: bool,
    /// Stacked from the bottom, cut off the first row instead of the last when
    /// the window is too short
    pub keep_last_row: bool,
    pub dynamic_background: bool,
}

impl ListLayout<'_> {
    /// A list that never has a title. Stacked from the bottom, its last row is
    /// the most important one, so rows that don't fit run off the top
    pub(crate) fn untitled(stack_from_bottom: bool, dynamic_background: bool) -> Self {
        Self {
            title: None,
            title_font_size: 0.0,
            title_spacing: 0.0,
            title_row: None,
            stack_from_bottom,
            keep_last_row: true,
            dynamic_background,
        }
    }

    fn title_height(&self, frame: &OverlayFrame) -> f32 {
        if let Some(row) = self.title_row {
            return if self.title.is_some() {
                row + self.title_spacing
            } else {
                0.0
            };
        }
        Header::space(
            self.title.is_some(),
            self.title_font_size,
            self.title_spacing,
            frame.scale_factor(),
        )
    }

    /// Height the window leaves for rows
    pub fn available_height(&self, frame: &OverlayFrame) -> f32 {
        frame.height() as f32 - frame.edge_margin() * 2.0 - self.title_height(frame)
    }

    /// Begin the frame, draw the title and return where the first row goes.
    /// `rows_height` is all rows with the gaps between them, 0 without rows
    /// (see [`stacked_height`]).
    pub fn begin(&self, frame: &mut OverlayFrame, rows_height: f32) -> f32 {
        let padding = frame.edge_margin();
        let title_height = self.title_height(frame);
        let content_height = match title_height + rows_height {
            0.0 => 0.0,
            height => height + padding * 2.0,
        };

        let top = padding + title_height;
        let rows_y = if self.stack_from_bottom && rows_height > 0.0 {
            let rows_y = frame.height() as f32 - padding - rows_height;
            if self.keep_last_row { rows_y } else { rows_y.max(top) }
        } else {
            top
        };
        let title_y = rows_y - title_height;

        frame.begin_content(self.dynamic_background, title_y - padding, content_height);
        if let Some(title) = self.title {
            let width = frame.content_width();
            let header = Header::new(title).with_color(frame.text_color());
            match self.title_row {
                Some(row) => header.render_row(frame, padding, title_y, width, row, self.title_font_size),
                None => {
                    header.render(frame, padding, title_y, width, self.title_font_size, self.title_spacing);
                }
            }
        }
        rows_y
    }
}

/// Height of `count` rows with `gap` between them
pub(crate) fn stacked_height(count: usize, row: f32, gap: f32) -> f32 {
    count as f32 * row + count.saturating_sub(1) as f32 * gap
}
