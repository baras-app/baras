//! Boss Priority Overlay
//!
//! The boss's AI as it really runs: when its current cast ends, it takes the highest-priority ability
//! that is ready. Top: a bar filling toward that next major cast, the next ability inside it (a
//! random pick lists every candidate), the countdown on its right. Below: one row per ability in fixed priority order, each filling
//! to the moment its cooldown ends; equal priorities share an outline, the next pick has a gold border.
//! Everything comes from casts already made, so it changes only when the boss casts.

mod data;
mod samples;

use baras_types::BossPriorityOverlayConfig;
use tiny_skia::Color;

use data::PICK_EPS;
pub use data::{BossPriorityAbility, BossPriorityData, BossPriorityRow};
use samples::sample;

use super::{Overlay, OverlayConfigUpdate, OverlayData};
use crate::frame::OverlayFrame;
use crate::platform::{OverlayConfig, PlatformError};
use crate::utils::{color_from_rgba, scaled_icon};
use crate::widgets::{ProgressBar, colors, stacked_height};

// ─────────────────────────────────────────────────────────────────────────────
// Layout
// ─────────────────────────────────────────────────────────────────────────────

const BASE_CAST_HEIGHT: f32 = 22.0;
const BASE_CAST_GAP: f32 = 6.0;
const BASE_ROW_HEIGHT: f32 = 18.0;
const BASE_ROW_GAP: f32 = 3.0;
const BASE_FONT_SIZE: f32 = 11.0;
const BASE_GROUP_INSET: f32 = 5.0;
const BASE_GROUP_PAD: f32 = 3.0;
const ROW_FILL: [u8; 4] = [90, 180, 140, 255];
const COOLING_DOWN_ALPHA: u8 = 110;
/// A canceled cast is marked on the countdown bar this long
const CANCEL_SHOW_SECS: f32 = 3.0;
const CANCEL_COLOR: [u8; 4] = [235, 80, 80, 255];

// ─────────────────────────────────────────────────────────────────────────────
// Overlay
// ─────────────────────────────────────────────────────────────────────────────

/// Sizes at the current scale
struct Layout {
    scale: f32,
    padding: f32,
    width: f32,
    cast_height: f32,
    cast_gap: f32,
    row_height: f32,
    row_gap: f32,
    group_inset: f32,
    group_padding: f32,
    font_size: f32,
    radius: f32,
}

impl Layout {
    fn new(frame: &OverlayFrame, config: &BossPriorityOverlayConfig) -> Self {
        let padding = frame.edge_margin();
        Self {
            scale: frame.scale_factor(),
            padding,
            width: frame.width() as f32 - padding * 2.0,
            cast_height: frame.scaled(BASE_CAST_HEIGHT),
            cast_gap: frame.scaled(BASE_CAST_GAP),
            row_height: frame.scaled(BASE_ROW_HEIGHT),
            row_gap: frame.scaled(BASE_ROW_GAP),
            group_inset: frame.scaled(BASE_GROUP_INSET),
            group_padding: frame.scaled(BASE_GROUP_PAD),
            font_size: frame.scaled(BASE_FONT_SIZE * config.font_scale.clamp(0.3, 3.0)),
            radius: frame.element_radius() * frame.scale_factor(),
        }
    }

    /// A group of several rows has room for its outline
    fn group_height(&self, rows: usize) -> f32 {
        let padding = if rows > 1 { self.group_padding * 2.0 } else { 0.0 };
        stacked_height(rows, self.row_height, self.row_gap) + padding
    }

    fn list_height(&self, rows: &[BossPriorityRow]) -> f32 {
        let gaps = groups(rows).count().saturating_sub(1) as f32 * self.row_gap;
        groups(rows).map(|group| self.group_height(group.len())).sum::<f32>() + gaps
    }
}

pub struct BossPriorityOverlay {
    frame: OverlayFrame,
    config: BossPriorityOverlayConfig,
    data: BossPriorityData,
}

impl BossPriorityOverlay {
    pub fn new(window_config: OverlayConfig, config: BossPriorityOverlayConfig) -> Result<Self, PlatformError> {
        let mut frame = OverlayFrame::new(window_config)?;
        frame.set_label("Boss Priority");
        Ok(Self {
            frame,
            config,
            data: BossPriorityData::default(),
        })
    }

    pub fn set_config(&mut self, config: BossPriorityOverlayConfig) {
        self.config = config;
    }

    pub fn set_data(&mut self, data: BossPriorityData) {
        self.data = data;
    }

