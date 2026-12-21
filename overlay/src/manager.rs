//! Overlay window management
//!
//! Provides the OverlayWindow type which wraps platform-specific windows
//! with a high-level rendering API.
#![allow(clippy::too_many_arguments)]

use crate::outlined_text::Outline;
use crate::platform::{MonitorInfo, NativeOverlay, OverlayConfig, OverlayPlatform, PlatformError, snap};
use crate::renderer::{CornerRadii, Renderer};
use tiny_skia::Color;

/// A managed overlay window with its own renderer
pub struct OverlayWindow {
    platform: NativeOverlay,
    renderer: Renderer,
    /// Namespace this window's rect is published under for edge snapping
    snap_id: String,
    /// Last rect published, to skip unchanged updates
    published: Option<(i32, i32, u32, u32)>,
}

impl OverlayWindow {
    /// Create a new overlay window
    pub fn new(config: OverlayConfig) -> Result<Self, PlatformError> {
        let snap_id = config.namespace.clone();
        let platform = NativeOverlay::new(config)?;
        let renderer = Renderer::new();

        Ok(Self {
            platform,
            renderer,
            snap_id,
            published: None,
        })
    }

    /// Get the window width
    pub fn width(&self) -> u32 {
        self.platform.width()
    }

    /// Get the window height
    pub fn height(&self) -> u32 {
        self.platform.height()
    }

    /// Get the current X position
    pub(crate) fn x(&self) -> i32 {
        self.platform.x()
    }

    /// Get the current Y position
    pub(crate) fn y(&self) -> i32 {
        self.platform.y()
    }

    /// Check if position has changed since last check (clears the dirty flag)
    pub(crate) fn take_position_dirty(&mut self) -> bool {
        self.platform.take_position_dirty()
    }

    /// Set the window position
    pub fn set_position(&mut self, x: i32, y: i32) {
        self.platform.set_position(x, y);
    }

    /// Set the window size
    pub fn set_size(&mut self, width: u32, height: u32) {
        self.platform.set_size(width, height);
    }

    /// Enable or disable click-through mode
    pub(crate) fn set_click_through(&mut self, enabled: bool) {
        self.platform.set_click_through(enabled);
    }

    /// Keep one sub-rectangle clickable while the rest stays click-through
    pub(crate) fn set_interactive_region(&mut self, region: Option<(i32, i32, u32, u32)>) {
        self.platform.set_interactive_region(region);
    }

    /// Enable or disable window dragging when interactive
    pub(crate) fn set_drag_enabled(&mut self, enabled: bool) {
        self.platform.set_drag_enabled(enabled);
    }

    /// Check if dragging is enabled
    pub(crate) fn is_drag_enabled(&self) -> bool {
        self.platform.is_drag_enabled()
    }

    /// Take a pending click position (if any)
    pub(crate) fn take_pending_click(&mut self) -> Option<(f32, f32)> {
        self.platform.take_pending_click()
    }

    /// Whether a press in the interactive region is still held down
    pub(crate) fn is_region_press_held(&self) -> bool {
        self.platform.is_region_press_held()
    }

    /// Set the font family used for all text rendering on this window
    pub fn set_font_family(&mut self, family: &str) {
        self.renderer.set_font_family(family);
    }

    /// Clear the overlay with a color
    pub fn clear(&mut self, color: Color) {
        let width = self.platform.width();
        let height = self.platform.height();
        if let Some(buffer) = self.platform.pixel_buffer() {
            self.renderer.clear(buffer, width, height, color);
        }
    }

