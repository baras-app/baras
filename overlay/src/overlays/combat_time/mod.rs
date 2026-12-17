//! Combat Time Overlay
//!
//! A standalone overlay displaying the current encounter's combat time.
//! Supports an optional title with separator, glow-rendered text for
//! transparent background readability, and clears immediately on combat end.

mod data;

use baras_types::CombatTimeOverlayConfig;
use baras_types::formatting;

pub use data::CombatTimeData;

use super::{Overlay, OverlayConfigUpdate, OverlayData};
use crate::frame::OverlayFrame;
use crate::platform::{OverlayConfig, PlatformError};
use crate::widgets::Clock;

// ─────────────────────────────────────────────────────────────────────────────
// Layout Constants
// ─────────────────────────────────────────────────────────────────────────────

/// Base dimensions for scaling calculations
const BASE_WIDTH: f32 = 160.0;
const BASE_HEIGHT: f32 = 60.0;

const TITLE_RATIO: f32 = 0.85;
const TITLE_SPACING: f32 = 3.0;

// ─────────────────────────────────────────────────────────────────────────────
// Overlay Implementation
// ─────────────────────────────────────────────────────────────────────────────

/// Standalone combat time overlay
pub struct CombatTimeOverlay {
    frame: OverlayFrame,
    config: CombatTimeOverlayConfig,
    data: CombatTimeData,
}

impl CombatTimeOverlay {
    /// Create a new combat time overlay
    pub fn new(window_config: OverlayConfig, config: CombatTimeOverlayConfig) -> Result<Self, PlatformError> {
        let mut frame = OverlayFrame::window_scaled(window_config, BASE_WIDTH, BASE_HEIGHT)?;
        frame.set_label("Combat Time");

        Ok(Self {
            frame,
            config,
            data: CombatTimeData::default(),
        })
    }

    /// Update the overlay configuration
    pub fn set_config(&mut self, config: CombatTimeOverlayConfig) {
        self.config = config;
    }

    /// Render the overlay
    pub fn render(&mut self) {
        // Cleared when combat ends
        if self.data.encounter_time_secs == 0 {
            self.frame.begin_content(self.config.dynamic_background, 0.0, 0.0);
            self.frame.end_frame();
            return;
        }

        let clock = Clock {
            title: self.config.show_title.then_some("Combat Time"),
            title_ratio: TITLE_RATIO,
            title_spacing: TITLE_SPACING,
            time: &formatting::format_duration(self.data.encounter_time_secs as i64),
            font_scale: self.config.font_scale,
        };

        let height = clock.height(&self.frame);
        self.frame.begin_content(self.config.dynamic_background, 0.0, height);
        clock.render(&mut self.frame);
        self.frame.end_frame();
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Overlay Trait Implementation
// ─────────────────────────────────────────────────────────────────────────────

impl Overlay for CombatTimeOverlay {
    fn update_data(&mut self, data: OverlayData) -> bool {
        if let OverlayData::CombatTime(combat_time_data) = data {
            // When clear_after_combat is disabled, ignore zero-time clears
            // so the last combat time remains visible
            if combat_time_data.encounter_time_secs == 0 && !self.config.clear_after_combat {
                return false;
            }
            let changed = self.data.encounter_time_secs != combat_time_data.encounter_time_secs;
            self.data = combat_time_data;
            changed
        } else {
            false
        }
    }

    fn update_config(&mut self, config: OverlayConfigUpdate) {
        if let OverlayConfigUpdate::CombatTime(ct_config, _) = config {
            self.set_config(ct_config);
        }
    }

    fn render(&mut self) {
        CombatTimeOverlay::render(self);
    }

    fn frame(&self) -> &OverlayFrame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut OverlayFrame {
        &mut self.frame
    }
}
