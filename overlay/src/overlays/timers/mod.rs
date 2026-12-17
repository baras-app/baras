//! Timer Bar Overlay
//!
//! Displays countdown timers for boss mechanics, ability cooldowns, etc.

mod blocks;
mod data;
mod samples;

use baras_core::context::TimerOverlayConfig;

use blocks::{block_of, draw_tab, find_blocks, level_blocks, sort_entries, split_row, tab_width, unblock};
pub use data::{TimerData, TimerEntry};
use samples::sample_timers;

use super::samples::rows_that_fit;
use super::{Overlay, OverlayConfigUpdate, OverlayData};
use crate::frame::OverlayFrame;
use crate::platform::{OverlayConfig, PlatformError};
use crate::utils::{color_from_rgba, scaled_icon};
use crate::widgets::{IconBarRow, ListLayout, ProgressBar, ReadyPulses, darken_color, lighten_color, stacked_height};

/// Base layout values (at 100% scale)
const BASE_BAR_HEIGHT: f32 = 18.0;
const ENTRY_SPACING: f32 = 2.0;
const BASE_FONT_SIZE: f32 = 11.0;
/// Gap between a shared slot's bars and the outline around them
const GROUP_PAD: f32 = 1.0;
/// A tie block: a thin outline in the overlay's text color, with the outlines of the rows inside faded
const BLOCK_BORDER_WIDTH: f32 = 1.0;
/// The block outline stays quiet: the countdown tab carries the block
const BLOCK_OUTLINE_OPACITY: f32 = 0.4;
/// The countdown tab: the text color darkened to a muted gray, so a block never outshines other bars
const BLOCK_TAB_DARKEN: f32 = 0.4;
const BLOCK_INNER_OPACITY: f32 = 0.2;
/// The outline flashed as a timer enters its last seconds
const FLASH_WIDTH: f32 = 2.0;
/// A forecast has to move this far back out of the last seconds to flash again
const FLASH_REARM_SECS: f32 = 1.5;
/// How far the flash lightens the user's border color (0-1)
const FLASH_LIGHTEN: f32 = 0.7;

/// Above this perceived brightness (0-1) a bar is light, and its window outline turns dark
const LIGHT_BAR: f32 = 0.6;

/// The window outline: the text color on dark and mid bars, black on light ones
fn window_outline(bar: tiny_skia::Color, text: tiny_skia::Color) -> tiny_skia::Color {
    let brightness = 0.299 * bar.red() + 0.587 * bar.green() + 0.114 * bar.blue();
    if brightness > LIGHT_BAR {
        tiny_skia::Color::BLACK
    } else {
        text
    }
}

/// A canceled bar: how much it is darkened, and its text's opacity
const DROPPED_DARKEN: f32 = 0.55;
const DROPPED_TEXT_ALPHA: f32 = 0.55;

fn dim(mut color: tiny_skia::Color) -> tiny_skia::Color {
    color.set_alpha(color.alpha() * DROPPED_TEXT_ALPHA);
    color
}

/// Timer bar overlay
pub struct TimerOverlay {
    frame: OverlayFrame,
    config: TimerOverlayConfig,
    data: TimerData,
    european_number_format: bool,
    flashes: ReadyPulses,
    /// Bars already in their last seconds. Tracked rather than read off the
    /// time left: a forecast can jump a bar past the threshold, or start it inside
    in_last_secs: Vec<u64>,
}

impl TimerOverlay {
    /// Create a new timer overlay
    pub fn new(window_config: OverlayConfig, config: TimerOverlayConfig, label: &str) -> Result<Self, PlatformError> {
        let mut frame = OverlayFrame::new(window_config)?;
        frame.set_label(label);

        Ok(Self {
            frame,
            config,
            data: TimerData::default(),
            european_number_format: false,
            flashes: ReadyPulses::default(),
            in_last_secs: Vec::new(),
        })
    }

    /// Update the config
    pub fn set_config(&mut self, config: TimerOverlayConfig) {
        self.config = config;
    }

    /// Update the data
    pub fn set_data(&mut self, data: TimerData) {
        self.data = data;
    }

    /// Flashes follow the screen: only bars within `max_display` count, so one
    /// still hidden flashes when it appears. One flash at a time, on the soonest
    /// bar to arrive; any other arriving with or during it never flashes
    fn start_flashes(&mut self) {
        let under = self.config.emphasize_under_secs;
        let max_display = self.config.max_display as usize;
        let shown = || self.data.entries.iter().take(max_display);
        self.in_last_secs
            .retain(|key| shown().any(|e| e.key == *key && e.remaining_secs <= under + FLASH_REARM_SECS));
        let mut soonest: Option<&TimerEntry> = None;
        for entry in shown() {
            if under > 0.0 && entry.remaining_secs <= under && !entry.dropped && !self.in_last_secs.contains(&entry.key)
            {
                self.in_last_secs.push(entry.key);
                if soonest.is_none_or(|s| entry.remaining_secs < s.remaining_secs) {
                    soonest = Some(entry);
                }
            }
        }
        if baras_types::TIMER_FLASH_ENABLED && !self.flashes.is_animating() {
            self.flashes.start(soonest.map(|e| e.key));
        }
    }

