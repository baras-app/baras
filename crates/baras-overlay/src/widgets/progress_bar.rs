#![allow(clippy::too_many_arguments)]
use baras_types::frame_style::{BarTrack, MAX_BAR_GRADIENT};
use tiny_skia::Color;

use crate::frame::OverlayFrame;
use crate::name_cover::{self, NameAlias, NameCover};
use crate::widgets::text::{INLINE_GAP, MIN_STACKED_SIZE};
use crate::widgets::{Align, TextLine, colors};

/// Opacity of a timer's shaded "could land now" zone
const WINDOW_ALPHA: f32 = 0.35;

/// Offsets left of the zero for the dividers between a zone's GCD cells (`zone` and `cell` in px)
fn gcd_dividers(zone: f32, cell: f32) -> impl Iterator<Item = f32> {
    // a partial cell at the bar's start still gets its divider; none within half a pixel of the edge
    let cells = if cell > 0.0 { (zone / cell).ceil() as usize } else { 0 };
    (1..cells)
        .map(move |k| k as f32 * cell)
        .filter(move |&d| d < zone - 0.5)
}

/// An X of half-size `half` centered on (`cx`, `cy`), drawn as small diamonds along both diagonals
fn draw_cross(frame: &mut OverlayFrame, cx: f32, cy: f32, half: f32, scale: f32, color: Color) {
    let dot = 1.2 * scale;
    let steps = (half * 2.0 / (dot * 0.6)).ceil() as i32;
    for i in 0..=steps {
        let d = -half + 2.0 * half * i as f32 / steps as f32;
        frame.fill_diamond(cx + d, cy + d, dot, color);
        frame.fill_diamond(cx + d, cy - d, dot, color);
    }
}

pub fn lighten_color(color: Color, amount: f32) -> Color {
    let amount = amount.clamp(0.0, 1.0);
    Color::from_rgba(
        color.red() + (1.0 - color.red()) * amount,
        color.green() + (1.0 - color.green()) * amount,
        color.blue() + (1.0 - color.blue()) * amount,
        color.alpha(),
    )
    .unwrap_or(color)
}

pub fn darken_color(color: Color, amount: f32) -> Color {
    let factor = 1.0 - amount.clamp(0.0, 1.0);
    Color::from_rgba(
        color.red() * factor,
        color.green() * factor,
        color.blue() * factor,
        color.alpha(),
    )
    .unwrap_or(color)
}

pub fn draw_icon_placeholder(frame: &mut OverlayFrame, x: f32, y: f32, w: f32, h: f32, radius: f32, bar_color: Color) {
    frame.fill_rounded_rect(x, y, w, h, radius, darken_color(bar_color, 0.5));
    frame.fill_diamond(
        x + w / 2.0,
        y + h / 2.0,
        w.min(h) * 0.22,
        lighten_color(bar_color, 0.35),
    );
}

/// How dark, and how opaque, a tinted track is relative to its bar's fill
const TRACK_DARKEN: f32 = 0.45;
const TRACK_ALPHA: f32 = 1.0;

/// Shallower for a split bar's secondary segment: a gentle step at the boss/adds seam, not a hard shadow
const SEAM_DARKEN: f32 = 0.25;

const NOTE_SCALE: f32 = 0.7;

#[derive(Debug, Clone)]
pub struct ProgressBar {
    pub label: String,
    pub progress: f32,
    pub fill_color: Color,
    pub bg_color: Color,
    pub text_color: Color,
    pub center_text: Option<String>,
    pub right_text: Option<String>,
    pub right_text_color: Option<Color>,
    /// Source and target: on a second line, or after the label in a bar too low for two
    pub sub_label: Option<String>,
    /// Smaller text at the right end, after the right text
    pub right_note: Option<(String, Color)>,
    /// Primary share (0.0-1.0) of the fill for boss/add bars; the rest is secondary
    pub split_progress: Option<f32>,
    pub split_color: Option<Color>,
    pub label_offset: f32,
    pub bold_text: bool,
    pub gradient: bool,
    /// Outlined zone from the left edge: (share of the bar, share of one GCD cell, outline color)
    pub window: Option<(f32, f32, Color)>,
    /// An X in this color where the right text goes (a timer's time left)
    pub cross: Option<Color>,
    /// The label is a player name: what the streaming mirror shows in its place
    pub name_alias: Option<NameAlias>,
    /// Bytes of the label before the name (a rank like "1. "), which stay visible
    pub name_prefix_len: usize,
}

