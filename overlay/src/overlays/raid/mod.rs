//! Raid Frame Overlay
//!
//! Displays a grid of player frames showing health, effects, and role icons.
//! Supports click-to-swap rearrangement of frames.

mod data;
mod detect;
mod effects;
mod layout;
mod rearrange;

use baras_types::RaidOverlaySettings;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::Instant;
use tiny_skia::Color;

pub use data::{PlayerRole, RaidEffect, RaidFrame, RaidFrameData};
use layout::{BASE_HEIGHT, BASE_WIDTH, fit_to_monitor, grown_size, slot_radius};
pub use layout::{RaidGridLayout, raid_slot_rects};
pub use rearrange::SwapState;

use super::{Overlay, OverlayConfigUpdate, OverlayData, RaidRegistryAction};
use crate::frame::OverlayFrame;
use crate::platform::{OverlayConfig, PlatformError};
use crate::stepper::{Stepper, StepperId};
use crate::utils::visible_time;
use crate::widgets::colors;

// ─────────────────────────────────────────────────────────────────────────────
// Interaction Mode
// ─────────────────────────────────────────────────────────────────────────────

/// Interaction mode for the overlay
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InteractionMode {
    #[default]
    Normal, // click_through = true, clicks pass through
    Move,      // click_through = false, drag = move window
    Rearrange, // click_through = false, click = swap slots
}

