//! Overlay frame abstraction
//!
//! `OverlayFrame` encapsulates the common chrome shared by all overlay types:
//! - Background and border drawn from the overlay's `FrameStyle`
//! - Interactive border when in move mode
//! - Resize indicator in the corner
//! - Scaling calculations based on window dimensions
//!
//! This allows overlay implementations to focus solely on their content rendering.

#![allow(clippy::too_many_arguments)]
use crate::manager::OverlayWindow;
use crate::name_cover::NameCover;
use crate::platform::{OverlayConfig, PlatformError, RESIZE_EDGE_SIZE};
use crate::renderer::CornerRadii;
use crate::stepper::{StepRequest, Stepper, StepperId, StepperLayout};
use crate::widgets::colors;
use crate::widgets::{darken_color, lighten_color};
use baras_types::frame_style::{FrameStyle, MAX_BORDER_GLOW, MAX_BORDER_WIDTH, MAX_CORNER_RADIUS};
use std::time::{Duration, Instant};
use tiny_skia::Color;

/// Flat margin list overlays keep inside the window border
const EDGE_MARGIN: f32 = 2.0;

/// Heavy-outline text at or above this size (px) gets a second outline ring
const HEAVY_TEXT_THICK_OUTLINE_SIZE: f32 = 14.0;

/// What 100% content is multiplied by
enum FrameScale {
    /// Set by the user; the window size only sets bounds (list overlays)
    Fixed(f32),
    /// Follows the window's size relative to a base size
    Window { base_width: f32, base_height: f32 },
}

/// A frame wrapper around an overlay window that handles common rendering
pub struct OverlayFrame {
    window: OverlayWindow,
    /// Replaces the style's opacity (overlays that draw their own background)
    alpha_override: Option<u8>,
    style: FrameStyle,
    scale: FrameScale,
    /// Shrink applied on top of the scale so content fits the window (≤ 1)
    fit: f32,
    /// Optional label shown in move mode to identify the overlay
    label: Option<String>,
    steppers: Vec<Stepper>,
    /// Measured stepper layout, kept until the labels or font change; clicks are matched against it
    stepper_layout: Option<StepperLayout>,
    /// Whether the frame set the interactive region for the steppers
    stepper_region: bool,
    /// Steppers sit bottom-center instead of bottom-left
    steppers_centered: bool,
    pending_steps: Vec<StepRequest>,
    /// A held stepper button and when it next repeats
    held_step: Option<(StepRequest, Instant)>,
    /// A stepper button was pressed or released, so its highlight needs a redraw
    stepper_dirty: bool,
    /// Names drawn this frame (only filled while the streaming mirror runs)
    name_covers: Vec<NameCover>,
}

/// A held stepper button waits this long before repeating, like a held key
const STEP_REPEAT_DELAY: Duration = Duration::from_millis(400);
const STEP_REPEAT_INTERVAL: Duration = Duration::from_millis(80);

impl OverlayFrame {
    /// A frame with a fixed scale, 100% until `set_fixed_scale`
    pub fn new(config: OverlayConfig) -> Result<Self, PlatformError> {
        Self::with_scale(config, FrameScale::Fixed(1.0))
    }

    /// A frame whose content scales with the window, 100% at the base size
    pub fn window_scaled(config: OverlayConfig, base_width: f32, base_height: f32) -> Result<Self, PlatformError> {
        Self::with_scale(
            config,
            FrameScale::Window {
                base_width,
                base_height,
            },
        )
    }

    fn with_scale(config: OverlayConfig, scale: FrameScale) -> Result<Self, PlatformError> {
        let window = OverlayWindow::new(config)?;

        Ok(Self {
            window,
            alpha_override: None,
            style: FrameStyle::default(),
            scale,
            fit: 1.0,
            label: None,
            steppers: Vec::new(),
            stepper_layout: None,
            stepper_region: false,
            steppers_centered: false,
            pending_steps: Vec::new(),
            held_step: None,
            stepper_dirty: false,
            name_covers: Vec::new(),
        })
    }