    /// Render the overlay
    pub fn render(&mut self) {
        self.flashes.prune();

        // Sort entries soonest-first so max_display retains the most urgent
        // timers; rendering order is reversed below when stacking from bottom.
        if self.config.sort_by_remaining {
            sort_entries(&mut self.data.entries);
            level_blocks(&mut self.data.entries);
        } else {
            unblock(&mut self.data.entries);
        }
        self.start_flashes();

        let live = std::mem::take(&mut self.data.entries);
        if live.is_empty() && self.frame.is_in_move_mode() {
            let available = self.layout().available_height(&self.frame);
            let max_display = self.config.max_display as usize;
            let count = rows_that_fit(available, self.bar_height(), ENTRY_SPACING, max_display);
            self.render_rows(&sample_timers(count));
        } else {
            self.render_rows(&live);
        }
        self.data.entries = live;
    }

    fn font_size(&self) -> f32 {
        self.frame
            .scaled(BASE_FONT_SIZE * self.config.font_scale.clamp(0.3, 3.0))
    }

    fn bar_height(&self) -> f32 {
        self.frame.scaled(BASE_BAR_HEIGHT)
    }

    fn layout(&self) -> ListLayout<'static> {
        ListLayout {
            title: None,
            title_font_size: 0.0,
            title_spacing: 0.0,
            stack_from_bottom: self.config.stack_from_bottom,
            dynamic_background: self.config.dynamic_background,
        }
    }

    fn render_rows(&mut self, entries: &[TimerEntry]) {
        // When stacking from bottom, render the visible window in reverse so
        // the soonest-to-expire entry sits at the bottom (closest to the eye).
        let mut visible: Vec<&TimerEntry> = entries.iter().take(self.config.max_display as usize).collect();
        if self.config.stack_from_bottom {
            visible.reverse();
        }

        let bar_height = self.bar_height();
        let rows_height = stacked_height(visible.len(), bar_height, ENTRY_SPACING);
        let top = self.layout().begin(&mut self.frame, rows_height);
        let row_y = |i: usize| top + i as f32 * (bar_height + ENTRY_SPACING);

        let scale = self.frame.scale_factor();
        let font_size = self.font_size();
        let padding = self.frame.edge_margin();
        let width = self.frame.width() as f32 - padding * 2.0;
        let radius = self.frame.element_radius() * scale;
        let row = IconBarRow::new(padding, width, bar_height, radius, scale);

        // tie blocks: one outline, one countdown in a tab the rows stop short of
        let blocks = find_blocks(&visible);
        let tabs: Vec<(String, f32)> = blocks
            .iter()
            .map(|b| {
                let time = visible[b.soonest].format_time(self.european_number_format);
                let w = tab_width(&mut self.frame, &time, font_size, scale);
                (time, w)
            })
            .collect();

        for (i, entry) in visible.iter().enumerate() {
            if let Some(k) = block_of(&blocks, i) {
                let (narrowed, _) = split_row(&row, tabs[k].1, scale);
                self.draw_bar(entry, &narrowed, row_y(i), true);
                continue;
            }
            self.draw_bar(entry, &row, row_y(i), false);
            // a tied bar whose partners are not shown
            if entry.tie != 0 {
                self.draw_block_outline(&row, row_y(i), bar_height);
            }
        }

        let tab_color = darken_color(self.frame.text_color(), BLOCK_TAB_DARKEN);
        for (block, (time, tab_w)) in blocks.iter().zip(&tabs) {
            let y = row_y(block.start);
            let height = stacked_height(block.end - block.start + 1, bar_height, ENTRY_SPACING);
            self.draw_block_outline(&row, y, height);
            let (_, tab_x) = split_row(&row, *tab_w, scale);
            let tab = (tab_x, y, *tab_w, height);
            draw_tab(&mut self.frame, tab, radius, tab_color, time, font_size);
        }
        self.frame.end_frame();
    }

    /// One timer. `in_block`: its block's tab shows the time, and its border steps back
    fn draw_bar(&mut self, entry: &TimerEntry, row: &IconBarRow, y: f32, in_block: bool) {
        let scale = self.frame.scale_factor();
        let font_size = self.font_size();
        let text_color = self.frame.text_color();
        let bar_color = color_from_rgba(entry.color);
        let time = if in_block {
            String::new()
        } else {
            entry.format_time(self.european_number_format)
        };

        let mut bar = ProgressBar::new(&entry.name, entry.progress())
            .with_fill_color(bar_color)
            .with_text_color(text_color)
            .with_right_text(time)
            .with_bold_text()
            .with_gradient(self.config.bar_gradient)
            .with_text_glow();
        if entry.dropped {
            // held still and dimmed, the X where its time was
            bar = bar
                .with_fill_color(darken_color(bar_color, DROPPED_DARKEN))
                .with_text_color(dim(text_color))
                .with_cross(text_color);
        } else if entry.window_secs > 0.0 {
            bar = bar.with_window(
                entry.window_fraction(),
                entry.gcd_fraction(),
                window_outline(bar_color, text_color),
            );
        }
        let icon = entry
            .icon_ability_id
            .and_then(|id| scaled_icon(id, row.icon_px(), entry.icon.as_ref(), false));
        row.render(&mut self.frame, y, icon, bar_color, &bar, font_size);

        let border = color_from_rgba(self.config.border_color);
        if self.config.show_border {
            let mut color = border;
            if in_block {
                color.apply_opacity(BLOCK_INNER_OPACITY);
            }
            row.outline(&mut self.frame, y, 0.8 * scale, color);
        }
        let flash = self.flashes.flash(entry.key);
        if flash > 0.0 && !entry.dropped && crate::animation::is_enabled() {
            let mut color = lighten_color(border, FLASH_LIGHTEN);
            color.apply_opacity(flash);
            row.outline(&mut self.frame, y, FLASH_WIDTH * scale, color);
        }
    }

    /// Outline around a block's bars, just outside them
    fn draw_block_outline(&mut self, row: &IconBarRow, y: f32, height: f32) {
        let scale = self.frame.scale_factor();
        let pad = (GROUP_PAD * scale).min(ENTRY_SPACING * 0.5);
        let mut color = self.frame.text_color();
        color.apply_opacity(BLOCK_OUTLINE_OPACITY);
        self.frame.stroke_rounded_rect(
            row.x - pad,
            y - pad,
            row.width + pad * 2.0,
            height + pad * 2.0,
            row.radius,
            BLOCK_BORDER_WIDTH * scale,
            color,
        );
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Overlay Trait Implementation
// ─────────────────────────────────────────────────────────────────────────────

impl Overlay for TimerOverlay {
    fn update_data(&mut self, data: OverlayData) -> bool {
        // Handle both TimersA and TimersB data (same data structure)
        let timer_data = match data {
            OverlayData::TimersA(d) | OverlayData::TimersB(d) => d,
            _ => return false,
        };
        // Skip render only when transitioning empty → empty
        // Active timers need every frame for smooth bar animation
        let was_empty = self.data.entries.is_empty();
        let is_empty = timer_data.entries.is_empty();
        self.set_data(timer_data);
        !(was_empty && is_empty)
    }

    fn update_config(&mut self, config: OverlayConfigUpdate) {
        // Handle both TimersA and TimersB config (same config structure)
        let (OverlayConfigUpdate::TimersA(timer_config, european)
        | OverlayConfigUpdate::TimersB(timer_config, european)) = config
        else {
            return;
        };
        self.set_config(timer_config);
        self.european_number_format = european;
    }

    fn render(&mut self) {
        TimerOverlay::render(self);
    }

    fn frame(&self) -> &OverlayFrame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut OverlayFrame {
        &mut self.frame
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, remaining_secs: f32) -> TimerEntry {
        TimerEntry {
            key: 0,
            name: name.into(),
            remaining_secs,
            total_secs: 30.0,
            color: [0; 4],
            icon_ability_id: None,
            icon: None,
            upcoming: false,
            window_secs: 0.0,
            dropped: false,
            tie: 0,
        }
    }

    #[test]
    fn window_outline_contrasts_with_the_bar() {
        let white = tiny_skia::Color::WHITE;
        let dark_red = tiny_skia::Color::from_rgba8(200, 50, 50, 255);
        let yellow = tiny_skia::Color::from_rgba8(255, 180, 50, 255);
        assert_eq!(window_outline(dark_red, white), white);
        assert_ne!(window_outline(yellow, white), white, "a light bar gets a dark outline");
    }

    #[test]
    fn a_bar_with_a_window_reads_approximate() {
        let plain = entry("plain", 4.0);
        let mut shaded = entry("shaded", 4.0);
        shaded.window_secs = 1.5;
        assert!(!plain.format_time(false).starts_with('~'));
        assert_eq!(shaded.format_time(false), format!("~{}", plain.format_time(false)));
        shaded.upcoming = true;
        assert_eq!(shaded.format_time(false), "~0");
    }

    #[test]
    fn dropped_entry_keeps_its_bar() {
        let mut e = entry("dropped", 15.0);
        e.dropped = true;
        assert_eq!(e.progress(), 0.5, "the bar stays as it was, dimmed");
        assert_eq!(e.format_time(false), "", "the X takes the time's place");
    }
}