    pub fn render(&mut self) {
        let sample = (self.data.rows.is_empty() && self.frame.is_in_move_mode()).then(sample);
        let Self { frame, config, data } = self;
        let data = sample.as_ref().unwrap_or(data);

        // No boss, boss dead, or hidden during downtime
        let downtime = data.next_in.is_none();
        if data.rows.is_empty() || (downtime && config.hide_in_downtime) {
            frame.begin_frame();
            frame.end_frame();
            return;
        }

        let layout = Layout::new(frame, config);
        let mut height = layout.cast_height;
        if config.show_list {
            height += layout.cast_gap + layout.list_height(&data.rows);
        }
        frame.begin_content(config.dynamic_background, 0.0, height + layout.padding * 2.0);

        let next = data.next_rows();
        let mut y_cursor = layout.padding;
        draw_countdown(frame, config, &layout, data, &next, y_cursor);

        if config.show_list {
            y_cursor += layout.cast_height + layout.cast_gap;
            for group in groups(&data.rows) {
                draw_group(frame, config, &layout, group, &next, y_cursor);
                y_cursor += layout.group_height(group.len()) + layout.row_gap;
            }
        }
        frame.end_frame();
    }
}

/// Runs of equal priority
fn groups(rows: &[BossPriorityRow]) -> impl Iterator<Item = &[BossPriorityRow]> {
    rows.chunk_by(|a, b| a.prio == b.prio)
}

// ─────────────────────────────────────────────────────────────────────────────
// Drawing
// ─────────────────────────────────────────────────────────────────────────────

/// Bar filling toward the next major cast: the next ability inside it on the
/// left (a random pick: icon and initials each), the countdown on the right
fn draw_countdown(
    frame: &mut OverlayFrame,
    config: &BossPriorityOverlayConfig,
    layout: &Layout,
    data: &BossPriorityData,
    next: &[&BossPriorityRow],
    y: f32,
) {
    let &Layout {
        scale,
        padding,
        width,
        cast_height,
        font_size,
        radius,
        ..
    } = layout;
    let text_color = frame.text_color();
    let cancel_color = color_from_rgba(CANCEL_COLOR);
    let canceled = data.canceled_ago.is_some_and(|ago| ago < CANCEL_SHOW_SECS);

    let progress = data.progress();
    ProgressBar::new("", if config.drain { 1.0 - progress } else { progress })
        .with_fill_color(color_from_rgba(config.countdown_color))
        .with_gradient(config.bar_gradient)
        .render(frame, padding, y, width, cast_height, font_size, radius);
    let outline = if canceled {
        cancel_color
    } else {
        color_from_rgba(config.highlight_color)
    };
    frame.stroke_rounded_rect(padding, y, width, cast_height, radius, 1.5 * scale, outline);

    let middle = y + cast_height / 2.0;
    let icon_y = middle - layout.row_height / 2.0;
    let mut x_cursor = padding + 4.0 * scale;
    for (i, row) in next.iter().enumerate() {
        if i > 0 {
            draw_text(frame, "/", x_cursor, middle, font_size, text_color);
            x_cursor += frame.measure_icon_text("/ ", font_size);
        }
        x_cursor = draw_icon(frame, &row.ability, x_cursor, icon_y, layout);
        let name = if next.len() > 1 {
            initials(&row.ability.name)
        } else {
            row.ability.name.clone()
        };
        draw_text(frame, &name, x_cursor, middle, font_size, text_color);
        x_cursor += frame.measure_icon_text(&name, font_size) + 4.0 * scale;
    }

    let time = match data.next_in {
        Some(secs) if secs > PICK_EPS => format!("{secs:.1}"),
        Some(_) => "Due".to_string(),
        None => String::new(),
    };
    let time_x = padding + width - frame.measure_icon_text(&time, font_size) - 4.0 * scale;
    draw_text(frame, &time, time_x, middle, font_size, text_color);
    // The countdown restarted because the boss's cast was canceled: say so beside it
    if canceled {
        let canceled_x = time_x - frame.measure_icon_text("Canceled ", font_size);
        draw_text(frame, "Canceled", canceled_x, middle, font_size, cancel_color);
    }
}

