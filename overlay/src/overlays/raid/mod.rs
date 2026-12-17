//! Raid Frame Overlay
//!
//! Displays a grid of player frames showing health, effects, and role icons.
//! Supports click-to-swap rearrangement of frames.

mod data;
mod detect;
mod layout;

use baras_types::RaidOverlaySettings;
use std::time::Instant;
use tiny_skia::Color;

pub use data::{PlayerRole, RaidEffect, RaidFrame, RaidFrameData};
use layout::{BASE_HEIGHT, BASE_WIDTH, fit_to_monitor, grown_size};
pub use layout::{RaidGridLayout, raid_slot_rects};

use super::{Overlay, OverlayConfigUpdate, OverlayData, RaidRegistryAction};
use crate::frame::OverlayFrame;
use crate::platform::{OverlayConfig, PlatformError};
use crate::stepper::{Stepper, StepperId};
use crate::widgets::{colors, draw_icon_veil, draw_icon_wipe};

// ─────────────────────────────────────────────────────────────────────────────
// Swap State
// ─────────────────────────────────────────────────────────────────────────────

/// State for the click-to-swap interaction
#[derive(Debug, Clone, Copy, Default)]
pub struct SwapState {
    /// Currently selected slot for swapping (first click)
    pub selected_slot: Option<u8>,
}

impl SwapState {
    /// Handle a click on a slot
    /// Returns Some((a, b)) if a swap should occur between slots a and b
    pub fn on_click(&mut self, slot: u8) -> Option<(u8, u8)> {
        match self.selected_slot {
            None => {
                // First click: select this slot
                self.selected_slot = Some(slot);
                None
            }
            Some(first) if first == slot => {
                // Clicked same slot: deselect
                self.selected_slot = None;
                None
            }
            Some(first) => {
                // Second click on different slot: perform swap
                self.selected_slot = None;
                Some((first, slot))
            }
        }
    }

    /// Cancel selection (e.g., on Escape or background click)
    pub fn cancel(&mut self) {
        self.selected_slot = None;
    }
}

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

/// Effect size bounds (in pixels before scaling)
const EFFECT_SIZE_MIN: f32 = 8.0;
const EFFECT_SIZE_MAX: f32 = 36.0;

/// Effect offset bounds, from the frame's top left corner: negative = outside the frame
const EFFECT_OFFSET_MIN: f32 = -20.0;
const EFFECT_OFFSET_MAX: f32 = 30.0;

const FRAME_SPACING_MAX: f32 = 75.0;

// ─────────────────────────────────────────────────────────────────────────────
// Raid Overlay
// ─────────────────────────────────────────────────────────────────────────────

/// Minimum interval between renders in Normal mode (10 FPS = 100ms)
/// This reduces CPU usage significantly while still providing smooth timer countdowns
const RENDER_INTERVAL: std::time::Duration = std::time::Duration::from_millis(100);

