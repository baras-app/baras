//! Timer Bar Overlay
//!
//! Displays countdown timers for boss mechanics, ability cooldowns, etc.

use std::sync::Arc;

use baras_core::context::TimerOverlayConfig;

use super::samples::{SAMPLE_ICON_ID, rows_that_fit, sample_icon};
use super::timer_blocks::{block_of, draw_tab, find_blocks, split_row, tab_width};
use super::{Overlay, OverlayConfigUpdate, OverlayData};
use crate::frame::OverlayFrame;
use crate::platform::{OverlayConfig, PlatformError};
use crate::utils::{color_from_rgba, shared_scaled_icons};
use crate::widgets::{IconBarRow, ProgressBar, ReadyPulses, RowIcon, colors, darken_color, lighten_color};

/// A single timer entry for display
#[derive(Debug, Clone)]
pub struct TimerEntry {
    /// Stable per running bar (definition and target), across data updates
    pub key: u64,
    /// Timer display name
    pub name: String,
    /// Remaining time in seconds
    pub remaining_secs: f32,
    /// Total duration in seconds (for progress calculation)
    pub total_secs: f32,
    /// Bar color (RGBA)
    pub color: [u8; 4],
    /// Optional ability ID for icon display
    pub icon_ability_id: Option<u64>,
    /// Pre-loaded icon RGBA data (width, height, rgba_bytes) - Arc for cheap cloning
    pub icon: Option<Arc<(u32, u32, Vec<u8>)>>,
    /// A model-driven bar that ran out while the boss has yet to cast: held at zero as "~0"
    pub upcoming: bool,
    /// Shaded "could land now" zone before the zero, in seconds (0 = none)
    pub window_secs: f32,
    /// Cancelled: the slot shows an X for one GCD
    pub dropped: bool,
    /// Bars with the same nonzero id are equal-priority abilities ready for the same boss turn (a
    /// random pick decides): they stay together inside one outline, on one countdown
    pub tie: u8,
    /// The boss's next cast (with `tie`: one of its block is)
    pub next: bool,
}

impl TimerEntry {
    /// Progress as 0.0 (expired) to 1.0 (full)
    pub fn progress(&self) -> f32 {
        if self.total_secs <= 0.0 {
            return 0.0;
        }
        (self.remaining_secs / self.total_secs).clamp(0.0, 1.0)
    }

    /// A bar with a window counts to an approximate time: its countdown reads "~"
    pub fn is_approximate(&self) -> bool {
        self.window_secs > 0.0
    }

    /// The shaded zone as a share of the bar
    pub fn window_fraction(&self) -> f32 {
        self.share(self.window_secs)
    }

    /// One boss GCD as a share of the bar (a window cell)
    pub fn gcd_fraction(&self) -> f32 {
        self.share(baras_types::BOSS_GCD_SECS)
    }

    fn share(&self, secs: f32) -> f32 {
        if self.total_secs <= 0.0 {
            return 0.0;
        }
        (secs / self.total_secs).clamp(0.0, 1.0)
    }

    /// Format remaining time as MM:SS or S.s
    pub fn format_time(&self, european: bool) -> String {
        if self.dropped {
            return String::new();
        }
        if self.upcoming {
            return "~0".to_string();
        }
        let time = baras_types::formatting::format_countdown(self.remaining_secs, "", "0:00", european);
        match self.is_approximate() {
            true => format!("~{time}"),
            false => time,
        }
    }
}

/// Data sent from service to timer overlay
#[derive(Debug, Clone, Default)]
pub struct TimerData {
    /// Current active timers
    pub entries: Vec<TimerEntry>,
}

/// Base dimensions for scaling calculations
const BASE_WIDTH: f32 = 220.0;
const BASE_HEIGHT: f32 = 150.0;

/// Base layout values (at BASE_WIDTH x BASE_HEIGHT)
const BASE_BAR_HEIGHT: f32 = 18.0;
const BASE_ENTRY_SPACING: f32 = 2.0;
const BASE_FONT_SIZE: f32 = 11.0;
/// Gap between a shared slot's bars and the outline around them
const GROUP_PAD: f32 = 1.0;
/// A block before it is the boss's next cast: a bold outline in the overlay's text colour, with the
/// outlines of the rows inside faded
const BLOCK_BORDER_WIDTH: f32 = 2.0;
const BLOCK_INNER_OPACITY: f32 = 0.2;
/// An unsorted list has no blocks (their bars are not together): every bar keeps its own countdown
/// and only the soonest of the next cast's bars is marked
fn unblock(entries: &mut [TimerEntry]) {
    let soonest = entries
        .iter()
        .enumerate()
        .filter(|(_, e)| e.next)
        .min_by(|a, b| a.1.remaining_secs.total_cmp(&b.1.remaining_secs))
        .map(|(i, _)| i);
    for (i, e) in entries.iter_mut().enumerate() {
        e.tie = 0;
        e.next = soonest == Some(i);
    }
}

