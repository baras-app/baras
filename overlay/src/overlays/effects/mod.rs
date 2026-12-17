//! Effects Overlay
//!
//! Consolidated overlay for displaying effect icons with countdowns.
//! Supports both horizontal (row) and vertical (column) layouts.
//! Used for the Effects A, B and C overlays.

mod data;
mod samples;

use baras_types::{EffectsConfig, EffectsLayout};

pub use data::{EffectEntry, EffectsData};
use samples::sample_effects;

use super::samples::rows_that_fit;
use super::{Overlay, OverlayConfigUpdate, OverlayData};
use crate::frame::OverlayFrame;
use crate::platform::{OverlayConfig, PlatformError};
use crate::utils::{color_from_rgba, scaled_icon};
use crate::widgets::{
    IconBarRow, IconBorder, IconCorner, IconText, IconTile, ListLayout, ProgressBar, colors, stacked_height,
};

const SPACING: f32 = 4.0;
const BASE_FONT_SIZE: f32 = 10.0;
/// Icon-layout fonts track the configured icon size so countdown/stack text
/// stays proportional; at the default 32px icon this equals BASE_FONT_SIZE.
const ICON_FONT_RATIO: f32 = BASE_FONT_SIZE / 32.0;
/// Bar mode dimensions (matches timer overlay style)
const BASE_BAR_FONT_SIZE: f32 = 17.0;
/// Name and source/target text under the icons, relative to the font size
const NAME_BELOW_SCALE: f32 = 0.85;
const LABEL_BELOW_SCALE: f32 = 0.75;
const BELOW_GAP: f32 = 2.0;

/// Uptime placeholders, while the effect is not active
const INACTIVE_FILL: [u8; 4] = [90, 90, 90, 200];
const INACTIVE_BORDER: [u8; 4] = [160, 160, 160, 160];

/// Effects overlay - displays effect icons in horizontal or vertical layout
pub struct EffectsOverlay {
    frame: OverlayFrame,
    config: EffectsConfig,
    data: EffectsData,
    /// Last rendered state for dirty checking: (effect_id, stacks, inactive, stack_priority, remaining_bits)
    last_rendered: Vec<(u64, u8, bool, bool, u32)>,
    /// Header text: "Effects A", "Effects B" or "Effects C"
    title: String,
    european_number_format: bool,
}

impl EffectsOverlay {
    /// Create a new effects overlay
    pub fn new(window_config: OverlayConfig, config: EffectsConfig, title: &str) -> Result<Self, PlatformError> {
        let mut frame = OverlayFrame::new(window_config)?;
        frame.set_label(title);

        Ok(Self {
            frame,
            config,
            data: EffectsData::default(),
            last_rendered: Vec::new(),
            title: title.to_string(),
            european_number_format: false,
        })
    }

    /// Update the config
    pub fn set_config(&mut self, config: EffectsConfig) {
        self.config = config;
        // Force re-render — a layout/config change invalidates the dirty-check state
        self.last_rendered.clear();
    }

    /// Update the data
    pub fn set_data(&mut self, data: EffectsData) {
        self.data = data;
    }

    /// Render the overlay
    pub fn render(&mut self) {
        // In move mode, always repaint (bypass dirty check), and clear the
        // dirty-check state afterwards so the first locked render repaints.
        // With nothing live to show, normal rendering runs on sample entries.
        if self.frame.is_in_move_mode() {
            self.last_rendered.clear();
            let live = self.data.effects.is_empty().then(|| {
                let n = self.sample_count();
                std::mem::replace(&mut self.data.effects, sample_effects(n))
            });
            self.render_layout();
            if let Some(live) = live {
                self.data.effects = live;
            }
            self.last_rendered.clear();
            return;
        }

        self.render_layout();
    }

    fn font_size(&self) -> f32 {
        let base = match self.config.layout() {
            EffectsLayout::Bar => BASE_BAR_FONT_SIZE,
            EffectsLayout::Horizontal | EffectsLayout::Vertical => self.config.icon_size as f32 * ICON_FONT_RATIO,
        };
        self.frame.scaled(base * self.config.font_scale.clamp(0.3, 3.0))
    }

