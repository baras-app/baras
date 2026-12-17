//! DOT Tracker Overlay
//!
//! Displays DOTs on enemy targets as rows of icons per target.
//! Each row shows the target name followed by DOT icons with countdowns.
//! Supports tracking multiple targets (6-8).

mod data;
mod samples;

use baras_types::DotTrackerConfig;

pub use data::{DotEntry, DotTarget, DotTrackerData};
use samples::sample_targets;

use super::samples::rows_that_fit;
use super::{Overlay, OverlayConfigUpdate, OverlayData};
use crate::frame::OverlayFrame;
use crate::platform::{OverlayConfig, PlatformError};
use crate::utils::{color_from_rgba, scaled_icon};
use crate::widgets::{IconBarRow, IconBorder, IconText, IconTile, ListLayout, ProgressBar, colors, stacked_height};

const TITLE: &str = "DOT Tracker";
const SPACING: f32 = 4.0;
const ICON_SPACING: f32 = 2.0;
const BASE_FONT_SIZE: f32 = 10.0;
const BASE_NAME_WIDTH: f32 = 100.0;
/// Max characters per line before wrapping
const NAME_WRAP_CHARS: usize = 16;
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
    pub fn set_config(&mut self, config: DotTrackerConfig) {
        self.config = config;
        // Force re-render — a layout/config change invalidates the dirty-check state
        self.last_rendered.clear();
    }

    /// Update the data
    pub fn set_data(&mut self, data: DotTrackerData) {
        self.data = data;
    }

    /// Render the overlay
    pub fn render(&mut self) {
        // In move mode, always repaint (bypass dirty check), and clear the
        // dirty-check state afterwards so the first locked render repaints.
        // With nothing live to show, normal rendering runs on sample targets.
        if self.frame.is_in_move_mode() {
            self.last_rendered.clear();
            let live = self.data.targets.is_empty().then(|| {
                let targets = self.sample_targets();
                std::mem::replace(&mut self.data.targets, targets)
            });
            self.render_layout();
            if let Some(live) = live {
                self.data.targets = live;
            }
            self.last_rendered.clear();
            return;
        }

        self.render_layout();
    }

    fn font_size(&self) -> f32 {
        let base = if self.config.layout_bar {
            BASE_BAR_FONT_SIZE
        } else {
            BASE_FONT_SIZE
        };
        self.frame.scaled(base * self.config.font_scale.clamp(0.3, 3.0))
    }

    /// Target name above its bars
    fn name_font_size(&self) -> f32 {
        self.font_size() * 0.85
    }

    /// Width of the target names left of the icons
    fn name_width(&self) -> f32 {
        let font_scale = self.config.font_scale.clamp(0.3, 3.0);
        self.frame.scaled(BASE_NAME_WIDTH * font_scale)
    }

    fn icon_size(&self) -> f32 {
        self.frame.scaled(self.config.icon_size as f32)
    }

    /// The bar wraps the icon
    fn bar_height(&self) -> f32 {
        self.icon_size().round() + 4.0 * self.frame.scale_factor()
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
            stack_from_bottom: self.config.stack_from_bottom,
            dynamic_background: self.config.dynamic_background,
        }
    }

    /// Sample targets that fill the window at the current scale
    fn sample_targets(&self) -> Vec<DotTarget> {
        const BAR_DOTS: usize = 2;
        let dots = if self.config.layout_bar {
            BAR_DOTS
        } else {
            let icons_width = self.frame.width() as f32 - self.frame.edge_margin() * 2.0 - self.name_width();
            rows_that_fit(icons_width, self.icon_size(), ICON_SPACING, usize::MAX)
        };
        let targets = rows_that_fit(
            self.layout().available_height(&self.frame),
            self.target_height(dots),
            self.target_spacing(),
            self.config.max_targets as usize,
        );
        sample_targets(targets, dots)
    }

    fn render_layout(&mut self) {
        // Skip render if nothing changed (but always render at least once).
        // The exact remaining time keeps the wipe and bars moving while the
        // text stays the same.
        let max_targets = self.config.max_targets as usize;
        let has_dots = |t: &&DotTarget| !t.dots.is_empty();
        let visible = self.data.targets.iter().take(max_targets).filter(has_dots);
        let state: Vec<(i64, Vec<(u64, u32)>)> = visible
            .map(|t| {
                let dots = t.dots.iter().map(|d| (d.effect_id, d.remaining_secs.to_bits()));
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
        let targets = std::mem::take(&mut self.data.targets);
        for target in targets.iter().take(max_targets).filter(has_dots) {
            if self.config.layout_bar {
                self.draw_bars(target, y_cursor);
            } else {
                self.draw_icons(target, y_cursor);
            }
            y_cursor += self.target_height(target.dots.len()) + spacing;
        }
        self.data.targets = targets;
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
                icon: dot
                    .icon
                    .as_ref()
                    .filter(|_| dot.show_icon)
                    .map(|icon| (dot.icon_ability_id, icon)),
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
        let mut lines = wrap_name(name, NAME_WRAP_CHARS);
        if lines.len() > MAX_LINES {
            lines.truncate(MAX_LINES);
            lines[MAX_LINES - 1].push_str("...");
        }

        let mut y_cursor = middle - lines.len() as f32 * line_height / 2.0 + font_size;
        for line in &lines {
            self.frame
                .draw_text_heavy(line, x, y_cursor, font_size, text_color, false);
            y_cursor += line_height;
        }
    }

    /// Target name with a bar per DOT below it
    fn draw_bars(&mut self, target: &DotTarget, y: f32) {
        let scale = self.frame.scale_factor();
        let padding = self.frame.edge_margin();
        let width = self.frame.width() as f32 - padding * 2.0;
        let radius = self.frame.element_radius() * scale;
        let bar_height = self.bar_height();
        let row = IconBarRow::new(padding, width, bar_height, radius, scale);
        let font_size = self.font_size();
        let name_font_size = self.name_font_size();
        let text_color = self.frame.text_color();

        let name_y = y + name_font_size;
        self.frame
            .draw_text_glowed(&target.name, padding, name_y, name_font_size, text_color);

        let mut y_cursor = name_y + SPACING;
        for dot in &target.dots {
            let has_icon = dot.show_icon && dot.icon.is_some();

            // Name in the label is optional, but always shown when there's
            // no icon to identify the DOT
            let mut label = String::new();
            if self.config.show_effect_names || !has_icon {
                label.push_str(&dot.name);
            }
            if self.config.show_source_name && !dot.source_name.is_empty() {
                label.push_str(&format!(" ({})", dot.source_name));
            }

            let bar_color = color_from_rgba(dot.color);
            let mut bar = ProgressBar::new(&label, dot.progress())
                .with_fill_color(bar_color)
                .with_text_color(text_color)
                .with_bold_text()
                .with_gradient(self.config.bar_gradient)
                .with_text_glow();
            if self.config.show_countdown {
                bar = bar.with_right_text(dot.format_time(self.european_number_format));
            }

            let icon = has_icon
                .then(|| scaled_icon(dot.icon_ability_id, row.icon_px(), dot.icon.as_ref(), false))
                .flatten();
            row.render(&mut self.frame, y_cursor, icon, bar_color, &bar, font_size);
            if self.config.show_border {
                let border = color_from_rgba(self.config.border_color);
                row.outline(&mut self.frame, y_cursor, 0.8 * scale, border);
            }
            y_cursor += bar_height + SPACING;
        }
    }
}

/// Wrap a name into multiple lines at word boundaries
fn wrap_name(name: &str, max_chars: usize) -> Vec<String> {
    let total_chars = name.chars().count();
    if total_chars <= max_chars {
        return vec![name.to_string()];
    }

    let mut lines = Vec::new();
    let mut current_line = String::new();

    for word in name.split_whitespace() {
        if current_line.is_empty() {
            // First word on line - add it even if too long
            current_line = word.to_string();
        } else if current_line.chars().count() + 1 + word.chars().count() <= max_chars {
            // Word fits on current line
            current_line.push(' ');
            current_line.push_str(word);
        } else {
            // Word doesn't fit - start new line
            lines.push(current_line);
            current_line = word.to_string();
        }
    }

    // Don't forget the last line
    if !current_line.is_empty() {
        lines.push(current_line);
    }

    // If no lines were created (shouldn't happen), return original
    if lines.is_empty() {
        vec![name.to_string()]
    } else {
        lines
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