/// Shared slots told apart in one frame (ids wrap past it)
const TIE_SLOTS: usize = 16;
/// The outline flashed as a timer enters its last seconds
const FLASH_WIDTH: f32 = 2.0;
/// A forecast has to move this far back out of the last seconds to flash again
const FLASH_REARM_SECS: f32 = 1.5;
/// How far the flash lightens the user's border color (0-1)
const FLASH_LIGHTEN: f32 = 0.7;

/// Above this perceived brightness (0-1) a bar is light, and its window outline turns dark
const LIGHT_BAR: f32 = 0.6;

/// The window outline: the text colour on dark and mid bars, black on light ones
fn window_outline(bar: tiny_skia::Color, text: tiny_skia::Color) -> tiny_skia::Color {
    let brightness = 0.299 * bar.red() + 0.587 * bar.green() + 0.114 * bar.blue();
    if brightness > LIGHT_BAR {
        tiny_skia::Color::BLACK
    } else {
        text
    }
}

/// A cancelled bar: how much it is darkened, and its text's opacity
const DROPPED_DARKEN: f32 = 0.55;
const DROPPED_TEXT_ALPHA: f32 = 0.55;

fn dim(mut color: tiny_skia::Color) -> tiny_skia::Color {
    color.set_alpha(color.alpha() * DROPPED_TEXT_ALPHA);
    color
}

/// Gold glow color for the bar (or tied block) that would be cast next.
/// Split across outer halo, main border, and inner tint for a layered glow.
const NEXT_HALO: [u8; 4] = [255, 210, 90, 140];
const NEXT_BORDER: [u8; 4] = [255, 210, 90, 255];
const NEXT_TINT: [u8; 4] = [255, 210, 90, 45];

/// Layered gold glow marking the "next cast" row(s): outer halo, thick gold
/// border, and a subtle inner tint. Drawn on top of the progress bar.
fn draw_highlight_glow(frame: &mut OverlayFrame, x: f32, y: f32, w: f32, h: f32, radius: f32) {
    let scale = frame.scale_factor();

    // Inner tint for glow depth
    let tint = color_from_rgba(NEXT_TINT);
    frame.fill_rounded_rect(x, y, w, h, radius, tint);

    // Outer halo: expanded rect, thicker low-alpha stroke
    let expand = 2.0 * scale;
    let halo = color_from_rgba(NEXT_HALO);
    frame.stroke_rounded_rect(
        x - expand,
        y - expand,
        w + expand * 2.0,
        h + expand * 2.0,
        radius + expand,
        2.5 * scale,
        halo,
    );

    // Main gold border — thicker than the standard 1.5px stroke
    let border = color_from_rgba(NEXT_BORDER);
    frame.stroke_rounded_rect(x, y, w, h, radius, 2.0 * scale, border);
}

fn sample_timers(n: usize) -> Vec<TimerEntry> {
    const REMAINING: [f32; 3] = [45.0, 24.0, 6.0];
    (0..n)
        .map(|i| TimerEntry {
            key: i as u64,
            name: format!("Timer {}", i + 1),
            remaining_secs: REMAINING[i % REMAINING.len()],
            total_secs: 60.0,
            color: [90, 140, 200, 255],
            icon_ability_id: Some(SAMPLE_ICON_ID),
            icon: Some(sample_icon()),
            upcoming: false,
            window_secs: 0.0,
            dropped: false,
            tie: 0,
            next: false,
        })
        .collect()
}

/// Soonest first; bars sharing a slot stay together at the soonest one's place, in a fixed order
fn sort_entries(entries: &mut [TimerEntry]) {
    let mut soonest = [f32::INFINITY; TIE_SLOTS];
    for e in entries.iter().filter(|e| e.tie != 0) {
        let slot = &mut soonest[e.tie as usize % TIE_SLOTS];
        *slot = slot.min(e.remaining_secs);
    }
    let place = |e: &TimerEntry| match e.tie {
        0 => e.remaining_secs,
        tie => soonest[tie as usize % TIE_SLOTS],
    };
    entries.sort_by(|a, b| {
        place(a)
            .total_cmp(&place(b))
            .then(a.tie.cmp(&b.tie))
            .then_with(|| match a.tie {
                0 => std::cmp::Ordering::Equal,
                _ => a.name.cmp(&b.name),
            })
    });
}