impl InteractionMode {
    /// Only in rearrange mode: move mode is for aligning the frame, and the
    /// button would sit in the middle of the drag surface.
    fn shows_detect_button(self) -> bool {
        crate::capture::SUPPORTED && matches!(self, Self::Rearrange)
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Setting Limits
// ─────────────────────────────────────────────────────────────────────────────

const FRAME_SPACING_MAX: f32 = 75.0;

/// Frame backgrounds in rearrange mode are nearly transparent (~10%)
const REARRANGE_ALPHA: u8 = 25;

// ─────────────────────────────────────────────────────────────────────────────
// Raid Overlay
// ─────────────────────────────────────────────────────────────────────────────

/// Minimum interval between renders in Normal mode (10 FPS = 100ms)
/// This reduces CPU usage significantly while still providing smooth timer countdowns
const RENDER_INTERVAL: std::time::Duration = std::time::Duration::from_millis(100);

/// The complete raid frame overlay
pub struct RaidOverlay {
    frame: OverlayFrame,
    /// Player frames indexed by slot position
    frames: Vec<RaidFrame>,
    /// Grid layout configuration
    layout: RaidGridLayout,
    /// Current interaction mode
    interaction_mode: InteractionMode,
    /// Current swap selection state
    swap_state: SwapState,
    /// Appearance configuration
    config: RaidOverlaySettings,
    /// Dirty flag - when true, the overlay needs to be re-rendered
    /// In rearrange mode, we skip rendering when this is false to save CPU
    needs_render: bool,
    /// `visible_state()` of the current frames
    visible_state: u64,
    /// Clock the ambiguous pulse runs off.
    pulse_since: Instant,
    /// Last render timestamp for frame rate limiting
    last_render: Instant,
    /// Pending registry actions to be sent to the service
    pending_registry_actions: Vec<RaidRegistryAction>,
    detection_result_rx: Option<std::sync::mpsc::Receiver<String>>,
    /// Whether the current run has reported anything yet, so a sender that
    /// dies silently can be told apart from one that finished.
    detection_result_seen: bool,
    detection_message: Option<(String, Instant)>,
}

impl RaidOverlay {
    /// Create a new raid overlay
    pub fn new(window_config: OverlayConfig, config: RaidOverlaySettings) -> Result<Self, PlatformError> {
        let layout = RaidGridLayout::from_config(&config);
        let mut frame = OverlayFrame::window_scaled(window_config, BASE_WIDTH, BASE_HEIGHT)?;
        frame.set_label("Raid Frames");

        // Initialize empty frames for all slots
        let capacity = layout.capacity() as usize;
        let frames = (0..capacity).map(|i| RaidFrame::empty(i as u8)).collect();

        let mut overlay = Self {
            frame,
            frames,
            layout,
            interaction_mode: InteractionMode::Normal,
            swap_state: SwapState::default(),
            config,
            needs_render: true, // Initial render needed
            visible_state: 0,
            pulse_since: Instant::now(),
            last_render: Instant::now() - RENDER_INTERVAL, // Allow immediate first render
            pending_registry_actions: Vec::new(),
            detection_result_rx: None,
            detection_result_seen: false,
            detection_message: None,
        };

        // Establish correct initial state for Normal mode (background_alpha = 0)
        overlay.set_interaction_mode(InteractionMode::Normal);
        overlay.set_grid_steppers();

        Ok(overlay)
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Scaling helpers
    // ─────────────────────────────────────────────────────────────────────────

    fn frame_spacing(&self) -> f32 {
        self.config.frame_spacing.clamp(0.0, FRAME_SPACING_MAX)
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Frame Management
    // ─────────────────────────────────────────────────────────────────────────

    /// Swap two frames by slot index
    pub fn swap_frames(&mut self, a: u8, b: u8) {
        let a_idx = a as usize;
        let b_idx = b as usize;

        if a_idx < self.frames.len() && b_idx < self.frames.len() {
            // Swap the frame contents but keep slot indices correct
            self.frames.swap(a_idx, b_idx);
            self.frames[a_idx].slot = a;
            self.frames[b_idx].slot = b;
            self.needs_render = true;
        }
    }

    /// Clear all frames (except self)
    pub fn clear_all_frames(&mut self) {
        for frame in &mut self.frames {
            if !frame.is_self {
                frame.clear();
            }
        }
        self.needs_render = true;
    }

    /// Update frames from data
    ///
    /// Important: Incoming data only contains occupied slots.
    /// We must clear all frames first, then apply incoming data,
    /// otherwise cleared slots retain their old content.
    pub fn set_frames(&mut self, new_frames: Vec<RaidFrame>) {
        // First, clear all frames to empty state
        for frame in &mut self.frames {
            frame.clear();
        }

        // Then apply incoming data (only occupied slots)
        for new_frame in new_frames {
            if let Some(existing) = self.frames.get_mut(new_frame.slot as usize) {
                *existing = new_frame;
            }
        }

        // Prune expired effects from all frames
        for frame in &mut self.frames {
            frame.prune_expired_effects();
        }

        let state = self.visible_state();
        if state != self.visible_state {
            self.visible_state = state;
            self.needs_render = true;
        }
    }

    /// Changes when the frames would look different
    fn visible_state(&self) -> u64 {
        let size = self.effect_size();
        let mut state = DefaultHasher::new();
        for f in &self.frames {
            (
                f.player_id,
                &f.name,
                f.role as u8,
                &f.class_icon,
                f.is_self,
                f.ambiguous,
            )
                .hash(&mut state);
            f.effects.len().hash(&mut state);
            for e in &f.effects {
                let left = e.expires_at.map(|at| at.saturating_duration_since(Instant::now()));
                let total = e.duration.unwrap_or_default().as_secs_f32();
                let time = left.map(|left| visible_time(left.as_secs_f32(), total, size));
                let color = e.color.to_color_u8();
                let color = [color.red(), color.green(), color.blue(), color.alpha()];
                (e.effect_id, e.charges, time, color, e.show_icon, e.icon.is_some()).hash(&mut state);
            }
        }
        state.finish()
    }

    /// Switch the grid; with `resize`, the window grows or shrinks so frames keep their size
    pub fn set_layout(&mut self, layout: RaidGridLayout, resize: bool) {
        if layout == self.layout {
            return;
        }
        if resize {
            let (w, h) = grown_size(
                self.frame.width(),
                self.frame.height(),
                self.layout,
                layout,
                self.frame_spacing(),
            );
            let monitor = self.frame.window().current_monitor();
            let (x, y, w, h) = match &monitor {
                Some(m) => fit_to_monitor(
                    (self.frame.x(), self.frame.y()),
                    (self.frame.width(), self.frame.height()),
                    (w, h),
                    m,
                ),
                None => (self.frame.x(), self.frame.y(), w, h),
            };
            self.frame.set_size(w, h);
            if monitor.is_some() {
                self.frame.set_position(x, y);
            }
        }
        self.layout = layout;
        self.swap_state.cancel();
        let capacity = layout.capacity() as usize;
        self.frames.truncate(capacity);
        while self.frames.len() < capacity {
            self.frames.push(RaidFrame::empty(self.frames.len() as u8));
        }
        self.set_grid_steppers();
        self.refresh_interactive_region();
        self.needs_render = true;
    }

    /// The frame only shows them in move mode, bottom-center so the corners
    /// stay free for lining up with the game's raid frame
    fn set_grid_steppers(&mut self) {
        self.frame.set_steppers_centered(true);
        self.frame.set_steppers(vec![
            Stepper {
                id: StepperId::RaidRows,
                label: format!("R {}", self.layout.rows),
            },
            Stepper {
                id: StepperId::RaidColumns,
                label: format!("C {}", self.layout.columns),
            },
        ]);
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Interaction Mode
    // ─────────────────────────────────────────────────────────────────────────

    /// Keep clicks around the button out of the window drag handler. Move mode
    /// leaves the region to the frame, which owns it for the grid steppers
    fn refresh_interactive_region(&mut self) {
        if self.interaction_mode == InteractionMode::Move {
            return;
        }
        let region = if self.interaction_mode.shows_detect_button() {
            let (x, y, w, h) = self.detect_button_hit_bounds();
            Some((
                x.round() as i32,
                y.round() as i32,
                w.round().max(1.0) as u32,
                h.round().max(1.0) as u32,
            ))
        } else {
            None
        };
        self.frame.set_interactive_region(region);
    }

    /// Set the interaction mode
    pub fn set_interaction_mode(&mut self, mode: InteractionMode) {
        self.interaction_mode = mode;
        self.needs_render = true;

        match mode {
            InteractionMode::Normal => {
                // Normal mode: fully transparent overlay, clicks pass through
                self.frame.set_click_through(true);
                self.frame.set_drag_enabled(true);
                self.frame.set_background_alpha(0); // Fully transparent container
                self.swap_state.cancel();
            }
            InteractionMode::Move => {
                // Move mode: semi-transparent container, dashed frame borders for alignment
                self.frame.set_click_through(false);
                self.frame.set_drag_enabled(true);
                self.frame.set_background_alpha(120); // Semi-transparent so overlay bounds are visible
                self.swap_state.cancel();
                // Drop the detect button's region; the frame sets the steppers' on its next draw
                self.frame.set_interactive_region(None);
            }
            InteractionMode::Rearrange => {
                // Rearrange mode: transparent container, clicks go to overlay for swapping
                self.frame.set_click_through(false);
                self.frame.set_drag_enabled(false);
                self.frame.set_background_alpha(0); // Fully transparent container
            }
        }

        self.refresh_interactive_region();
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Rendering
    // ─────────────────────────────────────────────────────────────────────────

    /// Render the overlay
    ///
    /// Only when something changed, except in move mode (responsive drag and resize)
    pub fn render(&mut self) {
        let now = Instant::now();

        match self.interaction_mode {
            InteractionMode::Rearrange => {
                // Only render on state change (click, data update, etc.),
                // unless a frame is pulsing and needs the clock.
                let pulsing = self.frames.iter().any(|f| f.ambiguous);
                let pulse_due = pulsing && now.duration_since(self.last_render) >= RENDER_INTERVAL;
                if !self.needs_render && !pulse_due {
                    return;
                }
            }
            InteractionMode::Normal => {
                if !self.needs_render {
                    return;
                }
            }
            InteractionMode::Move => {
                // No frame rate limit - responsive feedback during drag/resize
            }
        }

        // Clear dirty flag and update last render time
        self.needs_render = false;
        self.last_render = now;

        self.frame.begin_frame();

        // Temporarily move frames out of self so we can pass &RaidFrame while
        // also holding &mut self for drawing. No allocation — Vec header swap only.
        let frames = std::mem::take(&mut self.frames);

        for raid_frame in &frames {
            self.draw_slot(raid_frame);
        }
        if self.interaction_mode == InteractionMode::Rearrange {
            for raid_frame in &frames {
                self.draw_rearrange_slot(raid_frame);
            }
            self.draw_clear_all_button();
        }

        self.frames = frames;

        if self.interaction_mode.shows_detect_button() {
            self.render_detect_button();
        }
        self.render_detection_message();

        self.frame.end_frame();
    }

    /// Render a single player frame
    fn draw_slot(&mut self, raid_frame: &RaidFrame) {
        let bounds = self.slot_bounds(raid_frame.slot);
        let (x, y, w, h) = bounds;
        let radius = slot_radius(h);

        match self.interaction_mode {
            // Fully invisible frames: only what is drawn on them shows
            InteractionMode::Normal => {}
            // Dashed outlines for alignment, and where effects will go
            InteractionMode::Move => {
                let (line_width, dash, gap) = (1.5, 6.0, 4.0);
                let color = colors::raid_guide();
                self.frame
                    .stroke_rounded_rect_dashed(x, y, w, h, radius, line_width, color, dash, gap);
                self.draw_placeholder_effect(x, y);
                return;
            }
            InteractionMode::Rearrange => {
                let [r, g, b, _] = self.config.frame_bg_color;
                let background = Color::from_rgba8(r, g, b, REARRANGE_ALPHA);
                self.frame.fill_rounded_rect(x, y, w, h, radius, background);
            }
        }

        if !raid_frame.is_empty() {
            self.draw_effects(raid_frame, x, y);
            self.draw_role_and_class(raid_frame, bounds);
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Overlay Trait Implementation
// ─────────────────────────────────────────────────────────────────────────────

impl Overlay for RaidOverlay {
    fn update_data(&mut self, data: OverlayData) -> bool {
        if let OverlayData::Raid(raid_data) = data {
            self.set_frames(raid_data.frames);
            self.needs_render
        } else {
            false
        }
    }

    fn update_config(&mut self, config: OverlayConfigUpdate) {
        if let OverlayConfigUpdate::Raid(raid_config, _, resize) = config {
            let layout = RaidGridLayout::from_config(&raid_config);
            // Before the layout: a resize pads the new grid with the new spacing
            self.config = raid_config;
            self.set_layout(layout, resize);
            // background_alpha is owned by the interaction mode (set_interaction_mode),
            // not by config — Normal/Rearrange = 0, Move = 120 (hardcoded).
            self.needs_render = true;
        }
    }

    fn render(&mut self) {
        RaidOverlay::render(self);
    }

    fn poll_events(&mut self) -> bool {
        if !self.frame.poll_events() {
            return false;
        }

        self.poll_detection();

        // Mark dirty if window was resized/moved (affects layout calculations)
        if self.frame.take_position_dirty() {
            self.needs_render = true;
        }
        // SetSize is not reported as a position change on every backend.
        self.refresh_interactive_region();

        if let Some((px, py)) = self.frame.take_pending_click() {
            if self.interaction_mode.shows_detect_button() && self.hit_test_detect_button(px, py) {
                self.emit_detect_action();
            } else if self.interaction_mode == InteractionMode::Rearrange {
                self.handle_rearrange_click(px, py);
            }
        }

        true
    }

    fn frame(&self) -> &OverlayFrame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut OverlayFrame {
        &mut self.frame
    }

    fn set_move_mode(&mut self, enabled: bool) {
        let new_mode = if enabled {
            InteractionMode::Move
        } else {
            InteractionMode::Normal
        };
        self.set_interaction_mode(new_mode);
    }

    fn set_rearrange_mode(&mut self, enabled: bool) {
        let new_mode = if enabled {
            InteractionMode::Rearrange
        } else {
            InteractionMode::Normal
        };
        self.set_interaction_mode(new_mode);
    }

    fn request_raid_detection(&mut self) {
        self.emit_detect_action();
    }

    fn take_pending_registry_actions(&mut self) -> Vec<RaidRegistryAction> {
        std::mem::take(&mut self.pending_registry_actions)
    }

    fn needs_render(&self) -> bool {
        self.needs_render
    }

    fn invalidate(&mut self) {
        self.needs_render = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provisional_name_is_not_an_empty_frame() {
        let mut frame = RaidFrame::empty(2);
        assert!(frame.is_empty());

        frame.name = "TEST PLAYER".into();
        assert!(frame.player_id.is_none());
        assert!(!frame.is_empty());
    }

    #[test]
    fn detect_button_only_shows_in_rearrange_mode() {
        assert!(!InteractionMode::Normal.shows_detect_button());
        // Move mode is for aligning the frame; the button stays out of it.
        assert!(!InteractionMode::Move.shows_detect_button());
        assert_eq!(
            InteractionMode::Rearrange.shows_detect_button(),
            crate::capture::SUPPORTED,
            "rearrange shows the button wherever capture exists"
        );
    }
}