    /// Force the background alpha (0-255), ignoring the style's opacity.
    /// Forcing 0 also drops the style's border and glow: the window is meant to be invisible
    pub fn set_background_alpha(&mut self, alpha: u8) {
        self.alpha_override = Some(alpha);
    }

    /// Back to the style's own background opacity
    pub fn clear_background_alpha(&mut self) {
        self.alpha_override = None;
    }

    /// Set the background color, border and corner radius
    pub fn set_style(&mut self, style: FrameStyle) {
        self.style = style;
    }

    /// A content color with its alpha scaled by the style's content opacity
    #[inline]
    fn fade(&self, mut color: Color) -> Color {
        if self.style.content_opacity < 255 {
            color.apply_opacity(f32::from(self.style.content_opacity) / 255.0);
        }
        color
    }

    /// Set the overlay label (shown in move mode)
    pub fn set_label(&mut self, label: impl Into<String>) {
        self.label = Some(label.into());
    }

    /// Set the font family used for all text rendering on this overlay
    pub fn set_font_family(&mut self, family: &str) {
        self.window.set_font_family(family);
        self.stepper_layout = None;
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Scaling
    // ─────────────────────────────────────────────────────────────────────────

    /// The overlay's background color, before the move-mode or opacity alpha
    pub(crate) fn background_color(&self) -> [u8; 4] {
        self.style.background_color
    }

    /// Corner radius of the window background, scaled
    pub(crate) fn corner_radius(&self) -> f32 {
        self.scaled(self.style.corner_radius.clamp(0.0, MAX_CORNER_RADIUS))
    }

    /// The resolved style this frame draws with
    pub fn style(&self) -> &FrameStyle {
        &self.style
    }

    /// Color of plain overlay text
    pub fn text_color(&self) -> Color {
        let [r, g, b, a] = self.style.text_color;
        Color::from_rgba8(r, g, b, a)
    }

    /// Fill color that replaces every bar's own, if set
    pub fn bar_color(&self) -> Option<Color> {
        self.style.bar_color.map(|[r, g, b, a]| Color::from_rgba8(r, g, b, a))
    }

    /// Width and color of the outline drawn around bars, if any
    pub fn bar_outline(&self) -> Option<(f32, Color)> {
        let width = self.style.bar_outline.clamp(0.0, MAX_BORDER_WIDTH);
        let [r, g, b, a] = self.style.border_color;
        (width > 0.0).then(|| (width, Color::from_rgba8(r, g, b, a)))
    }

    /// Corner radius of bars inside the overlay, at base size (unscaled)
    pub fn element_radius(&self) -> f32 {
        self.style.element_radius.clamp(0.0, MAX_CORNER_RADIUS)
    }

    /// Unscaled gap between the window edge and list content, clear of the border
    pub fn edge_margin(&self) -> f32 {
        EDGE_MARGIN + self.style.border_width.clamp(0.0, MAX_BORDER_WIDTH)
    }

    /// Set a list overlay's scale
    pub fn set_fixed_scale(&mut self, scale: f32) {
        self.scale = FrameScale::Fixed(scale);
        self.set_steppers(vec![Stepper {
            id: StepperId::Scale,
            label: format!("{:.0}%", scale * 100.0),
        }]);
    }

    /// Put the steppers at the bottom center, keeping the corners free
    pub fn set_steppers_centered(&mut self, centered: bool) {
        self.steppers_centered = centered;
        self.stepper_layout = None;
    }

    /// Replace the move-mode steppers
    pub fn set_steppers(&mut self, steppers: Vec<Stepper>) {
        self.steppers = steppers;
        self.stepper_layout = None;
    }

    /// Whether a stepper press or release needs a redraw (clears the flag)
    pub fn take_stepper_dirty(&mut self) -> bool {
        std::mem::take(&mut self.stepper_dirty)
    }

    /// Stepper clicks since the last call
    pub fn take_pending_steps(&mut self) -> Vec<StepRequest> {
        std::mem::take(&mut self.pending_steps)
    }

    /// Shrink every scaled value by `fit` (1.0 = none) until set again
    pub fn set_fit(&mut self, fit: f32) {
        self.fit = fit;
    }

    /// The fixed scale times the fit shrink, or the geometric mean of the
    /// window's width and height ratios vs the base size
    pub fn scale_factor(&self) -> f32 {
        match self.scale {
            FrameScale::Fixed(scale) => scale * self.fit,
            FrameScale::Window {
                base_width,
                base_height,
            } => {
                let width_ratio = self.window.width() as f32 / base_width;
                let height_ratio = self.window.height() as f32 / base_height;
                (width_ratio * height_ratio).sqrt()
            }
        }
    }

    /// Scale a base value by the current scale factor
    #[inline]
    pub fn scaled(&self, base_value: f32) -> f32 {
        base_value * self.scale_factor()
    }

    pub fn cover_name(&mut self, cover: NameCover) {
        self.name_covers.push(cover);
    }

    pub fn name_covers(&self) -> &[NameCover] {
        &self.name_covers
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Frame rendering
    // ─────────────────────────────────────────────────────────────────────────

    /// Begin a new frame: clear and draw background + border
    ///
    /// Call this at the start of render(), then draw your content,
    /// then call `end_frame()`.
    pub fn begin_frame(&mut self) {
        let height = self.window.height() as f32;
        self.begin_frame_with_content_height(height);
    }

    /// Begin a new frame with the background around the content, or over the
    /// full window when not `dynamic`
    pub fn begin_content(&mut self, dynamic: bool, content_y: f32, content_height: f32) {
        if dynamic {
            self.begin_frame_with_content_rect(content_y, content_height);
        } else {
            self.begin_frame();
        }
    }

    /// Begin a new frame with the background sized to the given content height
    /// instead of the full window height.
    ///
    /// Use this when the overlay knows its actual content height and wants the
    /// background to only cover the content area. The rest of the window remains
    /// fully transparent, giving the visual effect of auto-sizing without
    /// actually resizing the window.
    ///
    /// In move mode, the background always covers the full window so the user
    /// can see the true window bounds for dragging/resizing.
    pub fn begin_frame_with_content_height(&mut self, content_height: f32) {
        self.begin_frame_with_content_rect(0.0, content_height);
    }

    /// Begin a new frame with the background positioned at a specific Y offset
    /// and sized to the given content height.
    ///
    /// This is useful when content is rendered at a non-zero Y position (e.g.
    /// "stack from bottom" in the metrics overlay) and the dynamic background
    /// needs to align with where the content actually appears.
    ///
    /// In move mode, the background always covers the full window so the user
    /// can see the true window bounds for dragging/resizing.
    pub fn begin_frame_with_content_rect(&mut self, content_y: f32, content_height: f32) {
        let width = self.window.width() as f32;
        let height = self.window.height() as f32;
        let style = self.style;
        let corner_radius = self.corner_radius();
        let in_move_mode = self.window.is_interactive() && self.window.is_drag_enabled();
        let edged = !in_move_mode && self.alpha_override != Some(0);

        // Clear with transparent
        self.window.clear(colors::transparent());
        self.name_covers.clear();

        // Calculate background alpha
        // In move mode: use 20% of normal alpha, but always at least 20% visible for draggability
        let alpha = self.alpha_override.unwrap_or(style.opacity);
        let alpha = if in_move_mode {
            (alpha as f32 * 0.20).round().max(51.0) as u8
        } else {
            alpha
        };

        // Draw background if there's any alpha to show
        // In move mode: always fill the full window so the user can see the bounds
        // In normal mode: only fill to the content height at the content position
        let (bg_y, bg_height) = if in_move_mode {
            (0.0, height)
        } else {
            (content_y, content_height.min(height - content_y))
        };
        if alpha > 0 {
            let [r, g, b, _] = style.background_color;
            let bg_color = Color::from_rgba8(r, g, b, alpha);
            let shade = style.background_gradient.clamp(0.0, 1.0);
            if shade > 0.0 {
                self.window.fill_rounded_rect_gradient(
                    0.0,
                    bg_y,
                    width,
                    bg_height,
                    corner_radius,
                    (0.0, bg_y),
                    (0.0, bg_y + bg_height),
                    lighten_color(bg_color, shade * 0.3),
                    darken_color(bg_color, shade * 0.6),
                );
            } else {
                self.window
                    .fill_rounded_rect(0.0, bg_y, width, bg_height, corner_radius, bg_color);
            }
        }

        // User border follows the background rect; move mode draws its own below
        let border = style.border_width.clamp(0.0, MAX_BORDER_WIDTH);
        if edged && border > 0.0 && bg_height > border * 2.0 {
            let [r, g, b, a] = style.border_color;
            let inset = border / 2.0;
            self.window.stroke_rounded_rect(
                inset,
                bg_y + inset,
                width - border,
                bg_height - border,
                (corner_radius - inset).max(0.0),
                border,
                Color::from_rgba8(r, g, b, a),
            );
        }

        // Glow fading inward from the border, one pixel ring at a time
        let glow = style.border_glow.clamp(0.0, MAX_BORDER_GLOW).round() as u32;
        if edged && glow > 0 {
            let [r, g, b, a] = style.border_color;
            for i in 0..glow {
                let falloff = 1.0 - i as f32 / glow as f32;
                let ring_alpha = (f32::from(a) * 0.35 * falloff * falloff).round() as u8;
                let inset = border + i as f32 + 0.5;
                if ring_alpha == 0 || bg_height <= inset * 2.0 {
                    break;
                }
                self.window.stroke_rounded_rect(
                    inset,
                    bg_y + inset,
                    width - inset * 2.0,
                    bg_height - inset * 2.0,
                    (corner_radius - inset).max(0.0),
                    1.0,
                    Color::from_rgba8(r, g, b, ring_alpha),
                );
            }
        }

        // Draw border only in move mode (interactive AND drag enabled)
        // Rearrange mode is interactive but drag disabled - no border
        if in_move_mode {
            self.window.stroke_rounded_rect(
                1.0,
                1.0,
                width - 2.0,
                height - 2.0,
                (corner_radius - 1.0).max(0.0),
                2.0,
                colors::frame_border(),
            );

            // Draw overlay label centered in move mode
            if let Some(label) = self.label.clone() {
                let font_size = self.scaled(12.0).max(10.0);
                let label_color = Color::from_rgba8(180, 180, 180, 200);
                let (text_width, text_height) = self.window.measure_text(&label, font_size);
                let x = (width - text_width) / 2.0;
                let y = (height + text_height) / 2.0; // baseline-centered
                self.draw_text_glowed(&label, x, y, font_size, label_color);
            }
        }
    }

    /// End the frame: draw resize indicator and commit
    ///
    /// Call this after drawing your content.
    pub fn end_frame(&mut self) {
        self.draw_move_mode_steppers();
        self.draw_resize_indicator();
        self.window.commit();
    }

    /// Draw the steppers and make their area clickable, if they fit in the window
    fn draw_move_mode_steppers(&mut self) {
        if !self.is_in_move_mode() || self.steppers.is_empty() {
            self.clear_stepper_region();
            return;
        }
        let steppers = std::mem::take(&mut self.steppers);
        let edge = RESIZE_EDGE_SIZE as f32;
        // Flush with the bottom edge: the panel's region wins over the resize band beneath it
        let bottom = self.height() as f32;
        let center = self.steppers_centered.then(|| self.width() as f32 / 2.0);
        let layout = match self.stepper_layout.take() {
            Some(l) if l.bottom == bottom && l.center == center => l,
            Some(l) => StepperLayout::new(&l.label_widths, bottom, center),
            None => self.measure_stepper_layout(&steppers, bottom, center),
        };
        let b = layout.bounds;
        if layout.fits(self.width() as f32 - edge) {
            // Controls, not content: drawn at full opacity
            let content_opacity = std::mem::replace(&mut self.style.content_opacity, 255);
            self.draw_steppers(&steppers, &layout, self.held_step.map(|(step, _)| step));
            self.style.content_opacity = content_opacity;
            self.set_interactive_region(Some((b.x as i32, b.y as i32, b.w.ceil() as u32, b.h.ceil() as u32)));
            self.stepper_region = true;
        } else {
            self.clear_stepper_region();
        }
        self.stepper_layout = Some(layout);
        self.steppers = steppers;
    }

    /// Only clear a region the frame set
    fn clear_stepper_region(&mut self) {
        if std::mem::take(&mut self.stepper_region) {
            self.set_interactive_region(None);
        }
    }

    /// Draw the resize grip indicator in the bottom-right corner
    /// Only shown in move mode (interactive AND drag enabled)
    fn draw_resize_indicator(&mut self) {
        // Only show resize grip in move mode, not rearrange mode
        if !self.window.is_drag_enabled() {
            return;
        }
        if !self.window.in_resize_corner() && !self.window.is_interactive() {
            return;
        }

        let width = self.window.width() as f32;
        let height = self.window.height() as f32;
        let indicator_size = self.scaled(16.0).max(16.0);

        let highlight = if self.window.is_resizing() {
            colors::white()
        } else {
            colors::resize_indicator()
        };

        // Draw filled triangle in bottom-right corner using scanlines
        // Triangle goes from top-right to bottom-left to bottom-right
        let num_lines = indicator_size as i32;
        for i in 0..num_lines {
            let line_width = (i + 1) as f32;
            let y = height - indicator_size + i as f32;
            let x = width - line_width;
            self.window.fill_rect(x, y, line_width, 1.0, highlight);
        }
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Drawing helpers (delegate to window)
    // ─────────────────────────────────────────────────────────────────────────

    /// Draw text with bold/italic styling
    pub fn draw_text_styled(
        &mut self,
        text: &str,
        x: f32,
        y: f32,
        font_size: f32,
        color: Color,
        bold: bool,
        italic: bool,
    ) {
        self.window.draw_text_styled(text, x, y, font_size, color, bold, italic);
    }

    /// Draw styled text with a full surrounding dark glow for readability.
    /// Renders text at all 8 cardinal/diagonal offsets in shadow color, then the real text on top.
    pub fn draw_text_with_glow(
        &mut self,
        text: &str,
        x: f32,
        y: f32,
        font_size: f32,
        color: Color,
        bold: bool,
        italic: bool,
    ) {
        self.draw_text_outlined(text, x, y, font_size, color, bold, italic, colors::text_shadow(), 1);
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Heavy outline: text over icons or floating over the game world
    // ─────────────────────────────────────────────────────────────────────────

    /// Text with a near-opaque outline that gains a second ring at larger
    /// sizes, for text with no solid backing (over icons, or over the game
    /// when the background is transparent). Doesn't change layout; the outline
    /// fades with the text's own alpha. `x`/`y` are left and baseline
    pub fn draw_text_heavy(&mut self, text: &str, x: f32, y: f32, font_size: f32, color: Color, bold: bool) {
        let rings = if font_size >= HEAVY_TEXT_THICK_OUTLINE_SIZE {
            2
        } else {
            1
        };
        self.draw_text_heavy_rings(text, x, y, font_size, color, bold, rings);
    }

    fn draw_text_heavy_rings(
        &mut self,
        text: &str,
        x: f32,
        y: f32,
        font_size: f32,
        color: Color,
        bold: bool,
        rings: u8,
    ) {
        let mut shadow = colors::text_outline_heavy();
        shadow.apply_opacity(color.alpha());
        self.draw_text_outlined(text, x, y, font_size, color, bold, false, shadow, rings);
    }

    /// Width of icon text, which is drawn bold
    pub fn measure_icon_text(&mut self, text: &str, font_size: f32) -> f32 {
        self.measure_text_styled(text, font_size, true, false).0
    }

    /// Text over an icon (countdowns, stacks, charges): bold with the heavy outline
    pub fn draw_icon_text(&mut self, text: &str, x: f32, y: f32, font_size: f32, color: Color) {
        self.draw_text_heavy(text, x, y, font_size, color, true);
    }

    /// `draw_icon_text` with a single outline ring at any size, for dense
    /// layouts of small squares (raid frames) where a thick halo adds clutter
    pub fn draw_icon_text_thin(&mut self, text: &str, x: f32, y: f32, font_size: f32, color: Color) {
        self.draw_text_heavy_rings(text, x, y, font_size, color, true, 1);
    }

    /// Dark ring just outside an icon so it stands out on bright game scenes,
    /// matching the heavy text outline. Leaves room for the icon's own inner
    /// border. `radius` is the icon's corner radius; `alpha` fades the ring (0-1)
    pub fn stroke_icon_outline(&mut self, x: f32, y: f32, size: f32, radius: f32, alpha: f32) {
        let ring = (size / 16.0).max(1.0);
        let mut color = colors::text_outline_heavy();
        color.apply_opacity(alpha);
        let half = ring / 2.0;
        self.stroke_rounded_rect(x - half, y - half, size + ring, size + ring, radius + half, ring, color);
    }

    /// Icon text on a dark rounded plate, for corner counts (stacks, charges,
    /// budgets) that must read on any icon. Same position arguments as `draw_icon_text`
    pub fn draw_icon_badge(&mut self, text: &str, x: f32, y: f32, font_size: f32, color: Color) {
        let width = self.measure_icon_text(text, font_size);
        // Digits sit on the baseline with no descenders: the plate covers cap height
        let cap = font_size * 0.75;
        let pad = (font_size * 0.15).max(1.0);
        self.fill_rounded_rect(
            x - pad,
            y - cap - pad,
            width + pad * 2.0,
            cap + pad * 2.0,
            pad,
            colors::icon_badge_bg(),
        );
        self.draw_icon_text(text, x, y, font_size, color);
    }

    /// Text drawn over copies of itself in `shadow_color`, offset in all 8
    /// directions at 1..=`rings` pixels
    fn draw_text_outlined(
        &mut self,
        text: &str,
        x: f32,
        y: f32,
        font_size: f32,
        color: Color,
        bold: bool,
        italic: bool,
        shadow_color: Color,
        rings: u8,
    ) {
        for ring in 1..=rings {
            let d = f32::from(ring);
            for (dx, dy) in [
                (-d, -d),
                (0.0, -d),
                (d, -d),
                (-d, 0.0),
                (d, 0.0),
                (-d, d),
                (0.0, d),
                (d, d),
            ] {
                self.draw_text_styled(text, x + dx, y + dy, font_size, shadow_color, bold, italic);
            }
        }
        self.draw_text_styled(text, x, y, font_size, color, bold, italic);
    }

    /// Draw text with a full surrounding dark glow (non-styled convenience method).
    pub fn draw_text_glowed(&mut self, text: &str, x: f32, y: f32, font_size: f32, color: Color) {
        self.draw_text_with_glow(text, x, y, font_size, color, false, false);
    }

    /// Measure text dimensions
    pub fn measure_text(&mut self, text: &str, font_size: f32) -> (f32, f32) {
        self.window.measure_text(text, font_size)
    }

    /// Measure text dimensions with style options
    pub fn measure_text_styled(&mut self, text: &str, font_size: f32, bold: bool, italic: bool) -> (f32, f32) {
        self.window.measure_text_styled(text, font_size, bold, italic)
    }

    /// Truncate `text` with "…" so it fits `max_width`, measured in the same
    /// weight it will be drawn with. Returns an empty string if not even the
    /// ellipsis fits.
    pub fn truncate_to_width(&mut self, text: &str, max_width: f32, font_size: f32, bold: bool) -> String {
        if self.measure_text_styled(text, font_size, bold, false).0 <= max_width {
            return text.to_string();
        }
        let chars: Vec<char> = text.chars().collect();
        let mut buf = String::with_capacity(text.len() + 3);
        // Binary search the longest prefix that fits with the ellipsis appended
        let (mut lo, mut hi) = (0usize, chars.len().saturating_sub(1));
        while lo < hi {
            let mid = (lo + hi).div_ceil(2);
            buf.clear();
            buf.extend(&chars[..mid]);
            buf.push('…');
            if self.measure_text_styled(&buf, font_size, bold, false).0 <= max_width {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        buf.clear();
        buf.extend(&chars[..lo]);
        buf.truncate(buf.trim_end().len());
        buf.push('…');
        if lo == 0 && self.measure_text_styled(&buf, font_size, bold, false).0 > max_width {
            buf.clear();
        }
        buf
    }

    /// Draw an RGBA image at the specified position with scaling
    pub fn draw_image(
        &mut self,
        image_data: &[u8],
        image_width: u32,
        image_height: u32,
        dest_x: f32,
        dest_y: f32,
        dest_width: f32,
        dest_height: f32,
    ) {
        self.window.draw_image(
            image_data,
            image_width,
            image_height,
            dest_x,
            dest_y,
            dest_width,
            dest_height,
            self.style.content_opacity,
        );
    }

    /// Draw an RGBA image with a full surrounding shadow outline for visibility.
    /// Renders dark semi-transparent copies at all 8 cardinal/diagonal offsets,
    /// then the original image on top — similar to SWTOR's icon shadow style.
    pub fn draw_image_with_shadow(
        &mut self,
        icon: &'static crate::class_icons::ClassIcon,
        dest_x: f32,
        dest_y: f32,
        dest_width: f32,
        dest_height: f32,
    ) {
        let (image_data, image_width, image_height) = (&icon.rgba, icon.width, icon.height);
        let shadow = &crate::class_icons::shadow_of(icon).rgba;

        // Draw shadow at all 8 surrounding offsets for a full 1px outline
        let d = 1.0_f32;
        for &(dx, dy) in &[
            (-d, -d),
            (0.0, -d),
            (d, -d),
            (-d, 0.0),
            (d, 0.0),
            (-d, d),
            (0.0, d),
            (d, d),
        ] {
            self.draw_image(
                shadow,
                image_width,
                image_height,
                dest_x + dx,
                dest_y + dy,
                dest_width,
                dest_height,
            );
        }

        // Draw the actual image on top
        self.draw_image(
            image_data,
            image_width,
            image_height,
            dest_x,
            dest_y,
            dest_width,
            dest_height,
        );
    }

    /// Draw a filled rectangle
    pub fn fill_rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: Color) {
        self.window.fill_rect(x, y, w, h, self.fade(color));
    }

    /// Draw a filled diamond centered at (cx, cy)
    pub fn fill_diamond(&mut self, cx: f32, cy: f32, radius: f32, color: Color) {
        self.window.fill_diamond(cx, cy, radius, self.fade(color));
    }

    /// Draw a filled rounded rectangle
    pub fn fill_rounded_rect(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, color: Color) {
        self.window.fill_rounded_rect(x, y, w, h, radius, self.fade(color));
    }

    /// Draw a filled rectangle with per-corner radii
    pub fn fill_corner_rounded_rect(&mut self, x: f32, y: f32, w: f32, h: f32, radii: CornerRadii, color: Color) {
        self.window
            .fill_corner_rounded_rect(x, y, w, h, radii, self.fade(color));
    }

    /// Draw a filled rounded rectangle with a linear gradient fading
    /// `start_color` to `end_color` from `grad_from` to `grad_to`, which are
    /// independent of the rect bounds.
    pub fn fill_rounded_rect_gradient(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        grad_from: (f32, f32),
        grad_to: (f32, f32),
        start_color: Color,
        end_color: Color,
    ) {
        let (start_color, end_color) = (self.fade(start_color), self.fade(end_color));
        self.window
            .fill_rounded_rect_gradient(x, y, w, h, radius, grad_from, grad_to, start_color, end_color);
    }

    /// Draw a rounded rectangle outline
    pub fn stroke_rounded_rect(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        stroke_width: f32,
        color: Color,
    ) {
        self.window
            .stroke_rounded_rect(x, y, w, h, radius, stroke_width, self.fade(color));
    }

    /// Stroke a rectangle outline with per-corner radii
    pub fn stroke_corner_rounded_rect(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radii: CornerRadii,
        stroke_width: f32,
        color: Color,
    ) {
        self.window
            .stroke_corner_rounded_rect(x, y, w, h, radii, stroke_width, self.fade(color));
    }

    /// Stroke an open folder-tab outline (rounded top + sides, open bottom)
    pub fn stroke_tab_outline(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, stroke_width: f32, color: Color) {
        self.window
            .stroke_tab_outline(x, y, w, h, radius, stroke_width, self.fade(color));
    }

    /// Draw a dashed rounded rectangle outline (useful for alignment guides)
    pub fn stroke_rounded_rect_dashed(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        stroke_width: f32,
        color: Color,
        dash_length: f32,
        gap_length: f32,
    ) {
        self.window
            .stroke_rounded_rect_dashed(x, y, w, h, radius, stroke_width, color, dash_length, gap_length);
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Window access
    // ─────────────────────────────────────────────────────────────────────────

    /// Get immutable access to the underlying window
    pub fn window(&self) -> &OverlayWindow {
        &self.window
    }

    /// Get mutable access to the underlying window
    pub fn window_mut(&mut self) -> &mut OverlayWindow {
        &mut self.window
    }

    /// Get the window width
    pub fn width(&self) -> u32 {
        self.window.width()
    }

    /// Get the window height
    pub fn height(&self) -> u32 {
        self.window.height()
    }

    /// Get the current X position
    pub fn x(&self) -> i32 {
        self.window.x()
    }

    /// Get the current Y position
    pub fn y(&self) -> i32 {
        self.window.y()
    }

    /// Poll for events (non-blocking), returns false if should close
    pub fn poll_events(&mut self) -> bool {
        let open = self.window.poll_events();
        let now = Instant::now();
        if self.is_in_move_mode()
            && self.stepper_region
            && let Some((x, y)) = self.take_pending_click()
            && let Some(layout) = &self.stepper_layout
            && let Some(step) = layout.hit(&self.steppers, x, y)
        {
            self.pending_steps.push(step);
            self.held_step = Some((step, now + STEP_REPEAT_DELAY));
            self.stepper_dirty = true;
        } else if let Some((step, next)) = self.held_step {
            if !self.is_in_move_mode() || !self.window.is_region_press_held() {
                self.held_step = None;
                self.stepper_dirty = true;
            } else if now >= next {
                // One step per poll: a stalled loop doesn't burst on resume
                self.pending_steps.push(step);
                self.held_step = Some((step, now + STEP_REPEAT_INTERVAL));
            }
        }
        open
    }

    /// Check if position/size changed since last check
    pub fn take_position_dirty(&mut self) -> bool {
        self.window.take_position_dirty()
    }

    /// Check if currently in interactive mode (move mode)
    pub fn is_interactive(&self) -> bool {
        self.window.is_interactive()
    }

    /// Check if in move mode (interactive AND drag enabled)
    /// This is the state where overlays show preview content and can be repositioned
    pub fn is_in_move_mode(&self) -> bool {
        self.window.is_interactive() && self.window.is_drag_enabled()
    }

    /// Check if pointer is in the resize corner
    pub fn in_resize_corner(&self) -> bool {
        self.window.in_resize_corner()
    }

    /// Check if currently resizing
    pub fn is_resizing(&self) -> bool {
        self.window.is_resizing()
    }

    /// Enable or disable click-through mode
    pub fn set_click_through(&mut self, enabled: bool) {
        // Don't wait for the next draw: a region left on a click-through window swallows game clicks
        if enabled {
            self.clear_stepper_region();
        }
        self.window.set_click_through(enabled);
    }

    /// Keep one sub-rectangle clickable while the rest stays click-through
    pub fn set_interactive_region(&mut self, region: Option<(i32, i32, u32, u32)>) {
        self.window.set_interactive_region(region);
    }

    /// Enable or disable window dragging when interactive
    pub fn set_drag_enabled(&mut self, enabled: bool) {
        self.window.set_drag_enabled(enabled);
    }

    /// Check if dragging is enabled
    pub fn is_drag_enabled(&self) -> bool {
        self.window.is_drag_enabled()
    }

    /// Take a pending click position (if any)
    pub fn take_pending_click(&mut self) -> Option<(f32, f32)> {
        self.window.take_pending_click()
    }

    /// Set the window position
    pub fn set_position(&mut self, x: i32, y: i32) {
        self.window.set_position(x, y);
    }

    /// Set the window size
    pub fn set_size(&mut self, width: u32, height: u32) {
        self.window.set_size(width, height);
    }
}