/// One breath of an ambiguous frame's border.
const AMBIGUOUS_PULSE_SECS: f32 = 1.2;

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

    fn effect_size(&self) -> f32 {
        self.config.effect_size.clamp(EFFECT_SIZE_MIN, EFFECT_SIZE_MAX)
    }

    fn effect_vertical_offset(&self) -> f32 {
        self.config
            .effect_vertical_offset
            .clamp(EFFECT_OFFSET_MIN, EFFECT_OFFSET_MAX)
    }

    fn effect_horizontal_offset(&self) -> f32 {
        self.config
            .effect_horizontal_offset
            .clamp(EFFECT_OFFSET_MIN, EFFECT_OFFSET_MAX)
    }

    fn font_size(&self) -> f32 {
        // Scale font relative to frame height for readability
        (self.frame_height() * 0.28).clamp(8.0, 16.0)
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

    /// Clear a specific frame
    pub fn clear_frame(&mut self, slot: u8) {
        if let Some(frame) = self.frames.get_mut(slot as usize) {
            // Don't allow clearing self
            if !frame.is_self {
                frame.clear();
                self.needs_render = true;
            }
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

        self.needs_render = true;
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
    /// Frame rate limiting by mode:
    /// - Normal mode: 10 FPS (100ms intervals) for effect timer countdowns
    /// - Move mode: No limit (responsive drag/resize feedback)
    /// - Rearrange mode: Only on state change (dirty flag)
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
                // Render at 10 FPS for smooth effect timer countdowns
                // Also render immediately if dirty (data update)
                if !self.needs_render && now.duration_since(self.last_render) < RENDER_INTERVAL {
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

        for frame_data in &frames {
            self.render_frame(frame_data);
        }

        // Overlay the rearrange UI if in that mode
        if self.interaction_mode == InteractionMode::Rearrange {
            for frame_data in &frames {
                self.render_rearrange_overlay(frame_data);
            }
        }

        self.frames = frames;

        if self.interaction_mode == InteractionMode::Rearrange {
            self.render_clear_all_button();
        }
        if self.interaction_mode.shows_detect_button() {
            self.render_detect_button();
        }
        self.render_detection_message();

        self.frame.end_frame();
    }

    fn render_clear_all_button(&mut self) {
        let (x, y, w, h) = self.clear_all_button_bounds();
        // Too short to hold the lettering (tiny window): hide it
        if h < w * 2.0 {
            return;
        }
        self.frame
            .fill_rounded_rect(x, y, w, h, w / 2.0, Color::from_rgba8(20, 24, 32, 150));
        self.frame.stroke_rounded_rect(
            x + 0.5,
            y + 0.5,
            w - 1.0,
            h - 1.0,
            w / 2.0 - 0.5,
            1.0,
            colors::raid_clear_button(),
        );

        // One letter per row, centered in the pill.
        let letters = ["C", "L", "E", "A", "R"];
        let row = (h - w * 0.8) / letters.len() as f32;
        let mut font = (row * 0.9).min(w * 0.7);
        while font > 6.0 && !self.fits("R", font, w - 3.0) {
            font -= 0.5;
        }
        let color = Color::from_rgba8(226, 232, 240, 230);
        for (i, letter) in letters.iter().enumerate() {
            let (text_w, _) = self.frame.measure_text(letter, font);
            let baseline = y + w * 0.4 + row * (i as f32 + 1.0) - row * 0.2;
            self.frame
                .draw_text_glowed(letter, x + (w - text_w) / 2.0, baseline, font, color);
        }
    }

    /// Render a single player frame
    fn render_frame(&mut self, raid_frame: &RaidFrame) {
        let (x, y, w, h) = self.slot_bounds(raid_frame.slot);
        let corner_radius = (h * 0.1).clamp(2.0, 6.0);

        // Draw frame background/border based on interaction mode
        match self.interaction_mode {
            InteractionMode::Normal => {
                // Normal mode: FULLY INVISIBLE frames
                // Only effects are rendered (below), nothing else
            }
            InteractionMode::Move => {
                // Move mode: transparent frames with dashed border for alignment
                // (container background is set semi-transparent in set_interaction_mode)
                self.frame.stroke_rounded_rect_dashed(
                    x,
                    y,
                    w,
                    h,
                    corner_radius,
                    1.5, // stroke width
                    colors::raid_guide(),
                    6.0, // dash length
                    4.0, // gap length
                );
            }
            InteractionMode::Rearrange => {
                // Rearrange mode: nearly transparent frame backgrounds (90% transparent = 10% opacity)
                let bg = Color::from_rgba8(
                    self.config.frame_bg_color[0],
                    self.config.frame_bg_color[1],
                    self.config.frame_bg_color[2],
                    25, // ~10% opacity (255 * 0.1)
                );
                self.frame.fill_rounded_rect(x, y, w, h, corner_radius, bg);
            }
        }

        // In move mode: render a placeholder effect on ALL frames so user can see positioning
        if self.interaction_mode == InteractionMode::Move {
            self.render_placeholder_effect(x, y);
            return;
        }

        // Empty frames: nothing more to render (no effects, no role icons)
        if raid_frame.is_empty() {
            return;
        }

        // Effect indicators (TOP-LEFT, to match SWTOR's debuff placement)
        self.render_effects(raid_frame, x, y);

        // Role & class icons (BOTTOM-LEFT, anchored to frame bottom)
        let show_role = self.config.show_role_icons;
        let show_class = self.config.show_class_icons;
        if show_role || show_class {
            self.render_role_and_class_icons(
                raid_frame.role,
                raid_frame.class_icon.as_deref(),
                x,
                y,
                h,
                show_role,
                show_class,
            );
        }
    }

    fn role_icon_size(&self) -> f32 {
        (self.frame_height() * 0.3).clamp(10.0, 20.0)
    }

    /// Width of the bottom-left role/class icon strip for a frame (0 if none)
    fn icon_strip_width(&self, raid_frame: &RaidFrame) -> f32 {
        let has_role = self.config.show_role_icons && raid_frame.role != PlayerRole::Dps;
        let has_class = self.config.show_class_icons && raid_frame.class_icon.is_some();
        let count = has_role as u8 + has_class as u8;
        if count == 0 {
            return 0.0;
        }
        3.0 + count as f32 * (self.role_icon_size() + 2.0)
    }

    /// Render role and/or class icons at the bottom-left of the frame.
    ///
    /// Icons are anchored to the frame bottom so they always render regardless
    /// of effect row size or frame spacing.
    ///
    /// Layout:
    /// - Role icon only: role glyph PNG at bottom-left
    /// - Class icon only: white class silhouette at bottom-left
    /// - Both: role glyph + class icon side by side (2px gap)
    /// - DPS has no role icon, so class icon shifts to the role icon position
    #[allow(clippy::too_many_arguments)]
    fn render_role_and_class_icons(
        &mut self,
        role: PlayerRole,
        class_icon_name: Option<&str>,
        x: f32,
        y: f32,
        h: f32,
        show_role: bool,
        show_class: bool,
    ) {
        let icon_size = self.role_icon_size();
        let icon_x = x + 3.0;
        // Anchor to frame bottom with small margin
        let icon_y = y + h - icon_size - 2.0;

        let mut cursor_x = icon_x;

        // Render role icon glyph (tank/healer only)
        if show_role && role != PlayerRole::Dps {
            let role_icon_name = match role {
                PlayerRole::Tank => "icon_tank",
                PlayerRole::Healer => "icon_heal",
                PlayerRole::Dps => unreachable!(),
            };
            if let Some(icon) = crate::class_icons::get_role_icon(role_icon_name) {
                self.frame.draw_image(
                    &icon.rgba,
                    icon.width,
                    icon.height,
                    cursor_x,
                    icon_y,
                    icon_size,
                    icon_size,
                );
                cursor_x += icon_size + 2.0; // Advance past role icon + gap
            }
        }

        // Render class icon (white silhouette with drop shadow) if enabled
        if show_class && let Some(name) = class_icon_name {
            // Check width: don't overflow the frame
            if cursor_x + icon_size <= x + self.frame_width() - 2.0
                && let Some(icon) = crate::class_icons::get_white_class_icon(name)
            {
                self.frame
                    .draw_image_with_shadow(icon, cursor_x, icon_y, icon_size, icon_size);
            }
        }
    }

    /// Render a single placeholder effect indicator in move mode
    /// Shows the user where effects will be positioned
    fn render_placeholder_effect(&mut self, x: f32, y: f32) {
        let effect_size = self.effect_size();
        let vertical_offset = self.effect_vertical_offset();
        let horizontal_offset = self.effect_horizontal_offset();
        let corner_radius = 2.0;

        // Position: same as first effect in render_effects
        let ex = x + horizontal_offset;
        let ey = y + vertical_offset;

        // Semi-transparent background with dashed border to indicate placeholder
        self.frame.fill_rounded_rect(
            ex,
            ey,
            effect_size,
            effect_size,
            corner_radius,
            colors::effect_icon_bg(),
        );

        // Dashed border to indicate it's a placeholder
        self.frame.stroke_rounded_rect_dashed(
            ex,
            ey,
            effect_size,
            effect_size,
            corner_radius,
            1.0, // stroke width
            colors::effect_icon_border(),
            3.0, // dash length
            2.0, // gap length
        );
    }

    /// Render effect indicators on the LEFT side of the frame (matches SWTOR debuff placement)
    /// Effects with duration show a fill that depletes from bottom to top as time expires.
    /// When show_effect_icons is enabled, renders icons with wipedown effect instead of colored squares.
    fn render_effects(&mut self, raid_frame: &RaidFrame, x: f32, y: f32) {
        let max_effects = self.config.max_effects_per_frame as usize;
        let effect_size = self.effect_size();
        let vertical_offset = self.effect_vertical_offset();
        let horizontal_offset = self.effect_horizontal_offset();
        let fill_opacity = self.config.effect_fill_opacity;
        let spacing = effect_size * 0.2;
        let corner_radius = 2.0;

        for (i, effect) in raid_frame.effects.iter().take(max_effects).enumerate() {
            // LEFT side positioning, growing rightward
            let ex = x + horizontal_offset + (i as f32 * (effect_size + spacing));
            let ey = y + vertical_offset;

            // Draw icon or colored square (overlay toggle AND per-effect flag)
            let has_icon = if self.config.show_effect_icons && effect.show_icon {
                if let Some(ref icon_arc) = effect.icon {
                    let (img_w, img_h, ref rgba) = **icon_arc;
                    self.frame
                        .draw_image(rgba, img_w, img_h, ex, ey, effect_size, effect_size);
                    true
                } else {
                    false
                }
            } else {
                false
            };

            if !has_icon {
                // Dark background (always visible even when fill is empty)
                self.frame
                    .fill_rounded_rect(ex, ey, effect_size, effect_size, corner_radius, colors::effect_bar_bg());

                // Calculate fill based on remaining duration
                let fill_percent = effect.fill_percent();

                if fill_percent > 0.0 {
                    // Fill depletes from bottom to top (remaining time shrinks upward)
                    // Flush with the square edges: the border stroke overlaps the
                    // outer half-pixel, so no dark gap shows between fill and outline
                    // Bottom edge snaps to the pixel grid; the top edge stays
                    // fractional so anti-aliasing shows sub-pixel depletion
                    let size_px = effect_size.round();
                    let fill_height = size_px * fill_percent;
                    let fill_y = ey.round() + size_px - fill_height;

                    // Combine per-effect alpha (from color) with config opacity
                    // This allows per-effect control while config acts as global multiplier
                    let effect_alpha = (effect.color.alpha() * 255.0) as u16;
                    let combined_alpha = ((effect_alpha * fill_opacity as u16) / 255).min(255) as u8;

                    let fill_color = Color::from_rgba8(
                        (effect.color.red() * 255.0) as u8,
                        (effect.color.green() * 255.0) as u8,
                        (effect.color.blue() * 255.0) as u8,
                        combined_alpha,
                    );

                    // Bottom corners follow the square's rounding so no fill pokes
                    // past it; the top edge stays square while partially depleted
                    let top_radius = if fill_height >= size_px { corner_radius } else { 0.0 };
                    self.frame.fill_corner_rounded_rect(
                        ex.round(),
                        fill_y,
                        size_px,
                        fill_height,
                        [top_radius, top_radius, corner_radius, corner_radius],
                        fill_color,
                    );
                }
            }

            // Wipedown (icon or colored square): dims from the top as time runs out
            if effect.duration.is_some() && effect.expires_at.is_some() {
                let dimmed = 1.0 - effect.fill_percent();
                if has_icon {
                    draw_icon_wipe(&mut self.frame, ex, ey, effect_size, dimmed);
                } else {
                    // A colored square's own fill marks the front: no line
                    draw_icon_veil(&mut self.frame, ex, ey, effect_size, dimmed);
                }
            }

            // Thin border outline for visibility; opt-in colored borders use the
            // effect's own color (full alpha) on squares so identity survives
            // fill depletion/low opacity
            let border_color = if !has_icon && self.config.effect_colored_borders {
                Color::from_rgba8(
                    (effect.color.red() * 255.0) as u8,
                    (effect.color.green() * 255.0) as u8,
                    (effect.color.blue() * 255.0) as u8,
                    255,
                )
            } else {
                colors::effect_bar_border()
            };
            self.frame
                .stroke_rounded_rect(ex, ey, effect_size, effect_size, corner_radius, 1.0, border_color);

            // Stack count if applicable (centered in the effect square)
            if effect.charges > 1 || (effect.show_single_stack && effect.charges >= 1) {
                let count = format!("{}", effect.charges);
                let stack_font = (effect_size * 0.7).max(8.0);

                // Center horizontally, position in lower portion of square
                let text_w = self.frame.measure_icon_text(&count, stack_font);
                let text_x = ex + (effect_size - text_w) / 2.0;
                let text_y = ey + effect_size * 0.78;

                // Thin outline, no plate: the squares are small and the frames already busy
                self.frame
                    .draw_icon_text_thin(&count, text_x, text_y, stack_font, colors::white());
            }
        }
    }

    /// Provisional orange, breathing between dim and full over `AMBIGUOUS_PULSE`.
    ///
    /// Slow on purpose: this is a "sort these out" hint, not an alarm.
    fn ambiguous_pulse(&self) -> Color {
        let phase = (self.pulse_since.elapsed().as_secs_f32() / AMBIGUOUS_PULSE_SECS) * std::f32::consts::TAU;
        // 0.35..1.0, so the border never disappears entirely.
        let level = 0.675 + 0.325 * phase.sin();
        let mut color = colors::raid_name_provisional();
        color.set_alpha(level);
        color
    }

    /// Render the clickable overlay for rearrange mode
    fn render_rearrange_overlay(&mut self, raid_frame: &RaidFrame) {
        let (x, y, w, h) = self.slot_bounds(raid_frame.slot);
        let is_selected = self.swap_state.selected_slot == Some(raid_frame.slot);

        // Semi-transparent clickable overlay
        let overlay_color = if is_selected {
            colors::raid_selected_slot()
        } else {
            colors::raid_empty_slot()
        };
        let corner_radius = (h * 0.1).clamp(2.0, 6.0);
        self.frame.fill_rounded_rect(x, y, w, h, corner_radius, overlay_color);

        // Border. An ambiguous frame breathes so the two or three that could
        // not be told apart stand out as a set to sort by hand.
        let (border_color, border_width) = if is_selected {
            (colors::raid_slot_text(), 2.0)
        } else if raid_frame.ambiguous {
            (self.ambiguous_pulse(), 3.0)
        } else {
            (colors::text_muted(), 2.0)
        };
        self.frame.stroke_rounded_rect(
            x + 1.0,
            y + 1.0,
            w - 2.0,
            h - 2.0,
            corner_radius - 1.0,
            border_width,
            border_color,
        );

        // Player name bottom-right (or "Empty")
        let font_size = self.font_size() * 1.1;
        let text = if raid_frame.is_empty() {
            "Empty".to_string()
        } else {
            let name_max = (w - 8.0 - self.icon_strip_width(raid_frame)).max(0.0);
            self.frame
                .truncate_to_width(&raid_frame.name, name_max, font_size, false)
        };

        let (text_w, _text_h) = self.frame.measure_text(&text, font_size);
        let text_x = x + w - text_w - 4.0;
        // Note: draw_text y is baseline
        let text_y = y + h - 4.0;

        // Orange until a name is tied to a log player, white once it is.
        let text_color = if raid_frame.is_empty() {
            colors::raid_slot_number()
        } else if raid_frame.player_id.is_some() {
            colors::raid_name_confirmed()
        } else {
            colors::raid_name_provisional()
        };
        self.frame
            .draw_text_glowed(&text, text_x, text_y, font_size, text_color);

        // A channel besides color: a name still waiting for its player to
        // appear in the log carries a "…" badge; a confirmed one carries
        // nothing, because badging the default state is noise. Ellipsis, not
        // "?": pending is waiting, a question mark reads as broken.
        if !raid_frame.is_empty() && raid_frame.player_id.is_none() {
            let label = "…";
            let label_size = font_size * 0.8;
            let (label_w, _) = self.frame.measure_text(label, label_size);
            self.frame.draw_text_glowed(
                label,
                x + w - label_w - 4.0,
                text_y - font_size,
                label_size,
                colors::raid_name_provisional(),
            );
        }

        // Clear button (×) for ALL occupied frames (including self)
        if !raid_frame.is_empty() {
            let (btn_x, btn_y, btn_size) = self.clear_button_rect(raid_frame.slot);

            self.frame
                .fill_rounded_rect(btn_x, btn_y, btn_size, btn_size, 2.0, colors::raid_clear_button());
            // Note: draw_text y is baseline
            let btn_font = btn_size * 0.7;
            let text_x = btn_x + btn_size * 0.3;
            let text_y = btn_y + btn_size * 0.75; // Baseline near bottom
            self.frame
                .draw_text_glowed("x", text_x, text_y, btn_font, colors::white());
        }
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Event Handling
    // ─────────────────────────────────────────────────────────────────────────

    /// Handle a click in rearrange mode
    /// Instead of modifying local state, we queue actions for the registry.
    fn handle_rearrange_click(&mut self, px: f32, py: f32) {
        // Per-frame clear buttons win over everything else, including the
        // Clear All pill on the same edge: a near-miss must clear one slot,
        // never the whole roster.
        if let Some(slot) = self.clear_button_slot_at(px, py) {
            self.pending_registry_actions.push(RaidRegistryAction::ClearSlot(slot));
            self.needs_render = true;
            return;
        }

        if self.hit_test_clear_all_button(px, py) {
            self.clear_all_frames();
            self.swap_state.cancel();
            self.pending_registry_actions.push(RaidRegistryAction::ClearAll);
            return;
        }

        // Then check slot selection for swapping
        if let Some(slot) = self.hit_test(px, py) {
            if let Some((a, b)) = self.swap_state.on_click(slot) {
                // Apply swap locally for immediate visual feedback
                self.swap_frames(a, b);
                // Queue swap action so the registry stays in sync
                self.pending_registry_actions.push(RaidRegistryAction::SwapSlots(a, b));
            } else {
                // Selection changed (first click or deselect same slot)
                self.needs_render = true;
            }
        } else {
            // Clicked outside any slot - deselect
            self.swap_state.cancel();
            self.needs_render = true;
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Overlay Trait Implementation
// ─────────────────────────────────────────────────────────────────────────────

impl Overlay for RaidOverlay {
    fn update_data(&mut self, data: OverlayData) -> bool {
        if let OverlayData::Raid(raid_data) = data {
            // Skip render if both old and new have no players with effects
            let old_has_effects = self.frames.iter().any(|f| !f.effects.is_empty());
            let new_has_effects = raid_data.frames.iter().any(|f| !f.effects.is_empty());
            let skip_render = !old_has_effects && !new_has_effects && self.frames.len() == raid_data.frames.len();
            self.set_frames(raid_data.frames);
            !skip_render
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
