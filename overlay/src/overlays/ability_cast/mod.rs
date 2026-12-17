//! Ability Cast Overlay
//!
//! Displays the abilities the local player has recently activated as a
//! newest-first list of `[icon] Ability Name` rows. Entries are pushed by the
//! service per cast and expire on the overlay thread after `prune_secs`.

mod data;
mod samples;

use baras_types::AbilityCastOverlayConfig;
use std::collections::VecDeque;

pub use data::{AbilityCastData, AbilityCastEntry};
use samples::sample_casts;

use super::samples::rows_that_fit;
use super::{Overlay, OverlayConfigUpdate, OverlayData};
use crate::frame::OverlayFrame;
use crate::platform::{OverlayConfig, PlatformError};
use crate::utils::scaled_icon;
use crate::widgets::{ListLayout, colors, stacked_height};

// ─────────────────────────────────────────────────────────────────────────────
// Layout Constants
// ─────────────────────────────────────────────────────────────────────────────

const ROW_SPACING: f32 = 3.0;
const BASE_ICON_GAP: f32 = 6.0;
const BASE_FONT_SIZE: f32 = 12.0;

// ─────────────────────────────────────────────────────────────────────────────
// Overlay Implementation
// ─────────────────────────────────────────────────────────────────────────────

pub struct AbilityCastOverlay {
    frame: OverlayFrame,
    config: AbilityCastOverlayConfig,
    /// Newest first
    entries: VecDeque<AbilityCastEntry>,
}

impl AbilityCastOverlay {
    pub fn new(window_config: OverlayConfig, config: AbilityCastOverlayConfig) -> Result<Self, PlatformError> {
        let mut frame = OverlayFrame::new(window_config)?;
        frame.set_label("Abilities Cast");

        Ok(Self {
            frame,
            config,
            entries: VecDeque::new(),
        })
    }

    pub fn set_config(&mut self, config: AbilityCastOverlayConfig) {
        self.config = config;
        self.truncate();
    }

    fn icon_size(&self) -> f32 {
        self.frame.scaled(self.config.icon_size as f32)
    }

    fn font_size(&self) -> f32 {
        self.frame.scaled(BASE_FONT_SIZE) * self.config.font_scale
    }

    /// Row height is the taller of the icon and the text line
    fn row_height(&self) -> f32 {
        self.icon_size().max(self.font_size() * 1.2)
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

    fn truncate(&mut self) {
        self.entries.truncate(self.config.max_display as usize);
    }

    /// Prepend new casts (newest first)
    fn add_casts(&mut self, new_entries: Vec<AbilityCastEntry>) {
        for entry in new_entries {
            self.entries.push_front(entry);
        }
        self.truncate();
    }

    fn prune_expired(&mut self) {
        let prune = self.config.prune_secs;
        // Newest first, so expired entries are always at the back
        while self
            .entries
            .back()
            .is_some_and(|e| e.cast_at.elapsed().as_secs_f32() >= prune)
        {
            self.entries.pop_back();
        }
    }

    pub fn render(&mut self) {
        self.prune_expired();

        let live = std::mem::take(&mut self.entries);
        if live.is_empty() && self.frame.is_in_move_mode() {
            let available = self.layout().available_height(&self.frame);
            let max_display = self.config.max_display as usize;
            let count = rows_that_fit(available, self.row_height(), ROW_SPACING, max_display);
            self.render_rows(&sample_casts(count));
        } else {
            self.render_rows(&live);
        }
        self.entries = live;
    }

    fn render_rows(&mut self, entries: &VecDeque<AbilityCastEntry>) {
        // Entries are newest first; from the bottom they are drawn oldest
        // first, so the newest cast sits on the bottom row
        let mut entries: Vec<_> = entries.iter().collect();
        if self.config.stack_from_bottom {
            entries.reverse();
        }

        let row_height = self.row_height();
        let rows_height = stacked_height(entries.len(), row_height, ROW_SPACING);
        let mut y_cursor = self.layout().begin(&mut self.frame, rows_height);
        for entry in entries {
            self.draw_cast(entry, y_cursor + row_height / 2.0);
            y_cursor += row_height + ROW_SPACING;
        }
        self.frame.end_frame();
    }

    /// Icon and name, both vertically centered on `middle`
    fn draw_cast(&mut self, entry: &AbilityCastEntry, middle: f32) {
        let x = self.frame.edge_margin();
        let size = self.icon_size();
        let px = size.round() as u32;
        let icon_y = middle - size / 2.0;
        match scaled_icon(entry.ability_id, px, entry.icon.as_ref(), false) {
            Some(icon) => self.frame.draw_image(&icon, px, px, x, icon_y, size, size),
            None => {
                let color = colors::effect_icon_bg();
                self.frame.fill_rounded_rect(x, icon_y, size, size, 2.0, color);
            }
        }

        let font_size = self.font_size();
        let text_x = x + size + self.frame.scaled(BASE_ICON_GAP);
        let baseline = middle + font_size * 0.35;
        for (offset, color) in [(1.0, colors::text_shadow()), (0.0, self.frame.text_color())] {
            let (x, y) = (text_x + offset, baseline + offset);
            self.frame
                .draw_text_styled(&entry.name, x, y, font_size, color, true, false);
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Overlay Trait Implementation
// ─────────────────────────────────────────────────────────────────────────────

impl Overlay for AbilityCastOverlay {
    fn update_data(&mut self, data: OverlayData) -> bool {
        let OverlayData::AbilityCast(data) = data else {
            return false;
        };
        if data.entries.is_empty() {
            let had = !self.entries.is_empty();
            self.entries.clear();
            had
        } else {
            self.add_casts(data.entries);
            true
        }
    }

    fn update_config(&mut self, config: OverlayConfigUpdate) {
        if let OverlayConfigUpdate::AbilityCast(cfg) = config {
            self.set_config(cfg);
        }
    }

    fn render(&mut self) {
        AbilityCastOverlay::render(self);
    }

    fn frame(&self) -> &OverlayFrame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut OverlayFrame {
        &mut self.frame
    }

    /// Keep ticking while entries exist so pruning happens on time
    fn needs_render(&self) -> bool {
        !self.entries.is_empty()
    }
}