impl ProgressBar {
    pub fn new(label: impl Into<String>, progress: f32) -> Self {
        Self {
            label: label.into(),
            progress: progress.clamp(0.0, 1.0),
            fill_color: colors::dps_bar_fill(),
            bg_color: colors::dps_bar_bg(),
            text_color: colors::white(),
            center_text: None,
            right_text: None,
            right_text_color: None,
            sub_label: None,
            right_note: None,
            split_progress: None,
            split_color: None,
            label_offset: 0.0,
            bold_text: false,
            gradient: false,
            window: None,
            cross: None,
            name_alias: None,
            name_prefix_len: 0,
        }
    }

    pub fn for_list(frame: &OverlayFrame, label: impl Into<String>, progress: f32, color: Color) -> Self {
        Self::new(label, progress)
            .with_fill_color(color)
            .with_text_color(frame.text_color())
            .with_bold_text()
            .with_gradient(true)
    }

    pub(crate) fn with_gradient(mut self, gradient: bool) -> Self {
        self.gradient = gradient;
        self
    }

    pub fn with_name_alias(mut self, alias: NameAlias) -> Self {
        self.name_alias = Some(alias);
        self
    }

    pub fn with_name_prefix_len(mut self, len: usize) -> Self {
        self.name_prefix_len = len;
        self
    }

    pub(crate) fn with_label_offset(mut self, offset: f32) -> Self {
        self.label_offset = offset;
        self
    }

    pub(crate) fn with_bold_text(mut self) -> Self {
        self.bold_text = true;
        self
    }

    pub(crate) fn with_fill_color(mut self, color: Color) -> Self {
        self.fill_color = color;
        self
    }

    pub(crate) fn with_text_color(mut self, color: Color) -> Self {
        self.text_color = color;
        self
    }

    pub(crate) fn with_window(mut self, fraction: f32, cell_fraction: f32, color: Color) -> Self {
        self.window = Some((fraction.clamp(0.0, 1.0), cell_fraction.max(0.0), color));
        self
    }

    pub(crate) fn with_cross(mut self, color: Color) -> Self {
        self.cross = Some(color);
        self
    }

    pub fn with_right_text(mut self, text: impl Into<String>) -> Self {
        self.right_text = Some(text.into());
        self
    }

    pub(crate) fn with_right_text_color(mut self, color: Color) -> Self {
        self.right_text_color = Some(color);
        self
    }

    /// Takes the label's place when there is none
    pub(crate) fn with_sub_label(mut self, text: Option<String>) -> Self {
        if self.label.is_empty() {
            self.label = text.unwrap_or_default();
        } else {
            self.sub_label = text;
        }
        self
    }

    pub(crate) fn with_right_note(mut self, text: String, color: Color) -> Self {
        self.right_note = Some((text, color));
        self
    }

    pub fn with_split(mut self, primary_fraction: f32) -> Self {
        self.split_progress = Some(primary_fraction.clamp(0.0, 1.0));
        self
    }

    fn is_three_column(&self) -> bool {
        self.center_text.is_some() && self.right_text.is_some()
    }

    fn draw_fill(&self, frame: &mut OverlayFrame, x: f32, y: f32, w: f32, h: f32, radius: f32, color: Color) {
        let darken = frame.style().bar_gradient.clamp(0.0, MAX_BAR_GRADIENT);
        self.draw_fill_span(frame, x, y, w, h, radius, color, x, x + w, darken);
    }

