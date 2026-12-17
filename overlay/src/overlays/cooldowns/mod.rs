//! Cooldown Tracker Overlay
//!
//! Displays ability cooldowns as a vertical list of icons with countdown timers.
//! Shows cooldowns sorted by remaining time with optional ability names.

mod data;
mod samples;

use baras_types::CooldownTrackerConfig;

pub use data::{CooldownData, CooldownEntry};
use samples::sample_cooldowns;

use super::samples::rows_that_fit;
use super::{Overlay, OverlayConfigUpdate, OverlayData};
use crate::frame::OverlayFrame;
use crate::platform::{OverlayConfig, PlatformError};
use crate::utils::{color_from_rgba, scaled_icon};
use crate::widgets::{
    IconBarRow, IconBorder, IconCorner, IconText, IconTile, ListLayout, ProgressBar, ReadyPulses, colors,
    lighten_color, stacked_height,
};

const BASE_ROW_SPACING: f32 = 2.0;
/// A cooldown last seen this close to done that then disappears is treated as
/// having finished (not cleared early), so it gets a ready pulse
const FINISH_WINDOW_SECS: f32 = 1.0;
/// Peak lightening of a bar's fill as its ready flash starts (bar layout)
const READY_FLASH_LIGHTEN: f32 = 0.85;
const BASE_FONT_SIZE: f32 = 11.0;

/// Light-blue border for ready-state bars
const READY_BORDER: [u8; 4] = [100, 180, 255, 200];

/// Cooldown overlay - vertical list of ability cooldowns
pub struct CooldownOverlay {
    frame: OverlayFrame,
    config: CooldownTrackerConfig,
    data: CooldownData,
    /// Last rendered state for dirty checking: (ability_id, charges, is_in_ready_state, remaining_bits)
    last_rendered: Vec<(u64, u8, bool, u32)>,
    european_number_format: bool,
    /// Cooldowns that just came off cooldown: a glow around the icon, or a
    /// flash of the bar in bar layout
    ready_pulses: ReadyPulses,
    /// Cooldowns that ran out and were dropped, shown as Ready while they pulse
    held_ready: Vec<CooldownEntry>,
}

impl CooldownOverlay {
    /// Create a new cooldown overlay
    pub fn new(window_config: OverlayConfig, config: CooldownTrackerConfig) -> Result<Self, PlatformError> {
        let mut frame = OverlayFrame::new(window_config)?;
        frame.set_label("Cooldowns");

        Ok(Self {
            frame,
            config,
            data: CooldownData::default(),
            last_rendered: Vec::new(),
            european_number_format: false,
            ready_pulses: ReadyPulses::default(),
            held_ready: Vec::new(),
        })
    }

    /// Update the config
    pub fn set_config(&mut self, config: CooldownTrackerConfig) {
        self.config = config;
        // Force re-render — a layout/config change invalidates the dirty-check state
        self.last_rendered.clear();
    }