    /// Draw a filled rectangle
    pub(crate) fn fill_rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: Color) {
        let width = self.platform.width();
        let height = self.platform.height();
        if let Some(buffer) = self.platform.pixel_buffer() {
            self.renderer.fill_rect(buffer, width, height, x, y, w, h, color);
        }
    }

    /// Draw a filled diamond centered at (cx, cy)
    pub(crate) fn fill_diamond(&mut self, cx: f32, cy: f32, radius: f32, color: Color) {
        let width = self.platform.width();
        let height = self.platform.height();
        if let Some(buffer) = self.platform.pixel_buffer() {
            self.renderer.fill_diamond(buffer, width, height, cx, cy, radius, color);
        }
    }

    /// Draw a filled rounded rectangle
    pub(crate) fn fill_rounded_rect(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, color: Color) {
        let width = self.platform.width();
        let height = self.platform.height();
        if let Some(buffer) = self.platform.pixel_buffer() {
            self.renderer
                .fill_rounded_rect(buffer, width, height, x, y, w, h, radius, color);
        }
    }

    /// Draw a filled rectangle with independent top/bottom corner radii
    pub(crate) fn fill_corner_rounded_rect(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radii: CornerRadii,
        color: Color,
    ) {
        let width = self.platform.width();
        let height = self.platform.height();
        if let Some(buffer) = self.platform.pixel_buffer() {
            self.renderer
                .fill_corner_rounded_rect(buffer, width, height, x, y, w, h, radii, color);
        }
    }

    /// Draw a filled rounded rectangle with a linear gradient running from
    /// `grad_from` to `grad_to`, independently of the rect.
    pub(crate) fn fill_rounded_rect_gradient(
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
        let width = self.platform.width();
        let height = self.platform.height();
        if let Some(buffer) = self.platform.pixel_buffer() {
            self.renderer.fill_rounded_rect_gradient(
                buffer,
                width,
                height,
                x,
                y,
                w,
                h,
                radius,
                grad_from,
                grad_to,
                start_color,
                end_color,
            );
        }
    }

    /// Draw a rounded rectangle outline
    pub(crate) fn stroke_rounded_rect(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        stroke_width: f32,
        color: Color,
    ) {
        let width = self.platform.width();
        let height = self.platform.height();
        if let Some(buffer) = self.platform.pixel_buffer() {
            self.renderer
                .stroke_rounded_rect(buffer, width, height, x, y, w, h, radius, stroke_width, color);
        }
    }

    /// Stroke a rectangle outline with per-corner radii
    pub(crate) fn stroke_corner_rounded_rect(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radii: CornerRadii,
        stroke_width: f32,
        color: Color,
    ) {
        let width = self.platform.width();
        let height = self.platform.height();
        if let Some(buffer) = self.platform.pixel_buffer() {
            self.renderer
                .stroke_corner_rounded_rect(buffer, width, height, x, y, w, h, radii, stroke_width, color);
        }
    }

    /// Draw a dashed rounded rectangle outline
    pub(crate) fn stroke_rounded_rect_dashed(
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
        let width = self.platform.width();
        let height = self.platform.height();
        if let Some(buffer) = self.platform.pixel_buffer() {
            self.renderer.stroke_rounded_rect_dashed(
                buffer,
                width,
                height,
                x,
                y,
                w,
                h,
                radius,
                stroke_width,
                color,
                dash_length,
                gap_length,
            );
        }
    }

    /// Draw text at the specified position with bold/italic styling
    pub(crate) fn draw_text_styled(
        &mut self,
        text: &str,
        x: f32,
        y: f32,
        font_size: f32,
        color: Color,
        bold: bool,
        italic: bool,
    ) {
        let width = self.platform.width();
        let height = self.platform.height();
        if let Some(buffer) = self.platform.pixel_buffer() {
            self.renderer
                .draw_text_styled(buffer, width, height, text, x, y, font_size, color, bold, italic);
        }
    }

    /// Draw text over its dark outline
    pub(crate) fn draw_text_outlined(
        &mut self,
        text: &str,
        x: f32,
        y: f32,
        font_size: f32,
        color: Color,
        bold: bool,
        italic: bool,
        outline: Outline,
    ) {
        let width = self.platform.width();
        let height = self.platform.height();
        if let Some(buffer) = self.platform.pixel_buffer() {
            self.renderer.draw_text_outlined(
                buffer, width, height, text, x, y, font_size, color, bold, italic, outline,
            );
        }
    }

    /// Measure text dimensions
    pub fn measure_text(&mut self, text: &str, font_size: f32) -> (f32, f32) {
        self.renderer.measure_text(text, font_size)
    }

    /// Measure text dimensions with style options
    pub fn measure_text_styled(&mut self, text: &str, font_size: f32, bold: bool, italic: bool) -> (f32, f32) {
        self.renderer.measure_text_styled(text, font_size, bold, italic)
    }

    /// Draw an RGBA image at the specified position with scaling, its alpha scaled by `opacity`
    pub(crate) fn draw_image(
        &mut self,
        image_data: &[u8],
        image_width: u32,
        image_height: u32,
        dest_x: f32,
        dest_y: f32,
        dest_width: f32,
        dest_height: f32,
        opacity: u8,
    ) {
        let width = self.platform.width();
        let height = self.platform.height();
        if let Some(buffer) = self.platform.pixel_buffer() {
            self.renderer.draw_image(
                buffer,
                width,
                height,
                image_data,
                image_width,
                image_height,
                dest_x,
                dest_y,
                dest_width,
                dest_height,
                opacity,
            );
        }
    }

    /// Draw premultiplied square pixels as they are, faded by `opacity`
    pub(crate) fn draw_sprite(&mut self, sprite: &[u8], x: i32, y: i32, opacity: u8) {
        let size = (self.platform.width(), self.platform.height());
        if let Some(buffer) = self.platform.pixel_buffer() {
            self.renderer.draw_sprite(buffer, size, sprite, x, y, opacity);
        }
    }

    /// Commit the current frame to the screen
    pub(crate) fn commit(&mut self) {
        self.platform.commit();
    }

    /// Copy a rectangle of the pixels drawn so far (premultiplied RGBA), clipped to the window.
    /// Returns the clipped rectangle with its pixels.
    pub(crate) fn copy_region(&mut self, x: f32, y: f32, w: f32, h: f32) -> Option<((u32, u32, u32, u32), Vec<u8>)> {
        let (width, height) = (self.platform.width(), self.platform.height());
        let left = (x.floor().max(0.0) as u32).min(width);
        let top = (y.floor().max(0.0) as u32).min(height);
        let right = ((x + w).ceil().max(0.0) as u32).min(width);
        let bottom = ((y + h).ceil().max(0.0) as u32).min(height);
        if right <= left || bottom <= top {
            return None;
        }
        let buffer = self.platform.pixel_buffer()?;
        let stride = width as usize * 4;
        let row_bytes = (right - left) as usize * 4;
        let mut pixels = Vec::with_capacity(row_bytes * (bottom - top) as usize);
        for row in top..bottom {
            let start = row as usize * stride + left as usize * 4;
            pixels.extend_from_slice(buffer.get(start..start + row_bytes)?);
        }
        Some(((left, top, right - left, bottom - top), pixels))
    }

    /// Put back pixels taken with `copy_region`
    pub(crate) fn write_region(&mut self, (left, top, w, h): (u32, u32, u32, u32), pixels: &[u8]) {
        let stride = self.platform.width() as usize * 4;
        let row_bytes = w as usize * 4;
        let Some(buffer) = self.platform.pixel_buffer() else {
            return;
        };
        for (row, source) in pixels.chunks_exact(row_bytes).take(h as usize).enumerate() {
            let start = (top as usize + row) * stride + left as usize * 4;
            if let Some(target) = buffer.get_mut(start..start + row_bytes) {
                target.copy_from_slice(source);
            }
        }
    }

    /// Copy the final premultiplied RGBA pixels for non-window consumers.
    pub fn snapshot_rgba(&mut self) -> Option<Vec<u8>> {
        self.platform.pixel_buffer().map(|pixels| pixels.to_vec())
    }

    /// Poll for events (non-blocking)
    /// Returns false if the window should close
    pub(crate) fn poll_events(&mut self) -> bool {
        let running = self.platform.poll_events();
        let rect = (self.x(), self.y(), self.width(), self.height());
        if self.published != Some(rect) {
            snap::publish(&self.snap_id, rect.0, rect.1, rect.2, rect.3);
            self.published = Some(rect);
        }
        running
    }

    /// Check if pointer is in the resize corner
    pub(crate) fn in_resize_corner(&self) -> bool {
        self.platform.in_resize_corner()
    }

    /// Check if currently resizing
    pub(crate) fn is_resizing(&self) -> bool {
        self.platform.is_resizing()
    }

    /// Get pending resize dimensions (if resizing)
    pub fn pending_size(&self) -> Option<(u32, u32)> {
        self.platform.pending_size()
    }

    /// Check if overlay is in interactive mode (not click-through)
    pub(crate) fn is_interactive(&self) -> bool {
        self.platform.is_interactive()
    }

    /// Get the monitor that contains the overlay's current position
    pub fn current_monitor(&self) -> Option<MonitorInfo> {
        self.platform.current_monitor()
    }
}

impl Drop for OverlayWindow {
    fn drop(&mut self) {
        snap::remove(&self.snap_id);
    }
}