    /// Gradient spans `[grad_x0, grad_x1]`, not the rect, with the leading edge darkened by `darken`
    fn draw_fill_span(
        &self,
        frame: &mut OverlayFrame,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        color: Color,
        grad_x0: f32,
        grad_x1: f32,
        darken: f32,
    ) {
        if self.gradient && frame.style().bar_gradient > 0.0 {
            frame.fill_rounded_rect_gradient(
                x,
                y,
                w,
                h,
                radius,
                (grad_x0, y),
                (grad_x1, y),
                darken_color(color, darken),
                color,
            );
        } else {
            frame.fill_rounded_rect(x, y, w, h, radius, color);
        }
    }

    pub fn render(
        &self,
        frame: &mut OverlayFrame,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        font_size: f32,
        radius: f32,
    ) {
        let outline = frame.bar_outline();
        self.draw(frame, (x, y, width, height), font_size, radius, outline);
    }

    /// For a row that outlines the bar together with something beside it
    pub(crate) fn render_unoutlined(
        &self,
        frame: &mut OverlayFrame,
        (x, y, width, height): (f32, f32, f32, f32),
        font_size: f32,
        radius: f32,
    ) {
        self.draw(frame, (x, y, width, height), font_size, radius, None);
    }

    fn draw(
        &self,
        frame: &mut OverlayFrame,
        (x, y, width, height): (f32, f32, f32, f32),
        font_size: f32,
        radius: f32,
        outline: Option<(f32, Color)>,
    ) {
        // A style-wide bar color replaces this bar's own fill and split colors
        let style_fill = frame.bar_color();
        let fill_color = style_fill.unwrap_or(self.fill_color);

        let track = frame.style().bar_track;
        let track_tint = track == BarTrack::Tinted;
        match track {
            BarTrack::None => {}
            BarTrack::Dark => frame.fill_rounded_rect(x, y, width, height, radius, self.bg_color),
            BarTrack::Tinted => {
                let mut tinted = darken_color(fill_color, TRACK_DARKEN);
                tinted.set_alpha(TRACK_ALPHA);
                frame.fill_rounded_rect(x, y, width, height, radius, tinted);
            }
        }

        let fill_width = width * self.progress;
        if fill_width > 0.0 {
            // Tinted tracks (StarParse look) draw one solid fill, no split
            if let Some(primary_fraction) = self.split_progress.filter(|_| !track_tint) {
                let secondary_color = self
                    .split_color
                    .filter(|_| style_fill.is_none())
                    .unwrap_or_else(|| lighten_color(fill_color, 0.4));
                let primary_width = fill_width * primary_fraction;

                // Secondary spans the full width (outer corners stay rounded); its gradient only the visible
                // segment, so it shows its own fade
                self.draw_fill_span(
                    frame,
                    x,
                    y,
                    fill_width,
                    height,
                    radius,
                    secondary_color,
                    x + primary_width,
                    x + fill_width,
                    SEAM_DARKEN,
                );

                if primary_width > 0.0 {
                    self.draw_fill(frame, x, y, primary_width, height, radius, fill_color);
                }
            } else {
                self.draw_fill(frame, x, y, fill_width, height, radius, fill_color);
            }
        }

        let shine = frame.style().bar_shine.clamp(0.0, 1.0);
        if shine > 0.0 && fill_width > 0.0 {
            let top = Color::from_rgba(1.0, 1.0, 1.0, shine * 0.5).unwrap_or(fill_color);
            let clear = Color::from_rgba(1.0, 1.0, 1.0, 0.0).unwrap_or(fill_color);
            frame.fill_rounded_rect_gradient(
                x,
                y,
                fill_width,
                height,
                radius,
                (x, y),
                (x, y + height * 0.6),
                top,
                clear,
            );
        }

        if let Some((outline, color)) = outline {
            let inset = outline / 2.0;
            frame.stroke_rounded_rect(
                x + inset,
                y + inset,
                width - outline,
                height - outline,
                (radius - inset).max(0.0),
                outline,
                color,
            );
        }

        let scale = frame.scale_factor();
        if let Some((fraction, cell_fraction, mut color)) = self.window
            && fraction > 0.0
        {
            // outline only: the fill and text underneath stay untouched
            color.set_alpha(WINDOW_ALPHA);
            let zone = width * fraction;
            let line = scale;
            frame.fill_rect(x, y, zone, line, color);
            frame.fill_rect(x, y + height - line, zone, line, color);
            frame.fill_rect(x, y, line, height, color);
            frame.fill_rect(x + zone - line, y, line, height, color);
            for offset in gcd_dividers(zone, width * cell_fraction) {
                frame.fill_rect(x + zone - offset - line / 2.0, y, line, height, color);
            }
        }
        let text_padding = 4.0 * scale;
        if let Some(color) = self.cross {
            let half = height * 0.28;
            draw_cross(
                frame,
                x + width - text_padding - half,
                y + height / 2.0,
                half,
                scale,
                color,
            );
        }
        self.draw_texts(frame, (x, y, width, height), font_size);
    }

