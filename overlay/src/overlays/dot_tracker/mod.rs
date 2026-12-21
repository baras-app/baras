//! DOT Tracker Overlay
//!
//! Displays DOTs on enemy targets as rows of icons per target.
//! Each row shows the target name followed by DOT icons with countdowns.
//! Supports tracking multiple targets (6-8).

mod data;
mod samples;

use baras_types::{DOT_ICON_SIZE, DotTrackerConfig};

pub use data::{DotEntry, DotTarget, DotTrackerData};
use samples::sample_targets;

use super::samples::rows_that_fit;
use super::{Overlay, OverlayConfigUpdate, OverlayData};
use crate::frame::OverlayFrame;
use crate::platform::{OverlayConfig, PlatformError};
use crate::utils::{color_from_rgba, visible_time};
use crate::widgets::{
    IconBarRow, IconBorder, IconText, IconTile, ListLayout, ProgressBar, TextLine, TextLook, colors, stacked_height,
    tile_icon, wrap_words,
};

const TITLE: &str = "DOT Tracker";
const SPACING: f32 = 4.0;
const ICON_SPACING: f32 = 2.0;
const BASE_FONT_SIZE: f32 = 10.0;
const BASE_NAME_WIDTH: f32 = 100.0;
/// Bar mode font size (sized for the 20px default icon / 24px bar)
const BASE_BAR_FONT_SIZE: f32 = 17.0;

/// DOT tracker overlay - rows of targets with DOT icons
pub struct DotTrackerOverlay {
    frame: OverlayFrame,
    config: DotTrackerConfig,
    data: DotTrackerData,
    /// Last rendered state for dirty checking: Vec of (target_id, Vec of (effect_id, remaining_bits))
    last_rendered: Vec<(i64, Vec<(u64, u32)>)>,
    european_number_format: bool,
}

impl DotTrackerOverlay {
    /// Create a new DOT tracker overlay
    pub fn new(window_config: OverlayConfig, config: DotTrackerConfig) -> Result<Self, PlatformError> {
        let mut frame = OverlayFrame::new(window_config)?;
        frame.set_label(TITLE);

        Ok(Self {
            frame,
            config,
            data: DotTrackerData::default(),
            last_rendered: Vec::new(),
            european_number_format: false,
        })
    }

    /// Update the config
    pub(crate) fn set_config(&mut self, config: DotTrackerConfig) {
        self.config = config;
        // Force re-render — a layout/config change invalidates the dirty-check state
        self.last_rendered.clear();
    }

    /// Update the data
    pub fn set_data(&mut self, data: DotTrackerData) {
        self.data = data;
    }

    /// Render the overlay; in move mode samples fill the window
    pub fn render(&mut self) {
        let in_move_mode = self.frame.is_in_move_mode();
        if in_move_mode {
            // Always repaint
            self.last_rendered.clear();
        }
        let live = std::mem::take(&mut self.data.targets);
        if in_move_mode {
            self.render_layout(&self.sample_targets());
        } else {
            self.render_layout(&live);
        }
        self.data.targets = live;
        if in_move_mode {
            // So the first locked render repaints too
            self.last_rendered.clear();
        }
    }

    fn font_size(&self) -> f32 {
        let base = if self.config.layout_bar {
            BASE_BAR_FONT_SIZE
        } else {
            BASE_FONT_SIZE
        };
        self.frame.font_size(base)
    }

    /// Target name above its bars
    fn name_font_size(&self) -> f32 {
        self.font_size() * 0.85
    }

    /// Width of the target names left of the icons
    fn name_width(&self) -> f32 {
        self.frame.font_size(BASE_NAME_WIDTH)
    }

    fn icon_size(&self) -> f32 {
        self.frame.scaled(DOT_ICON_SIZE)
    }

    fn bar_height(&self) -> f32 {
        IconBarRow::height_around(self.icon_size(), self.frame.scale_factor())
    }

    /// Height of a target with `dots` DOTs: one row of icons, or its name and a bar per DOT
    fn target_height(&self, dots: usize) -> f32 {
        if self.config.layout_bar {
            self.name_font_size() + SPACING + stacked_height(dots, self.bar_height(), SPACING)
        } else {
            self.icon_size()
        }
    }

