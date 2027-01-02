#![allow(clippy::too_many_arguments)]

use crate::outlined_text::Outline;
use crate::platform::{Home, MonitorInfo, NativeOverlay, OverlayConfig, OverlayPlatform, PlatformError, snap};
use crate::renderer::{CornerRadii, Renderer};
use tiny_skia::Color;

pub struct OverlayWindow {
    platform: NativeOverlay,
    renderer: Renderer,
    /// Namespace this window's rect is published under for edge snapping
    snap_id: String,
    /// Last rect published, to skip unchanged updates
    published: Option<(i32, i32, u32, u32)>,
}

impl OverlayWindow {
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

    pub fn width(&self) -> u32 {
        self.platform.width()
    }

    pub fn height(&self) -> u32 {
        self.platform.height()
    }

    pub(crate) fn x(&self) -> i32 {
        self.platform.x()
    }

    pub(crate) fn y(&self) -> i32 {
        self.platform.y()
    }

    pub(crate) fn take_position_dirty(&mut self) -> bool {
        self.platform.take_position_dirty()
    }

    pub fn set_position(&mut self, x: i32, y: i32) {
        self.platform.set_position(x, y);
    }

    pub fn set_size(&mut self, width: u32, height: u32) {
        self.platform.set_size(width, height);
    }

    pub(crate) fn set_click_through(&mut self, enabled: bool) {
        self.platform.set_click_through(enabled);
    }

    pub(crate) fn set_interactive_region(&mut self, region: Option<(i32, i32, u32, u32)>) {
        self.platform.set_interactive_region(region);
    }

    pub(crate) fn set_drag_enabled(&mut self, enabled: bool) {
        self.platform.set_drag_enabled(enabled);
    }

    pub(crate) fn is_drag_enabled(&self) -> bool {
        self.platform.is_drag_enabled()
    }

    pub(crate) fn take_pending_click(&mut self) -> Option<(f32, f32)> {
        self.platform.take_pending_click()
    }

    pub(crate) fn is_region_press_held(&self) -> bool {
        self.platform.is_region_press_held()
    }

    pub fn set_font_family(&mut self, family: &str) {
        self.renderer.set_font_family(family);
    }

    /// Pixels per point: everything here is in points, only the buffer is in pixels
    pub(crate) fn scale(&self) -> f32 {
        self.platform.scale()
    }

    pub fn pixel_size(&self) -> (u32, u32) {
        self.platform.pixel_size()
    }

    /// The window needs a new frame even if nothing in it changed
    pub fn take_redraw(&mut self) -> bool {
        self.platform.take_redraw()
    }

    /// Hands out the buffer, its size in pixels and the scale
    fn draw(&mut self, draw: impl FnOnce(&mut Renderer, &mut [u8], u32, u32, f32)) {
        let (width, height) = self.platform.pixel_size();
        let scale = self.platform.scale();
        if let Some(buffer) = self.platform.pixel_buffer() {
            draw(&mut self.renderer, buffer, width, height, scale);
        }
    }

    pub fn clear(&mut self, color: Color) {
        self.draw(|r, buffer, width, height, _| r.clear(buffer, width, height, color));
    }