    fn icon_size(&self) -> f32 {
        self.frame.scaled(self.config.icon_size as f32)
    }

    /// Height of one entry; every entry of the horizontal layout shares one row
    fn row_height(&self) -> f32 {
        match self.config.layout() {
            EffectsLayout::Horizontal => self.icon_size() + self.below_icon_height(),
            EffectsLayout::Vertical => self.icon_size(),
            // The bar wraps the icon
            EffectsLayout::Bar => self.icon_size().round() + 4.0 * self.frame.scale_factor(),
        }
    }

    /// Height of the name and source/target text under the horizontal icons
    fn below_icon_height(&self) -> f32 {
        let font_size = self.font_size();
        let mut visible = self.data.effects.iter().take(self.config.max_display as usize);
        let mut height = 0.0;
        if self.config.show_effect_names {
            height += font_size * NAME_BELOW_SCALE + BELOW_GAP;
        }
        if visible.any(|e| e.has_entity_label()) {
            height += font_size * LABEL_BELOW_SCALE + BELOW_GAP;
        }
        height
    }

    fn layout<'a>(&self, title: &'a str) -> ListLayout<'a> {
        ListLayout {
            title: self.config.show_header.then_some(title),
            title_font_size: self.font_size() * 1.4,
            title_spacing: SPACING,
            stack_from_bottom: self.config.stack_from_bottom,
            dynamic_background: self.config.dynamic_background,
        }
    }

    /// Entries that fit the window at the current scale
    fn sample_count(&self) -> usize {
        let (available, size) = match self.config.layout() {
            EffectsLayout::Horizontal => {
                let width = self.frame.width() as f32 - self.frame.edge_margin() * 2.0;
                (width, self.icon_size())
            }
            EffectsLayout::Vertical | EffectsLayout::Bar => {
                let height = self.layout(&self.title).available_height(&self.frame);
                (height, self.row_height())
            }
        };
        rows_that_fit(available, size, SPACING, self.config.max_display as usize)
    }

    fn render_layout(&mut self) {
        // Skip render if nothing changed (but always render at least once).
        // The exact remaining time keeps the wipe and bars moving while the
        // text stays the same.
        let max_display = self.config.max_display as usize;
        let visible = self.data.effects.iter().take(max_display);
        let state: Vec<_> = visible
            .map(|e| {
                let remaining = e.remaining_secs.to_bits();
                (e.effect_id, e.stacks, e.inactive, e.stack_priority, remaining)
            })
            .collect();
        if state == self.last_rendered && !state.is_empty() {
            return;
        }

        let layout = self.config.layout();
        let row_height = self.row_height();
        let rows = match layout {
            EffectsLayout::Horizontal => state.len().min(1),
            EffectsLayout::Vertical | EffectsLayout::Bar => state.len(),
        };
        self.last_rendered = state;

        let rows_height = stacked_height(rows, row_height, SPACING);
        let mut y_cursor = self.layout(&self.title).begin(&mut self.frame, rows_height);
        let mut x_cursor = self.frame.edge_margin();
        let icon_size = self.icon_size();
        let effects = std::mem::take(&mut self.data.effects);
        for effect in effects.iter().take(max_display) {
            match layout {
                EffectsLayout::Horizontal => {
                    self.draw_icon(effect, x_cursor, y_cursor, icon_size);
                    self.draw_text_below(effect, x_cursor, y_cursor + icon_size, icon_size);
                    x_cursor += icon_size + SPACING;
                }
                EffectsLayout::Vertical => {
                    self.draw_icon(effect, x_cursor, y_cursor, icon_size);
                    self.draw_text_beside(effect, x_cursor + icon_size, y_cursor + icon_size / 2.0);
                    y_cursor += row_height + SPACING;
                }
                EffectsLayout::Bar => {
                    self.draw_bar(effect, y_cursor, row_height);
                    y_cursor += row_height + SPACING;
                }
            }
        }
        self.data.effects = effects;
        self.frame.end_frame();
    }

    /// Countdown text, unless the overlay or the effect hides it
    fn time_text(&self, effect: &EffectEntry) -> Option<String> {
        (self.config.show_countdown && effect.show_countdown && effect.total_secs > 0.0)
            .then(|| effect.format_time(self.european_number_format))
    }

    /// Icon with the countdown in the center and the stacks in a corner, or
    /// the other way around with stack priority
    fn draw_icon(&mut self, effect: &EffectEntry, x: f32, y: f32, icon_size: f32) {
        let font_size = self.font_size();
        let stacks_first = (self.config.stack_priority || effect.stack_priority) && effect.stacks >= 1;

        let time = self.time_text(effect);
        let time = time.as_deref().map(|text| IconText {
            text,
            font_size: if stacks_first { font_size * 0.9 } else { font_size },
            color: colors::countdown(effect.remaining_secs),
        });
        let stacks = effect.stacks.to_string();
        let stacks = (effect.stacks >= 1).then_some(IconText {
            text: &stacks,
            font_size: font_size * if stacks_first { 1.9 } else { 0.9 },
            color: colors::white(),
        });
        let budget = effect.format_budget();
        let budget = budget.as_deref().map(|text| IconText {
            text,
            font_size: font_size * 0.7,
            color: colors::white(),
        });

        let (center, badges) = if stacks_first {
            (stacks, [(IconCorner::TopRight, time), (IconCorner::TopLeft, budget)])
        } else {
            (
                time,
                [(IconCorner::TopRight, budget), (IconCorner::BottomRight, stacks)],
            )
        };
        let badges: Vec<_> = badges
            .into_iter()
            .filter_map(|(corner, text)| Some((corner, text?)))
            .collect();

        let tile = IconTile {
            icon: effect
                .icon
                .as_ref()
                .filter(|_| effect.show_icon)
                .map(|icon| (effect.icon_ability_id, icon)),
            gray: effect.inactive,
            color: color_from_rgba(if effect.inactive { INACTIVE_FILL } else { effect.color }),
            // The time elapsed
            dimmed: 1.0 - effect.progress(),
            border: if effect.inactive {
                IconBorder::Color(color_from_rgba(INACTIVE_BORDER))
            } else {
                IconBorder::Auto
            },
            center,
            badges: &badges,
        };
        tile.render(&mut self.frame, x, y, icon_size);
    }

    /// Name and source/target centered under the icon
    fn draw_text_below(&mut self, effect: &EffectEntry, x: f32, y: f32, icon_size: f32) {
        let font_size = self.font_size();
        let text_color = self.frame.text_color();
        let name = self.config.show_effect_names.then(|| effect.name.clone());
        let lines = [
            (name, font_size * NAME_BELOW_SCALE),
            (effect.entity_label(), font_size * LABEL_BELOW_SCALE),
        ];

        let mut y_cursor = y;
        for (text, font_size) in lines {
            let Some(text) = text else { continue };
            // Text may use the gap to the next icon
            let text = self
                .frame
                .truncate_to_width(&text, icon_size + SPACING, font_size, false);
            let text_x = x + (icon_size - self.frame.measure_text(&text, font_size).0) / 2.0;
            y_cursor += font_size + BELOW_GAP;
            self.frame
                .draw_text_heavy(&text, text_x, y_cursor, font_size, text_color, false);
        }
    }

    /// Name and source/target to the right of the icon, around its `middle`
    fn draw_text_beside(&mut self, effect: &EffectEntry, icon_right: f32, middle: f32) {
        let padding = self.frame.edge_margin();
        let font_size = self.font_size();
        let text_color = self.frame.text_color();
        let x = icon_right + padding;
        let max_width = (self.frame.width() as f32 - padding - x).max(0.0);

        let label_y = if self.config.show_effect_names {
            let name_y = middle - font_size * 0.3;
            let name = self.frame.truncate_to_width(&effect.name, max_width, font_size, false);
            self.frame
                .draw_text_heavy(&name, x, name_y, font_size, text_color, false);
            name_y + font_size + 2.0
        } else {
            middle + font_size / 3.0
        };
        if let Some(label) = effect.entity_label() {
            let label_font_size = font_size * 0.8;
            let label = self.frame.truncate_to_width(&label, max_width, label_font_size, false);
            self.frame
                .draw_text_heavy(&label, x, label_y, label_font_size, text_color, false);
        }
    }

    fn draw_bar(&mut self, effect: &EffectEntry, y: f32, bar_height: f32) {
        let scale = self.frame.scale_factor();
        let padding = self.frame.edge_margin();
        let width = self.frame.width() as f32 - padding * 2.0;
        let radius = self.frame.element_radius() * scale;
        let row = IconBarRow::new(padding, width, bar_height, radius, scale);
        let has_icon = effect.show_icon && effect.icon.is_some();

        // Label: optional name + optional source. With an icon the stack count
        // is drawn inside the icon, otherwise it's prefixed to the label text.
        // Name is optional, but always shown when there's no icon to
        // identify the effect.
        let mut label = String::new();
        if effect.stacks > 0 && !has_icon && !effect.stack_in_text {
            label.push_str(&format!("{}x ", effect.stacks));
        }
        if self.config.show_effect_names || !has_icon {
            label.push_str(if effect.display_text.is_empty() {
                &effect.name
            } else {
                &effect.display_text
            });
        }
        if let Some(entity) = effect.entity_label() {
            label.push_str(&format!(" ({entity})"));
        }

        // Inactive uptime entries render as an empty gray bar
        let (bar_color, progress) = if effect.inactive {
            (color_from_rgba(INACTIVE_FILL), 0.0)
        } else {
            (color_from_rgba(effect.color), effect.progress())
        };
        let mut bar = ProgressBar::new(&label, progress)
            .with_fill_color(bar_color)
            .with_text_color(self.frame.text_color())
            .with_bold_text()
            .with_gradient(self.config.bar_gradient)
            .with_text_glow();
        if let Some(mut right) = self.time_text(effect) {
            if let Some(budget) = effect.format_budget() {
                right.push_str(&format!(" ({budget})"));
            }
            bar = bar.with_right_text(right);
        }

        let icon = has_icon
            .then(|| {
                scaled_icon(
                    effect.icon_ability_id,
                    row.icon_px(),
                    effect.icon.as_ref(),
                    effect.inactive,
                )
            })
            .flatten();
        let font_size = self.font_size();
        let icon_drawn = row.render(&mut self.frame, y, icon, bar_color, &bar, font_size);

        if self.config.show_border {
            let border = color_from_rgba(self.config.border_color);
            row.outline(&mut self.frame, y, 0.8 * scale, border);
        }
        if icon_drawn && effect.stacks >= 1 {
            row.draw_icon_badge(&mut self.frame, y, &effect.stacks.to_string());
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Overlay Trait Implementation
// ─────────────────────────────────────────────────────────────────────────────

impl Overlay for EffectsOverlay {
    fn update_data(&mut self, data: OverlayData) -> bool {
        match data {
            OverlayData::EffectsA(effects_data)
            | OverlayData::EffectsB(effects_data)
            | OverlayData::EffectsC(effects_data) => {
                let was_empty = self.data.effects.is_empty();
                let is_empty = effects_data.effects.is_empty();
                self.set_data(effects_data);
                !(was_empty && is_empty)
            }
            _ => false,
        }
    }

    fn invalidate(&mut self) {
        self.last_rendered.clear();
    }

    fn update_config(&mut self, config: OverlayConfigUpdate) {
        match config {
            OverlayConfigUpdate::EffectsA(cfg, european)
            | OverlayConfigUpdate::EffectsB(cfg, european)
            | OverlayConfigUpdate::EffectsC(cfg, european) => {
                self.set_config(cfg);
                self.european_number_format = european;
            }
            _ => {}
        }
    }

    fn render(&mut self) {
        EffectsOverlay::render(self);
    }

    fn frame(&self) -> &OverlayFrame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut OverlayFrame {
        &mut self.frame
    }
}