    /// Update the data
    pub fn set_data(&mut self, mut data: CooldownData) {
        if crate::animation::is_enabled() {
            self.track_ready(&mut data);
        }

        // Sort by remaining time if configured
        if self.config.sort_by_remaining {
            data.entries.sort_by(|a, b| {
                a.remaining_secs
                    .partial_cmp(&b.remaining_secs)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
        }
        self.data = data;
    }

    /// Start ready pulses. A cooldown that reaches its ready state
    /// pulses in place; one that runs out and is dropped without a ready window
    /// (no `cooldown_ready_secs`, or a preview) is held as Ready while it pulses
    fn track_ready(&mut self, data: &mut CooldownData) {
        let prev = &self.data.entries;
        let in_new = |key: u64| data.entries.iter().any(|e| e.key() == key);
        let mut started: Vec<u64> = data
            .entries
            .iter()
            .filter(|e| e.is_in_ready_state)
            .filter(|e| prev.iter().any(|p| p.key() == e.key() && !p.is_in_ready_state))
            .map(|e| e.key())
            .collect();
        for p in prev {
            if !p.is_in_ready_state && p.remaining_secs <= FINISH_WINDOW_SECS && !in_new(p.key()) {
                let mut held = p.clone();
                held.remaining_secs = 0.0;
                held.is_in_ready_state = true;
                started.push(held.key());
                self.held_ready.push(held);
            }
        }
        self.ready_pulses.start(started);

        let pulses = &self.ready_pulses;
        self.held_ready.retain(|h| pulses.is_playing(h.key()));
        let held: Vec<_> = self
            .held_ready
            .iter()
            .filter(|h| !data.entries.iter().any(|e| e.key() == h.key()))
            .cloned()
            .collect();
        data.entries.extend(held);
    }

    /// Drop held Ready entries once their pulse ends, even with no new data
    fn release_finished_ready(&mut self) {
        if self.held_ready.is_empty() {
            return;
        }
        let pulses = &self.ready_pulses;
        let done: Vec<u64> = self
            .held_ready
            .iter()
            .filter(|h| !pulses.is_playing(h.key()))
            .map(|h| h.key())
            .collect();
        if done.is_empty() {
            return;
        }
        self.held_ready.retain(|h| !done.contains(&h.key()));
        self.data
            .entries
            .retain(|e| !(e.is_in_ready_state && e.remaining_secs <= 0.0 && done.contains(&e.key())));
    }

    /// Render the overlay
    pub fn render(&mut self) {
        // In move mode, always repaint (bypass dirty check), and clear the
        // dirty-check state afterwards so the first locked render repaints.
        // With nothing live to show, normal rendering runs on sample entries.
        if self.frame.is_in_move_mode() {
            self.last_rendered.clear();
            let live = self.data.entries.is_empty().then(|| {
                let n = self.sample_count();
                std::mem::replace(&mut self.data.entries, sample_cooldowns(n))
            });
            self.render_layout();
            if let Some(live) = live {
                self.data.entries = live;
            }
            self.last_rendered.clear();
            return;
        }

        self.render_layout();
    }

    fn font_size(&self) -> f32 {
        self.frame
            .scaled(BASE_FONT_SIZE * self.config.font_scale.clamp(0.3, 3.0))
    }

    fn row_height(&self) -> f32 {
        let icon_size = self.frame.scaled(self.config.icon_size as f32);
        if self.config.layout_bar {
            // The bar wraps the icon
            icon_size.round() + 4.0 * self.frame.scale_factor()
        } else {
            icon_size
        }
    }

    fn layout(&self) -> ListLayout<'static> {
        ListLayout {
            title: self.config.show_header.then_some("Cooldowns"),
            title_font_size: self.font_size() * 1.4,
            title_spacing: BASE_ROW_SPACING,
            stack_from_bottom: self.config.stack_from_bottom,
            dynamic_background: self.config.dynamic_background,
        }
    }

    /// Entries that fit the window at the current scale
    fn sample_count(&self) -> usize {
        let available = self.layout().available_height(&self.frame);
        let max_display = self.config.max_display as usize;
        rows_that_fit(available, self.row_height(), BASE_ROW_SPACING, max_display)
    }

    fn render_layout(&mut self) {
        // A pulse that just ended left its last frame on screen: repaint it away
        if self.ready_pulses.prune() {
            self.last_rendered.clear();
        }
        self.release_finished_ready();

        // Skip render if nothing changed (but always render at least once, and
        // keep drawing while a ready pulse plays). The exact remaining time
        // keeps the wipe and bars moving while the text stays the same.
        let max_display = self.config.max_display as usize;
        let visible = self.data.entries.iter().take(max_display);
        let state: Vec<_> = visible
            .map(|e| {
                let remaining = e.remaining_secs.to_bits();
                (e.ability_id, e.charges, e.is_in_ready_state, remaining)
            })
            .collect();
        if state == self.last_rendered && !state.is_empty() && !self.ready_pulses.is_animating() {
            return;
        }

        let row_height = self.row_height();
        let rows_height = stacked_height(state.len(), row_height, BASE_ROW_SPACING);
        self.last_rendered = state;

        let mut y_cursor = self.layout().begin(&mut self.frame, rows_height);
        let entries = std::mem::take(&mut self.data.entries);
        for entry in entries.iter().take(max_display) {
            if self.config.layout_bar {
                self.draw_bar(entry, y_cursor, row_height);
            } else {
                self.draw_icon(entry, y_cursor, row_height);
            }
            y_cursor += row_height + BASE_ROW_SPACING;
        }
        self.data.entries = entries;
        self.frame.end_frame();
    }

    /// Icon with the name and countdown beside it
    fn draw_icon(&mut self, entry: &CooldownEntry, y: f32, icon_size: f32) {
        let padding = self.frame.edge_margin();
        let font_size = self.font_size();
        let text_color = self.frame.text_color();

        // Shown above 1, or at 1 for an ability with several charges
        let show_charges = entry.charges > 1 || (entry.max_charges > 1 && entry.charges > 0);
        let charges = entry.charges.to_string();
        let badge = (
            IconCorner::TopRight,
            IconText {
                text: &charges,
                font_size,
                color: colors::icon_countdown(),
            },
        );
        let tile = IconTile {
            icon: entry
                .icon
                .as_ref()
                .filter(|_| entry.show_icon)
                .map(|icon| (entry.icon_ability_id, icon)),
            gray: false,
            color: color_from_rgba(entry.color),
            // The cooldown left
            dimmed: 1.0 - entry.progress(),
            border: IconBorder::Color(entry.time_color(colors::white())),
            center: None,
            badges: if show_charges { &[badge] } else { &[] },
        };
        tile.render(&mut self.frame, padding, y, icon_size);
        self.ready_pulses
            .draw(&mut self.frame, entry.key(), padding, y, icon_size, IconTile::RADIUS);

        // Countdown beside the icon, or below the name
        let text_x = padding * 2.0 + icon_size;
        let middle = y + icon_size / 2.0;
        let (time_y, time_font_size) = if self.config.show_ability_names {
            let name_y = middle - font_size * 0.3;
            self.frame
                .draw_text_heavy(&entry.name, text_x, name_y, font_size, text_color, false);
            (name_y + font_size + 2.0, font_size * 0.9)
        } else {
            (middle + font_size / 3.0, font_size)
        };
        let time = entry.format_time(self.european_number_format);
        let time_color = entry.time_color(text_color);
        self.frame
            .draw_text_heavy(&time, text_x, time_y, time_font_size, time_color, false);

        if let Some(label) = entry.entity_label() {
            let label_x = text_x + self.frame.measure_text(&time, time_font_size).0 + padding;
            self.frame
                .draw_text_heavy(&label, label_x, time_y, font_size * 0.8, colors::white(), false);
        }
    }

    fn draw_bar(&mut self, entry: &CooldownEntry, y: f32, bar_height: f32) {
        let scale = self.frame.scale_factor();
        let padding = self.frame.edge_margin();
        let width = self.frame.width() as f32 - padding * 2.0;
        let radius = self.frame.element_radius() * scale;
        let row = IconBarRow::new(padding, width, bar_height, radius, scale);
        let text_color = self.frame.text_color();
        let has_icon = entry.show_icon && entry.icon.is_some();

        // Label: optional charges prefix + name + optional source.
        // Name is optional, but always shown when there's no icon to
        // identify the ability.
        let mut label = String::new();
        if entry.charges > 1 {
            label.push_str(&format!("{}x ", entry.charges));
        }
        if self.config.show_ability_names || !has_icon {
            label.push_str(&entry.name);
        }
        if let Some(entity) = entry.entity_label() {
            label.push_str(&format!(" ({entity})"));
        }

        // Flashes bright as it comes off cooldown, then fades back
        let flash = self.ready_pulses.flash(entry.key());
        let bar_color = lighten_color(color_from_rgba(entry.color), READY_FLASH_LIGHTEN * flash);
        let bar = ProgressBar::new(&label, entry.progress())
            .with_fill_color(bar_color)
            .with_text_color(text_color)
            .with_right_text(entry.format_time(self.european_number_format))
            .with_right_text_color(entry.time_color(text_color))
            .with_bold_text()
            .with_gradient(self.config.bar_gradient)
            .with_text_glow();

        let icon = has_icon
            .then(|| scaled_icon(entry.icon_ability_id, row.icon_px(), entry.icon.as_ref(), false))
            .flatten();
        let font_size = self.font_size();
        row.render(&mut self.frame, y, icon, bar_color, &bar, font_size);

        // Outline drawn before the ready-state border so the ready highlight wins
        if self.config.show_border {
            let border = color_from_rgba(self.config.border_color);
            row.outline(&mut self.frame, y, 0.8 * scale, border);
        }
        if entry.is_in_ready_state {
            row.outline(&mut self.frame, y, 1.5 * scale, color_from_rgba(READY_BORDER));
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Overlay Trait Implementation
// ─────────────────────────────────────────────────────────────────────────────

impl Overlay for CooldownOverlay {
    fn update_data(&mut self, data: OverlayData) -> bool {
        if let OverlayData::Cooldowns(cooldown_data) | OverlayData::CooldownsB(cooldown_data) = data {
            let was_empty = self.data.entries.is_empty();
            let is_empty = cooldown_data.entries.is_empty();
            self.set_data(cooldown_data);
            !(was_empty && is_empty)
        } else {
            false
        }
    }

    fn invalidate(&mut self) {
        self.last_rendered.clear();
    }

    /// Keep redrawing while a ready pulse plays, and once more to drop held
    /// Ready entries when it ends, between data updates
    fn needs_render(&self) -> bool {
        self.ready_pulses.is_animating() || !self.held_ready.is_empty()
    }

    fn update_config(&mut self, config: OverlayConfigUpdate) {
        if let OverlayConfigUpdate::Cooldowns(cfg, european) | OverlayConfigUpdate::CooldownsB(cfg, european) = config {
            self.set_config(cfg);
            self.european_number_format = european;
        }
    }

    fn render(&mut self) {
        CooldownOverlay::render(self);
    }

    fn frame(&self) -> &OverlayFrame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut OverlayFrame {
        &mut self.frame
    }
}