    pub(crate) fn fill_rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: Color) {
        self.draw(|r, buffer, width, height, s| {
            r.fill_rect(buffer, width, height, x * s, y * s, w * s, h * s, color);
        });
    }

    pub(crate) fn fill_diamond(&mut self, cx: f32, cy: f32, radius: f32, color: Color) {
        self.draw(|r, buffer, width, height, s| {
            r.fill_diamond(buffer, width, height, cx * s, cy * s, radius * s, color);
        });
    }

    pub(crate) fn fill_rounded_rect(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, color: Color) {
        self.draw(|r, buffer, width, height, s| {
            r.fill_rounded_rect(buffer, width, height, x * s, y * s, w * s, h * s, radius * s, color);
        });
    }

    pub(crate) fn fill_corner_rounded_rect(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radii: CornerRadii,
        color: Color,
    ) {
        self.draw(|r, buffer, width, height, s| {
            let radii = radii.map(|radius| radius * s);
            r.fill_corner_rounded_rect(buffer, width, height, x * s, y * s, w * s, h * s, radii, color);
        });
    }

    /// Gradient runs `grad_from` to `grad_to`, independently of the rect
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
        self.draw(|r, buffer, width, height, s| {
            r.fill_rounded_rect_gradient(
                buffer,
                width,
                height,
                x * s,
                y * s,
                w * s,
                h * s,
                radius * s,
                (grad_from.0 * s, grad_from.1 * s),
                (grad_to.0 * s, grad_to.1 * s),
                start_color,
                end_color,
            );
        });
    }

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
        self.stroke_corner_rounded_rect(x, y, w, h, [radius; 4], stroke_width, color);
    }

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
        self.draw(|r, buffer, width, height, s| {
            let radii = radii.map(|radius| radius * s);
            r.stroke_corner_rounded_rect(
                buffer,
                width,
                height,
                x * s,
                y * s,
                w * s,
                h * s,
                radii,
                stroke_width * s,
                color,
            );
        });
    }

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
        self.draw(|r, buffer, width, height, s| {
            r.stroke_rounded_rect_dashed(
                buffer,
                width,
                height,
                x * s,
                y * s,
                w * s,
                h * s,
                radius * s,
                stroke_width * s,
                color,
                dash_length * s,
                gap_length * s,
            );
        });
    }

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
        self.draw(|r, buffer, width, height, s| {
            r.draw_text_styled(
                buffer,
                width,
                height,
                s,
                text,
                x * s,
                y * s,
                font_size,
                color,
                bold,
                italic,
            );
        });
    }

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
        self.draw(|r, buffer, width, height, s| {
            r.draw_text_outlined(
                buffer,
                width,
                height,
                s,
                text,
                x * s,
                y * s,
                font_size,
                color,
                bold,
                italic,
                outline,
            );
        });
    }

    pub fn measure_text(&mut self, text: &str, font_size: f32) -> (f32, f32) {
        self.renderer.measure_text(text, font_size)
    }

    pub fn measure_text_styled(&mut self, text: &str, font_size: f32, bold: bool, italic: bool) -> (f32, f32) {
        self.renderer.measure_text_styled(text, font_size, bold, italic)
    }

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
        self.draw(|r, buffer, width, height, s| {
            r.draw_image(
                buffer,
                width,
                height,
                image_data,
                image_width,
                image_height,
                dest_x * s,
                dest_y * s,
                dest_width * s,
                dest_height * s,
                opacity,
            );
        });
    }

    /// Premultiplied, drawn as is at `(x, y)` in pixels
    pub(crate) fn draw_sprite(&mut self, sprite: &[u8], x: i32, y: i32, opacity: u8) {
        self.draw(|r, buffer, width, height, _| r.draw_sprite(buffer, (width, height), sprite, x, y, opacity));
    }

    pub(crate) fn commit(&mut self) {
        self.platform.commit();
    }

    /// Premultiplied RGBA, clipped to the window; returns the clipped rect, in pixels, with its contents
    pub(crate) fn copy_region(&mut self, x: f32, y: f32, w: f32, h: f32) -> Option<((u32, u32, u32, u32), Vec<u8>)> {
        let (width, height) = self.platform.pixel_size();
        let [x, y, w, h] = [x, y, w, h].map(|v| v * self.platform.scale());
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
        let stride = self.platform.pixel_size().0 as usize * 4;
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

    pub(crate) fn poll_events(&mut self) -> bool {
        let running = self.platform.poll_events();
        let rect = (self.x(), self.y(), self.width(), self.height());
        if self.published != Some(rect) {
            snap::publish(&self.snap_id, rect.0, rect.1, rect.2, rect.3);
            self.published = Some(rect);
        }
        running
    }

    pub(crate) fn in_resize_corner(&self) -> bool {
        self.platform.in_resize_corner()
    }

    pub(crate) fn is_resizing(&self) -> bool {
        self.platform.is_resizing()
    }

    pub fn pending_size(&self) -> Option<(u32, u32)> {
        self.platform.pending_size()
    }

    pub(crate) fn is_interactive(&self) -> bool {
        self.platform.is_interactive()
    }

    pub fn current_monitor(&self) -> Option<MonitorInfo> {
        self.platform.current_monitor()
    }

    pub fn home(&self) -> Home {
        self.platform.home()
    }
}

impl Drop for OverlayWindow {
    fn drop(&mut self) {
        snap::remove(&self.snap_id);
    }
}