/// A block is one shared timer: every bar in it shows the time of its soonest bar still counting.
/// Expects a block's bars together (`sort_entries`)
fn level_blocks(entries: &mut [TimerEntry]) {
    let mut start = 0;
    while start < entries.len() {
        let tie = entries[start].tie;
        let len = entries[start..].iter().take_while(|e| e.tie == tie).count();
        let block = &mut entries[start..start + len];
        start += len;
        if tie == 0 || len < 2 {
            continue;
        }
        let Some(lead) = block
            .iter()
            .filter(|e| !e.dropped)
            .min_by(|a, b| {
                a.upcoming
                    .cmp(&b.upcoming)
                    .then(a.remaining_secs.total_cmp(&b.remaining_secs))
            })
            .map(|e| (e.remaining_secs, e.total_secs, e.upcoming, e.window_secs))
        else {
            continue;
        };
        for e in block.iter_mut().filter(|e| !e.dropped) {
            (e.remaining_secs, e.total_secs, e.upcoming, e.window_secs) = lead;
        }
    }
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
        let mut frame = OverlayFrame::new(window_config, BASE_WIDTH, BASE_HEIGHT)?;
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

    /// Update the data and pre-cache icons at current display size
    pub fn set_data(&mut self, data: TimerData) {
        let bar_height = self.frame.scaled(BASE_BAR_HEIGHT);
        let icon_size = bar_height.round() as u32;

        let cache = shared_scaled_icons();
        for entry in &data.entries {
            if let (Some(ability_id), Some(icon_arc)) = (entry.icon_ability_id, &entry.icon) {
                let (src_w, src_h, ref src_data) = **icon_arc;
                let _ = cache.get_or_scale(ability_id, icon_size, src_data, src_w, src_h);
            }
        }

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
        let width = self.frame.width() as f32;
        self.flashes.prune();

        let padding = self.frame.edge_margin();
        let bar_height = self.frame.scaled(BASE_BAR_HEIGHT);
        let entry_spacing = BASE_ENTRY_SPACING;
        let font_scale = self.config.font_scale.clamp(0.3, 3.0);
        let font_size = self.frame.scaled(BASE_FONT_SIZE * font_scale);

        let font_color = color_from_rgba(self.config.font_color);

        // Sort entries soonest-first so max_display retains the most urgent
        // timers; rendering order is reversed below when stacking from bottom.
        if self.config.sort_by_remaining {
            sort_entries(&mut self.data.entries);
            level_blocks(&mut self.data.entries);
        } else {
            unblock(&mut self.data.entries);
        }
        self.start_flashes();

        // Compute content height for dynamic background
        let max_display = self.config.max_display as usize;
        let samples;
        let entries: &[TimerEntry] = if self.frame.is_in_move_mode() && self.data.entries.is_empty() {
            let available = self.frame.height() as f32 - padding * 2.0;
            samples = sample_timers(rows_that_fit(available, bar_height, entry_spacing, max_display));
            &samples
        } else {
            &self.data.entries
        };
        let num_entries = entries.len().min(max_display);
        let total_bars_height = if num_entries > 0 {
            num_entries as f32 * bar_height + (num_entries - 1) as f32 * entry_spacing
        } else {
            0.0
        };
        let content_height = if num_entries > 0 {
            padding * 2.0 + total_bars_height
        } else {
            0.0
        };

        // Compute starting y based on stack direction (before begin_frame so we
        // can position the dynamic background)
        let window_height = self.frame.height() as f32;
        let bars_start_y = if self.config.stack_from_bottom {
            (window_height - padding - total_bars_height).max(padding)
        } else {
            padding
        };

        // Begin frame (clear, background, border)
        if self.config.dynamic_background {
            if self.config.stack_from_bottom {
                let content_y = (bars_start_y - padding).max(0.0);
                self.frame.begin_frame_with_content_rect(content_y, content_height);
            } else {
                self.frame.begin_frame_with_content_height(content_height);
            }
        } else {
            self.frame.begin_frame();
        }

        // Nothing to render if no timers
        if entries.is_empty() {
            self.frame.end_frame();
            return;
        }

        let scale = self.frame.scale_factor();
        let radius = self.frame.element_radius() * scale;
        let row = IconBarRow::new(padding, width - padding * 2.0, bar_height, radius, scale);
        let border = self
            .config
            .show_border
            .then(|| color_from_rgba(self.config.border_color));

        let mut y = bars_start_y;

        // When stacking from bottom, render the visible window in reverse so
        // the soonest-to-expire entry sits at the bottom (closest to the eye).
        let visible: Vec<&TimerEntry> = if self.config.stack_from_bottom {
            entries.iter().take(max_display).rev().collect()
        } else {
            entries.iter().take(max_display).collect()
        };

        let group_pad = (GROUP_PAD * scale).min(entry_spacing * 0.5);
        // tie blocks and next-cast bars: one outline, one countdown in a tab the rows stop short of
        let blocks = find_blocks(&visible, self.config.highlight_next);
        let tabs: Vec<(String, f32)> = blocks
            .iter()
            .map(|b| {
                let time = visible[b.soonest].format_time(self.european_number_format);
                let w = tab_width(&mut self.frame, &time, b.next, b.start == b.end, font_size, scale);
                (time, w)
            })
            .collect();
        let outline = font_color;
        let mut next_block = None;
        for (i, entry) in visible.iter().enumerate() {
            let bar_color = color_from_rgba(entry.color);
            let block = block_of(&blocks, i);
            let (bars, time_text) = match block {
                Some(k) => (split_row(&row, tabs[k].1, scale).0, String::new()),
                None => (row, entry.format_time(self.european_number_format)),
            };

            let icon = match entry.icon_ability_id {
                Some(id) => RowIcon::lookup(id, row.icon_px(), entry.icon.as_deref()),
                None => RowIcon::None,
            };
            let mut bar = ProgressBar::new(&entry.name, entry.progress())
                .with_fill_color(bar_color)
                .with_bg_color(colors::dps_bar_bg())
                .with_text_color(font_color)
                .with_right_text(time_text)
                .with_bold_text()
                .with_gradient(self.config.bar_gradient)
                .with_text_glow();
            if entry.dropped {
                // held still and dimmed, the X where its time was
                bar = bar
                    .with_fill_color(darken_color(bar_color, DROPPED_DARKEN))
                    .with_text_color(dim(font_color))
                    .with_cross(font_color);
            } else if entry.window_secs > 0.0 {
                bar = bar.with_window(
                    entry.window_fraction(),
                    entry.gcd_fraction(),
                    window_outline(bar_color, font_color),
                );
            }
            bars.render(&mut self.frame, y, icon, bar_color, &bar, font_size);
            if let Some(mut c) = border {
                // inside a block the rows' own outlines step back: the block's outline carries it
                if block.is_some_and(|k| blocks[k].end > blocks[k].start) {
                    c.apply_opacity(BLOCK_INNER_OPACITY);
                }
                bars.outline(&mut self.frame, y, 0.8 * scale, c);
            }
            let flash = self.flashes.flash(entry.key);
            if flash > 0.0 && !entry.dropped && crate::animation::is_enabled() {
                let mut color = lighten_color(color_from_rgba(self.config.border_color), FLASH_LIGHTEN);
                color.apply_opacity(flash);
                bars.outline(&mut self.frame, y, FLASH_WIDTH * scale, color);
            }

            let top = match block {
                Some(k) => bars_start_y + blocks[k].start as f32 * (bar_height + entry_spacing),
                None => y,
            };
            let ring = (
                row.x - group_pad,
                top - group_pad,
                row.width + group_pad * 2.0,
                y + bar_height - top + group_pad * 2.0,
            );
            match block {
                // the block is complete: its outline and tab (gold ones go on last)
                Some(k) if blocks[k].end == i => {
                    let (_, tab_x) = split_row(&row, tabs[k].1, scale);
                    let tab = (tab_x, top, tabs[k].1, y + bar_height - top);
                    if blocks[k].next {
                        next_block = Some((ring, tab, k));
                    } else {
                        let (gx, gy, gw, gh) = ring;
                        self.frame
                            .stroke_rounded_rect(gx, gy, gw, gh, radius, BLOCK_BORDER_WIDTH * scale, outline);
                        draw_tab(
                            &mut self.frame,
                            tab,
                            radius,
                            outline,
                            &tabs[k].0,
                            false,
                            font_size,
                            scale,
                        );
                    }
                }
                // a tied bar whose partners are not shown
                None if entry.tie != 0 => {
                    let (gx, gy, gw, gh) = ring;
                    self.frame
                        .stroke_rounded_rect(gx, gy, gw, gh, radius, BLOCK_BORDER_WIDTH * scale, outline);
                }
                _ => {}
            }

            y += bar_height + entry_spacing;
        }
        // the gold goes on last: no neighbouring block's outline may cover it
        if let Some(((gx, gy, gw, gh), tab, k)) = next_block {
            draw_highlight_glow(&mut self.frame, gx, gy, gw, gh, radius);
            let gold = color_from_rgba(NEXT_BORDER);
            draw_tab(&mut self.frame, tab, radius, gold, &tabs[k].0, true, font_size, scale);
        }

        // End frame (resize indicator, commit)
        self.frame.end_frame();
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
            next: false,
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