    fn target_spacing(&self) -> f32 {
        if self.config.layout_bar { SPACING * 2.0 } else { SPACING }
    }

    fn layout(&self) -> ListLayout<'static> {
        ListLayout {
            title: self.config.show_header.then_some(TITLE),
            title_font_size: self.font_size() * 1.4,
            title_spacing: SPACING,
            title_row: None,
            stack_from_bottom: self.config.stack_from_bottom,
            keep_last_row: false,
            dynamic_background: self.config.dynamic_background,
        }
    }

    /// Sample targets that fill the window at the current scale
    fn sample_targets(&self) -> Vec<DotTarget> {
        const BAR_DOTS: usize = 2;
        let dots = if self.config.layout_bar {
            BAR_DOTS
        } else {
            let icons_width = self.frame.content_width() - self.name_width();
            rows_that_fit(icons_width, self.icon_size(), ICON_SPACING, usize::MAX)
        };
        let targets = rows_that_fit(
            self.layout().available_height(&self.frame),
            self.target_height(dots),
            self.target_spacing(),
            usize::MAX,
        );
        sample_targets(targets, dots)
    }

    /// Targets with dots, in order, as many as the window holds (one at least)
    fn fitting<'a>(&self, targets: &'a [DotTarget]) -> Vec<&'a DotTarget> {
        let available = self.layout().available_height(&self.frame);
        let spacing = self.target_spacing();
        let mut used: Option<f32> = None;
        targets
            .iter()
            .filter(|t| !t.dots.is_empty())
            .take_while(|t| {
                let height = self.target_height(t.dots.len());
                let next = used.map_or(height, |used| used + spacing + height);
                let fits = used.is_none() || next <= available;
                if fits {
                    used = Some(next);
                }
                fits
            })
            .collect()
    }

    fn render_layout(&mut self, targets: &[DotTarget]) {
        // Skip render if nothing visible changed (but always render at least once)
        let visible = self.fitting(targets);
        let moving_pixels = if self.config.layout_bar {
            self.frame.content_width()
        } else {
            self.icon_size()
        };
        let state: Vec<(i64, Vec<(u64, u32)>)> = visible
            .iter()
            .map(|t| {
                let time = |d: &DotEntry| visible_time(d.remaining_secs, d.total_secs, moving_pixels);
                let dots = t.dots.iter().map(|d| (d.effect_id, time(d)));
                (t.entity_id, dots.collect())
            })
            .collect();
        if state == self.last_rendered && !state.is_empty() {
            return;
        }

        let spacing = self.target_spacing();
        let heights: f32 = state.iter().map(|(_, dots)| self.target_height(dots.len())).sum();
        let rows_height = heights + state.len().saturating_sub(1) as f32 * spacing;
        self.last_rendered = state;

        let mut y_cursor = self.layout().begin(&mut self.frame, rows_height);
        for target in visible {
            if self.config.layout_bar {
                self.draw_bars(target, y_cursor);
            } else {
                self.draw_icons(target, y_cursor);
            }
            y_cursor += self.target_height(target.dots.len()) + spacing;
        }
        self.frame.end_frame();
    }

    /// Target name with its DOT icons beside it
    fn draw_icons(&mut self, target: &DotTarget, y: f32) {
        let padding = self.frame.edge_margin();
        let font_size = self.font_size();
        let icon_size = self.icon_size();
        self.draw_wrapped_name(&target.name, padding, y + icon_size / 2.0, font_size);

        // Right-aligned icons never start before the end of the name column,
        // so wide runs degrade to left-aligned
        let mut x_cursor = padding + self.name_width();
        if self.config.right_align_icons {
            let icons_width = stacked_height(target.dots.len(), icon_size, ICON_SPACING);
            x_cursor = x_cursor.max(self.frame.width() as f32 - padding - icons_width);
        }
        for dot in &target.dots {
            let time = dot.format_time(self.european_number_format);
            let tile = IconTile {
                icon: tile_icon(dot.icon_ability_id, &dot.icon, dot.show_icon),
                gray: false,
                color: color_from_rgba(dot.color),
                // The time elapsed
                dimmed: 1.0 - dot.progress(),
                border: IconBorder::Auto,
                center: self.config.show_countdown.then(|| IconText {
                    text: &time,
                    font_size,
                    color: colors::countdown(dot.remaining_secs),
                }),
                badges: &[],
            };
            tile.render(&mut self.frame, x_cursor, y, icon_size);
            x_cursor += icon_size + ICON_SPACING;
        }
    }

    /// Up to two lines, centered around `middle`
    fn draw_wrapped_name(&mut self, name: &str, x: f32, middle: f32, font_size: f32) {
        const MAX_LINES: usize = 2;
        let text_color = self.frame.text_color();
        let line_height = font_size + 2.0;
        let max_width = self.name_width() - SPACING;
        let mut lines = wrap_words(&mut self.frame, name, font_size, max_width);
        if lines.len() > MAX_LINES {
            // Cut with "…" when drawn
            let rest = lines.split_off(MAX_LINES - 1);
            lines.push(rest.join(" "));
        }

        let mut y_cursor = middle - lines.len() as f32 * line_height / 2.0 + font_size;
        for line in &lines {
            TextLine::new(line, font_size, text_color, TextLook::Heavy)
                .with_max_width(max_width)
                .draw(&mut self.frame, x, y_cursor);
            y_cursor += line_height;
        }
    }

    /// Target name with a bar per DOT below it
    fn draw_bars(&mut self, target: &DotTarget, y: f32) {
        let padding = self.frame.edge_margin();
        let bar_height = self.bar_height();
        let border = self
            .config
            .show_border
            .then(|| color_from_rgba(self.config.border_color));
        let row = IconBarRow::new(&self.frame, bar_height, self.font_size(), border);
        let name_font_size = self.name_font_size();
        let text_color = self.frame.text_color();

        let name_y = y + name_font_size;
        TextLine::new(&target.name, name_font_size, text_color, TextLook::Glow)
            .with_max_width(self.frame.content_width())
            .draw(&mut self.frame, padding, name_y);

        let mut y_cursor = name_y + SPACING;
        for dot in &target.dots {
            let icon = tile_icon(dot.icon_ability_id, &dot.icon, dot.show_icon);

            // Name in the label is optional, but always shown when there's
            // no icon to identify the DOT
            let mut label = String::new();
            if self.config.show_effect_names || icon.is_none() {
                label.push_str(&dot.name);
            }
            if self.config.show_source_name && !dot.source_name.is_empty() {
                label.push_str(&format!(" ({})", dot.source_name));
            }

            let color = color_from_rgba(dot.color);
            let mut bar = ProgressBar::for_list(&self.frame, label, dot.progress(), color);
            if self.config.show_countdown {
                bar = bar.with_right_text(dot.format_time(self.european_number_format));
            }

            row.render(&mut self.frame, y_cursor, icon, false, &bar);
            y_cursor += bar_height + SPACING;
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Overlay Trait Implementation
// ─────────────────────────────────────────────────────────────────────────────

impl Overlay for DotTrackerOverlay {
    fn update_data(&mut self, data: OverlayData) -> bool {
        if let OverlayData::DotTracker(tracker_data) = data {
            let was_empty = self.data.targets.is_empty();
            let is_empty = tracker_data.targets.is_empty();
            self.set_data(tracker_data);
            !(was_empty && is_empty)
        } else {
            false
        }
    }

    fn invalidate(&mut self) {
        self.last_rendered.clear();
    }

    fn update_config(&mut self, config: OverlayConfigUpdate) {
        if let OverlayConfigUpdate::DotTracker(cfg, european) = config {
            self.set_config(cfg);
            self.european_number_format = european;
        }
    }

    fn render(&mut self) {
        DotTrackerOverlay::render(self);
    }

    fn frame(&self) -> &OverlayFrame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut OverlayFrame {
        &mut self.frame
    }
}