/// Rows of equal priority, inside a shared outline when there are several
fn draw_group(
    frame: &mut OverlayFrame,
    config: &BossPriorityOverlayConfig,
    layout: &Layout,
    rows: &[BossPriorityRow],
    next: &[&BossPriorityRow],
    y: f32,
) {
    let (mut x, mut width, mut y_cursor) = (layout.padding, layout.width, y);
    if rows.len() > 1 {
        x += layout.group_inset;
        width -= layout.group_inset * 2.0;
        y_cursor += layout.group_padding;
    }
    for row in rows {
        let is_next = next.iter().any(|n| std::ptr::eq(*n, row));
        draw_row(frame, config, layout, row, is_next, (x, y_cursor, width));
        y_cursor += layout.row_height + layout.row_gap;
    }
    if rows.len() > 1 && config.show_border {
        frame.stroke_rounded_rect(
            layout.padding,
            y,
            layout.width,
            layout.group_height(rows.len()),
            layout.radius,
            layout.scale,
            color_from_rgba(config.border_color),
        );
    }
}

/// One ability, filling to the moment its cooldown ends; outlined when it is the next pick
fn draw_row(
    frame: &mut OverlayFrame,
    config: &BossPriorityOverlayConfig,
    layout: &Layout,
    row: &BossPriorityRow,
    is_next: bool,
    (x, y, width): (f32, f32, f32),
) {
    let &Layout {
        scale,
        row_height,
        font_size,
        radius,
        ..
    } = layout;
    let (progress, text_color, status) = match row.ready_in {
        None => (0.0, colors::label_dim(), String::new()),
        Some(secs) => {
            let progress = if row.cooldown_secs > 0.0 {
                1.0 - (secs / row.cooldown_secs).clamp(0.0, 1.0)
            } else {
                1.0
            };
            let status = if secs <= 0.0 {
                "Ready".to_string()
            } else {
                (secs.ceil() as i32).to_string()
            };
            (progress, frame.text_color(), status)
        }
    };
    let mut fill_color = row.ability.color.unwrap_or(ROW_FILL);
    if row.ready_in.is_none_or(|secs| secs > 0.0) {
        fill_color[3] = COOLING_DOWN_ALPHA;
    }
    ProgressBar::new("", progress)
        .with_fill_color(color_from_rgba(fill_color))
        .with_gradient(config.bar_gradient)
        .render(frame, x, y, width, row_height, font_size, radius);
    if is_next {
        let highlight = color_from_rgba(config.highlight_color);
        frame.stroke_rounded_rect(x, y, width, row_height, radius, 2.0 * scale, highlight);
    }

    let middle = y + row_height / 2.0;
    let name_x = draw_icon(frame, &row.ability, x, y, layout) + 2.0 * scale;
    draw_text(frame, &row.ability.name, name_x, middle, font_size, text_color);
    let status_x = x + width - frame.measure_icon_text(&status, font_size) - 4.0 * scale;
    draw_text(frame, &status, status_x, middle, font_size, text_color);
}

/// Draws the ability's icon inside a row at (x, y), returning the x after it
fn draw_icon(frame: &mut OverlayFrame, ability: &BossPriorityAbility, x: f32, y: f32, layout: &Layout) -> f32 {
    let inset = 2.0 * layout.scale;
    let px = (layout.row_height - inset * 2.0).round().max(1.0) as u32;
    let Some(icon) = scaled_icon(ability.icon_ability_id, px, ability.icon.as_ref(), false) else {
        return x + inset;
    };
    let size = px as f32;
    frame.draw_image(&icon, px, px, x + inset, y + inset, size, size);
    x + size + inset * 2.0
}

/// Bold text vertically centered on `middle`
fn draw_text(frame: &mut OverlayFrame, text: &str, x: f32, middle: f32, font_size: f32, color: Color) {
    frame.draw_text_with_glow(text, x, middle + font_size / 3.0, font_size, color, true, false);
}

/// "Acidic Rocketry" → "AR"
fn initials(name: &str) -> String {
    name.split_whitespace().filter_map(|w| w.chars().next()).collect()
}

impl Overlay for BossPriorityOverlay {
    fn update_data(&mut self, data: OverlayData) -> bool {
        // its countdowns run, so every update redraws
        let OverlayData::BossPriority(data) = data else {
            return false;
        };
        self.data = data;
        true
    }

    fn update_config(&mut self, config: OverlayConfigUpdate) {
        if let OverlayConfigUpdate::BossPriority(config) = config {
            self.set_config(config);
        }
    }

    fn render(&mut self) {
        BossPriorityOverlay::render(self);
    }

    fn frame(&self) -> &OverlayFrame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut OverlayFrame {
        &mut self.frame
    }
}