    fn draw_two_labels(
        &self,
        frame: &mut OverlayFrame,
        sub_label: &str,
        (x, y, width, height): (f32, f32, f32, f32),
        font_size: f32,
    ) {
        /// Of the bar's height
        const STACKED_SIZE: f32 = 0.47;
        const SUB_SCALE: f32 = 0.7;
        let is_stacked = height * STACKED_SIZE * SUB_SCALE >= MIN_STACKED_SIZE - 0.5;
        let font_size = if is_stacked {
            font_size.min(height * STACKED_SIZE)
        } else {
            font_size
        };
        let sub_font_size = (font_size * SUB_SCALE).max(MIN_STACKED_SIZE).min(font_size);
        let (middle, sub_middle) = if is_stacked { (0.32, 0.74) } else { (0.5, 0.5) };

        let label_width = TextLine::on_bar(&self.label, font_size, self.text_color)
            .with_max_width(width)
            .draw_middle(frame, x, y + height * middle);
        let offset = if is_stacked {
            0.0
        } else {
            label_width + sub_font_size * INLINE_GAP
        };
        // Not worth a letter and "…"
        if width - offset > sub_font_size * 2.0 {
            let color = darken_color(self.text_color, 0.18);
            TextLine::on_bar(sub_label, sub_font_size, color)
                .with_max_width(width - offset)
                .draw_middle(frame, x + offset, y + height * sub_middle);
        }
    }

