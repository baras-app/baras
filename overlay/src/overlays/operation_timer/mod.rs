//! Operation Timer Overlay
//!
//! A persistent timer overlay that tracks elapsed time across an entire
//! operation run (raid instance). Unlike CombatTime which resets each
//! encounter, this timer persists across encounters, trash, and wipes.
//! Supports an optional title showing the operation name.

mod data;

pub use data::OperationTimerData;

use super::{Overlay, OverlayConfigUpdate, OverlayData};
use crate::frame::OverlayFrame;
use crate::platform::{OverlayConfig, PlatformError};
use crate::widgets::Clock;
use baras_types::{OperationTimerOverlayConfig, formatting};

// ─────────────────────────────────────────────────────────────────────────────
// Layout Constants
// ─────────────────────────────────────────────────────────────────────────────

/// Base dimensions for scaling calculations
const BASE_WIDTH: f32 = 160.0;
const BASE_HEIGHT: f32 = 60.0;

/// Small title: the operation name is a label above the time, not a headline
const TITLE_RATIO: f32 = 0.60;
const TITLE_SPACING: f32 = 2.0;

// ─────────────────────────────────────────────────────────────────────────────
// Overlay Implementation
// ─────────────────────────────────────────────────────────────────────────────

/// Persistent operation timer overlay
pub struct OperationTimerOverlay {
    frame: OverlayFrame,
    config: OperationTimerOverlayConfig,
    data: OperationTimerData,
}

impl OperationTimerOverlay {
    /// Create a new operation timer overlay
    pub fn new(window_config: OverlayConfig, config: OperationTimerOverlayConfig) -> Result<Self, PlatformError> {
        let mut frame = OverlayFrame::window_scaled(window_config, BASE_WIDTH, BASE_HEIGHT)?;
        frame.set_label("Op Timer");

        Ok(Self {
            frame,
            config,
            data: OperationTimerData::default(),
        })
    }

    /// Update the overlay configuration
    pub fn set_config(&mut self, config: OperationTimerOverlayConfig) {
        self.config = config;
    }

    /// Render the overlay
    pub fn render(&mut self) {
        let title = self.data.operation_name.as_deref().unwrap_or("Op Timer");
        let clock = Clock {
            title: self.config.show_title.then_some(title),
            title_ratio: TITLE_RATIO,
            title_spacing: TITLE_SPACING,
            // Shown even at 0:00: the overlay is ready
            time: &formatting::format_duration(self.data.elapsed_secs as i64),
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

impl Overlay for OperationTimerOverlay {
    fn update_data(&mut self, data: OverlayData) -> bool {
        if let OverlayData::OperationTimer(timer_data) = data {
            let changed = self.data.elapsed_secs != timer_data.elapsed_secs
                || self.data.is_running != timer_data.is_running
                || self.data.operation_name != timer_data.operation_name;
            self.data = timer_data;
            changed
        } else {
            false
        }
    }

    fn update_config(&mut self, config: OverlayConfigUpdate) {
        if let OverlayConfigUpdate::OperationTimer(ot_config) = config {
            self.set_config(ot_config);
        }
    }

    fn render(&mut self) {
        OperationTimerOverlay::render(self);
    }

    fn frame(&self) -> &OverlayFrame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut OverlayFrame {
        &mut self.frame
    }
}