    pub(super) fn draw_texts(
        &self,
        frame: &mut OverlayFrame,
        (x, y, width, height): (f32, f32, f32, f32),
        font_size: f32,
    ) {
        let middle = y + height / 2.0;
        let scale = frame.scale_factor();
        let text_padding = 4.0 * scale;
        let is_three_col = self.is_three_column();
        let bold = self.bold_text;

        let mut width = width;
        if let Some((note, color)) = &self.right_note {
            let note_width = TextLine::on_bar(note, font_size * NOTE_SCALE, *color)
                .with_align(Align::Right)
                .draw_middle(frame, x + width - text_padding * 2.0, middle);
            width -= note_width + text_padding * 2.0;
        }

        let effective_font_size = if is_three_col { font_size * 0.85 } else { font_size };

        // 3-column: name ~45%, center ~27%, right ~28%; center only: name ~55%
        let (name_width, right_start) = if is_three_col {
            let name_w = width * 0.42;
            let center_w = width * 0.29;
            // Text wider than its column pushes the columns to its left over
            // instead of drawing on top of them
            let mut measure = |text: &Option<String>| {
                let text = text.as_deref().unwrap_or_default();
                frame.measure_text_styled(text, effective_font_size, bold, false).0
            };
            let right_start = (x + name_w + center_w).min(x + width - measure(&self.right_text) - text_padding * 3.0);
            let name_w = name_w
                .min(right_start - x - measure(&self.center_text) - text_padding)
                .max(0.0);
            (name_w, right_start)
        } else if let Some(ref right) = self.right_text {
            let (right_width, _) = frame.measure_text_styled(right, effective_font_size, bold, false);
            let right_reserved = right_width + text_padding * 3.0;
            let name_w = width - right_reserved;
            (name_w, x + name_w)
        } else if self.center_text.is_some() {
            let name_w = width * 0.55;
            (name_w, x + name_w)
        } else {
            (width - text_padding * 2.0, x)
        };

        let label_start = x + text_padding + self.label_offset;
        let available_for_label = name_width - text_padding * 2.0 - self.label_offset;
        let display_label =
            frame.truncate_to_width(&self.label, available_for_label.max(0.0), effective_font_size, bold);
        // For the streaming mirror: draw the alias where the name goes, keep that
        // patch of pixels, then put the bar back and draw the real name
        if let Some(alias) = self.name_alias
            && name_cover::is_recording()
        {
            let mut measure = |text: &str| frame.measure_text_styled(text, effective_font_size, bold, false).0;
            let prefix_width = display_label.get(..self.name_prefix_len).map_or(0.0, &mut measure);
            let name_width = measure(&display_label) - prefix_width;
            let alias_label = frame.truncate_to_width(
                &alias.label(),
                (available_for_label - prefix_width).max(0.0),
                effective_font_size,
                bold,
            );
            let alias_width = frame
                .measure_text_styled(&alias_label, effective_font_size, bold, false)
                .0;
            let name_start = label_start + prefix_width;
            // The prefix ends in a space, so the bleed never reaches its glyphs
            let bleed = if prefix_width > 0.0 { 1.0 } else { 3.0 } * scale;
            let region = (
                name_start - bleed,
                y,
                name_width.max(alias_width) + bleed + 3.0 * scale,
                height,
            );
            if let Some((rect, bar_pixels)) = frame.window_mut().copy_region(region.0, region.1, region.2, region.3) {
                TextLine::on_bar(&alias_label, effective_font_size, self.text_color)
                    .with_bold(bold)
                    .draw_middle(frame, name_start, middle);
                if let Some((_, pixels)) = frame.window_mut().copy_region(region.0, region.1, region.2, region.3) {
                    frame.cover_name(NameCover {
                        rect,
                        pixels,
                        is_self: alias.is_self,
                    });
                }
                frame.window_mut().write_region(rect, &bar_pixels);
            }
        }
        if let Some(sub_label) = &self.sub_label {
            let place = (label_start, y, available_for_label, height);
            self.draw_two_labels(frame, sub_label, place, effective_font_size);
        } else {
            TextLine::on_bar(&display_label, effective_font_size, self.text_color)
                .with_bold(bold)
                .draw_middle(frame, label_start, middle);
        }

        if let Some(right) = &self.right_text {
            let color = self.right_text_color.unwrap_or(self.text_color);
            TextLine::on_bar(right, effective_font_size, color)
                .with_bold(bold)
                .with_align(Align::Right)
                .draw_middle(frame, x + width - text_padding * 2.0, middle);
        }

        if let Some(center) = &self.center_text {
            let column_end = if is_three_col { right_start } else { x + width };
            TextLine::on_bar(center, effective_font_size, self.text_color)
                .with_bold(bold)
                .with_align(Align::Right)
                .draw_middle(frame, column_end - text_padding, middle);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::gcd_dividers;

    #[test]
    fn one_divider_per_inner_gcd() {
        // a 3-GCD zone of 30px with 10px cells: dividers 10 and 20px left of the zero
        assert_eq!(gcd_dividers(30.0, 10.0).collect::<Vec<_>>(), vec![10.0, 20.0]);
        assert_eq!(gcd_dividers(10.0, 10.0).count(), 0, "a 1-GCD zone has no inner divider");
        // clamped to the bar's start: only whole cells from the zero get a divider
        assert_eq!(gcd_dividers(25.0, 10.0).collect::<Vec<_>>(), vec![10.0, 20.0]);
    }
}
