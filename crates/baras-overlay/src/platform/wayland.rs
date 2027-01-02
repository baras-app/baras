#![allow(clippy::too_many_arguments)]

use std::os::fd::AsFd;

use rustix::fs::{MemfdFlags, memfd_create};
use rustix::mm::{MapFlags, ProtFlags, mmap};
use wayland_client::globals::GlobalListContents;
use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::protocol::wl_compositor::WlCompositor;
use wayland_client::protocol::wl_output::{self, WlOutput};
use wayland_client::protocol::wl_pointer::{self, WlPointer};
use wayland_client::protocol::wl_region::WlRegion;
use wayland_client::protocol::wl_registry;
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::protocol::wl_shm::{Format, WlShm};
use wayland_client::protocol::wl_shm_pool::WlShmPool;
use wayland_client::protocol::wl_surface::{self, WlSurface};
use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle};
use wayland_protocols::wp::cursor_shape::v1::client::{
    wp_cursor_shape_device_v1::{Shape, WpCursorShapeDeviceV1},
    wp_cursor_shape_manager_v1::WpCursorShapeManagerV1,
};
use wayland_protocols::wp::relative_pointer::zv1::client::{
    zwp_relative_pointer_manager_v1::ZwpRelativePointerManagerV1,
    zwp_relative_pointer_v1::{self, ZwpRelativePointerV1},
};
use wayland_protocols::xdg::xdg_output::zv1::client::{
    zxdg_output_manager_v1::ZxdgOutputManagerV1,
    zxdg_output_v1::{self, ZxdgOutputV1},
};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1::ZwlrLayerShellV1,
    zwlr_layer_surface_v1::{self, Anchor, KeyboardInteractivity, ZwlrLayerSurfaceV1},
};

use super::{MAX_OVERLAY_HEIGHT, MAX_OVERLAY_WIDTH, MIN_OVERLAY_SIZE, ResizeCursor, ResizeEdges, region_contains};
use super::{MonitorInfo, OverlayConfig, OverlayPlatform, PlatformError};
// ─────────────────────────────────────────────────────────────────────────────
// Standalone Monitor Enumeration
// ─────────────────────────────────────────────────────────────────────────────

struct MonitorEnumState {
    outputs: Vec<(WlOutput, OutputInfo)>,
    xdg_output_manager: Option<ZxdgOutputManagerV1>,
    xdg_outputs: Vec<ZxdgOutputV1>,
}

impl Dispatch<wl_registry::WlRegistry, ()> for MonitorEnumState {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _data: &(),
        _conn: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        {
            match interface.as_str() {
                "wl_output" => {
                    let output: WlOutput = registry.bind(name, version.min(4), qh, name);
                    state.outputs.push((
                        output,
                        OutputInfo {
                            name,
                            ..Default::default()
                        },
                    ));
                }
                "zxdg_output_manager_v1" => {
                    let manager: ZxdgOutputManagerV1 = registry.bind(name, version.min(3), qh, ());
                    state.xdg_output_manager = Some(manager);
                }
                _ => {}
            }
        }
    }
}

impl Dispatch<WlOutput, u32> for MonitorEnumState {
    fn event(
        state: &mut Self,
        _output: &WlOutput,
        event: wl_output::Event,
        name: &u32,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        let Some((_, info)) = state.outputs.iter_mut().find(|(_, o)| o.name == *name) else {
            return;
        };

        match event {
            wl_output::Event::Geometry { x, y, model, .. } => {
                // Geometry position is only a fallback when xdg-output gave none
                if info.xdg_logical_width == 0 {
                    info.x = x;
                    info.y = y;
                }
                info.model = model;
            }
            wl_output::Event::Mode {
                flags, width, height, ..
            } => {
                // Only the current mode is the real size (physical pixels)
                if let wayland_client::WEnum::Value(mode_flags) = flags
                    && mode_flags.contains(wl_output::Mode::Current)
                {
                    info.physical_width = width;
                    info.physical_height = height;
                }
            }
            wl_output::Event::Scale { factor } => {
                info.scale = factor;
            }
            wl_output::Event::Name { name: output_name } => {
                info.connector_name = output_name;
            }
            wl_output::Event::Done => {
                if info.scale == 0 {
                    info.scale = 1;
                }
                info.wl_done = true;
                // xdg-output v3+ deprecates its Done: xdg info piggybacks on wl_output.done
                if info.xdg_logical_width > 0 {
                    info.xdg_done = true;
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<ZxdgOutputManagerV1, ()> for MonitorEnumState {
    fn event(
        _state: &mut Self,
        _proxy: &ZxdgOutputManagerV1,
        _event: <ZxdgOutputManagerV1 as wayland_client::Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZxdgOutputV1, u32> for MonitorEnumState {
    fn event(
        state: &mut Self,
        _proxy: &ZxdgOutputV1,
        event: zxdg_output_v1::Event,
        name: &u32,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        let Some((_, info)) = state.outputs.iter_mut().find(|(_, o)| o.name == *name) else {
            return;
        };

        match event {
            zxdg_output_v1::Event::LogicalPosition { x, y } => {
                info.x = x;
                info.y = y;
            }
            zxdg_output_v1::Event::LogicalSize { width, height } => {
                info.xdg_logical_width = width;
                info.xdg_logical_height = height;
            }
            zxdg_output_v1::Event::Name { name: output_name }
                // xdg-output name is more reliable than wl_output name
                if !output_name.is_empty() => {
                    info.connector_name = output_name;
                }
            zxdg_output_v1::Event::Description { description } => {
                info.description = description;
            }
            zxdg_output_v1::Event::Done => {
                // xdg-output v3+ sends no Done of its own
                info.xdg_done = true;
            }
            _ => {}
        }
    }
}

pub(super) fn has_layer_shell() -> bool {
    let connection = match Connection::connect_to_env() {
        Ok(connection) => connection,
        Err(error) => {
            tracing::warn!(%error, "Layer-shell check could not connect to the compositor");
            return false;
        }
    };
    let (globals, _queue) = match wayland_client::globals::registry_queue_init::<WaylandState>(&connection) {
        Ok(registry) => registry,
        Err(error) => {
            tracing::warn!(%error, "Layer-shell check could not read what the compositor offers");
            return false;
        }
    };
    let name = <ZwlrLayerShellV1 as wayland_client::Proxy>::interface().name;
    globals
        .contents()
        .with_list(|list| list.iter().any(|global| global.interface == name))
}

pub fn get_all_monitors() -> Vec<MonitorInfo> {
    let Ok(connection) = Connection::connect_to_env() else {
        return Vec::new();
    };

    let display = connection.display();
    let mut event_queue = connection.new_event_queue::<MonitorEnumState>();
    let qh = event_queue.handle();

    let mut state = MonitorEnumState {
        outputs: Vec::new(),
        xdg_output_manager: None,
        xdg_outputs: Vec::new(),
    };

    let _registry = display.get_registry(&qh, ());

    let _ = event_queue.roundtrip(&mut state);

    if let Some(ref manager) = state.xdg_output_manager {
        for (output, info) in &state.outputs {
            let xdg_output = manager.get_xdg_output(output, &qh, info.name);
            state.xdg_outputs.push(xdg_output);
        }
    } else {
        for (_, info) in &mut state.outputs {
            info.xdg_done = true;
        }
    }

    let _ = event_queue.roundtrip(&mut state);
    let _ = event_queue.roundtrip(&mut state);
    let _ = event_queue.roundtrip(&mut state);

    state
        .outputs
        .into_iter()
        .filter(|(_, info)| info.is_ready() && info.logical_width() > 0 && info.logical_height() > 0)
        .enumerate()
        .map(|(idx, (_, info))| {
            let id = info.id();
            MonitorInfo {
                id: id.clone(),
                name: if info.connector_name.is_empty() && info.model.is_empty() {
                    format!("Monitor {}", idx + 1)
                } else {
                    id
                },
                x: info.x,
                y: info.y,
                width: info.logical_width() as u32,
                height: info.logical_height() as u32,
                is_primary: info.x == 0 && info.y == 0,
            }
        })
        .collect()
}

// ─────────────────────────────────────────────────────────────────────────────
// Wayland Overlay Implementation
// ─────────────────────────────────────────────────────────────────────────────

pub struct WaylandOverlay {
    config: OverlayConfig,
    connection: Connection,
    event_queue: EventQueue<WaylandState>,
    state: WaylandState,
    qh: QueueHandle<WaylandState>,
}

#[derive(Debug, Clone, Default)]
struct OutputInfo {
    name: u32,
    connector_name: String,
    model: String,
    description: String,
    x: i32,
    y: i32,
    physical_width: i32,
    physical_height: i32,
    xdg_logical_width: i32,
    xdg_logical_height: i32,
    scale: i32,
    wl_done: bool,
    xdg_done: bool,
}

impl OutputInfo {
    fn is_ready(&self) -> bool {
        self.wl_done && self.xdg_done
    }

    /// Prefers the xdg-output description (EDID model), then connector, model, synthesized ID.
    /// KDE omits the connector from the description, collapsing identical monitors: append it there.
    /// wlroots already includes it; those ids stay untouched to preserve saved positions.
    fn id(&self) -> String {
        if !self.description.is_empty() {
            if !self.connector_name.is_empty() && !self.description.contains(&self.connector_name) {
                format!("{} ({})", self.description, self.connector_name)
            } else {
                self.description.clone()
            }
        } else if !self.connector_name.is_empty() {
            self.connector_name.clone()
        } else if !self.model.is_empty() {
            self.model.clone()
        } else {
            format!("output-{}", self.name)
        }
    }

    fn logical_width(&self) -> i32 {
        if self.xdg_logical_width > 0 {
            self.xdg_logical_width
        } else if self.scale > 0 {
            self.physical_width / self.scale
        } else {
            self.physical_width
        }
    }

    fn logical_height(&self) -> i32 {
        if self.xdg_logical_height > 0 {
            self.xdg_logical_height
        } else if self.scale > 0 {
            self.physical_height / self.scale
        } else {
            self.physical_height
        }
    }
}

struct WaylandState {
    running: bool,
    configured: bool,
    width: u32,
    height: u32,

    compositor: Option<WlCompositor>,
    layer_shell: Option<ZwlrLayerShellV1>,
    surface: Option<WlSurface>,
    layer_surface: Option<ZwlrLayerSurfaceV1>,
    shm: Option<WlShm>,
    buffer: Option<WlBuffer>,
    seat: Option<WlSeat>,
    pointer: Option<WlPointer>,
    relative_pointer_manager: Option<ZwpRelativePointerManagerV1>,
    relative_pointer: Option<ZwpRelativePointerV1>,
    // Optional: without it the cursor just doesn't change
    cursor_shape_manager: Option<WpCursorShapeManagerV1>,
    cursor_shape_device: Option<WpCursorShapeDeviceV1>,
    /// Serial of the pointer's last enter, which set_shape must quote
    enter_serial: u32,
    /// Shape last set; None while the pointer is outside, so entering sets it
    cursor: Option<ResizeCursor>,

    xdg_output_manager: Option<ZxdgOutputManagerV1>,
    xdg_outputs: Vec<ZxdgOutputV1>,

    outputs: Vec<(WlOutput, OutputInfo)>,
    bound_output_bounds: Option<(i32, i32, i32, i32)>,

    pixel_data: Vec<u8>,
    shm_data: Option<ShmBuffer>,

    pointer_x: f64,
    pointer_y: f64,
    is_dragging: bool,
    is_resizing: bool,
    in_resize_corner: bool,
    resize_edges: ResizeEdges,
    window_x: i32,
    window_y: i32,
    drag_start_window_x: i32,
    drag_start_window_y: i32,
    drag_accum_x: f64,
    drag_accum_y: f64,
    pending_width: u32,
    pending_height: u32,
    position_dirty: bool,
    pending_resize: Option<(u32, u32)>,

    click_through: bool,
    snap: super::snap::Snap,
    drag_enabled: bool,
    pending_click: Option<(f32, f32)>,
    region_press_held: bool,
    interactive_region: Option<(i32, i32, u32, u32)>,

    pending_output_rebind: Option<u32>,
}

struct ShmBuffer {
    ptr: *mut u8,
    size: usize,
}

// SAFETY: We only access shm_data from the main thread
unsafe impl Send for ShmBuffer {}

impl WaylandState {
    fn acquire_pointer(&mut self, qh: &QueueHandle<Self>) {
        if self.pointer.is_some() {
            return;
        }
        let Some(seat) = &self.seat else { return };
        let pointer = seat.get_pointer(qh, ());
        if let Some(rpm) = &self.relative_pointer_manager {
            self.relative_pointer = Some(rpm.get_relative_pointer(&pointer, qh, ()));
        }
        if let Some(csm) = &self.cursor_shape_manager {
            self.cursor_shape_device = Some(csm.get_pointer(&pointer, qh, ()));
        }
        self.pointer = Some(pointer);
    }

    /// Global top-left of the bound output; window_x/y are relative to it
    fn output_origin(&self) -> (i32, i32) {
        self.bound_output_bounds.map_or((0, 0), |(x, y, _, _)| (x, y))
    }

    /// The interactive region wins over the resize bands
    fn edges_at(&self, x: f64, y: f64, width: u32, height: u32) -> ResizeEdges {
        if region_contains(self.interactive_region, x, y) {
            return ResizeEdges::default();
        }
        ResizeEdges::at(x, y, width, height)
    }

    fn hover(&mut self, edges: ResizeEdges) {
        // Mid-resize the grabbed edges hold, wherever the pointer is
        let edges = if self.is_resizing { self.resize_edges } else { edges };
        self.in_resize_corner = edges.any();
        let cursor = edges.cursor(self.drag_enabled);
        if self.cursor == Some(cursor) {
            return;
        }
        self.cursor = Some(cursor);
        if let Some(device) = &self.cursor_shape_device {
            let shape = match cursor {
                ResizeCursor::Default => Shape::Default,
                ResizeCursor::Horizontal => Shape::EwResize,
                ResizeCursor::Vertical => Shape::NsResize,
                ResizeCursor::Diagonal => Shape::NwseResize,
            };
            device.set_shape(self.enter_serial, shape);
        }
    }

    fn new(width: u32, height: u32, x: i32, y: i32, click_through: bool, snap: super::snap::Snap) -> Self {
        let pixel_count = (width * height) as usize;
        Self {
            running: true,
            configured: false,
            width,
            height,
            compositor: None,
            layer_shell: None,
            surface: None,
            layer_surface: None,
            shm: None,
            buffer: None,
            seat: None,
            pointer: None,
            relative_pointer_manager: None,
            relative_pointer: None,
            cursor_shape_manager: None,
            cursor_shape_device: None,
            enter_serial: 0,
            cursor: None,
            xdg_output_manager: None,
            xdg_outputs: Vec::new(),
            outputs: Vec::new(),
            bound_output_bounds: None,
            pixel_data: vec![0u8; pixel_count * 4],
            shm_data: None,
            pointer_x: 0.0,
            pointer_y: 0.0,
            is_dragging: false,
            is_resizing: false,
            in_resize_corner: false,
            resize_edges: ResizeEdges::default(),
            window_x: x,
            window_y: y,
            drag_start_window_x: x,
            drag_start_window_y: y,
            drag_accum_x: 0.0,
            drag_accum_y: 0.0,
            pending_width: width,
            pending_height: height,
            position_dirty: false,
            pending_resize: None,
            click_through,
            snap,
            drag_enabled: true,
            pending_click: None,
            region_press_held: false,
            interactive_region: None,
            pending_output_rebind: None,
        }
    }

    /// Layer-shell surfaces are bound to one output: clamp in its local coordinates
    fn clamp_position(&self, x: i32, y: i32) -> (i32, i32) {
        if let Some((_, _, out_width, out_height)) = self.bound_output_bounds {
            let max_x = (out_width - self.width as i32).max(0);
            let max_y = (out_height - self.height as i32).max(0);
            (x.clamp(0, max_x), y.clamp(0, max_y))
        } else {
            (x.max(0), y.max(0))
        }
    }

    fn update_position(&mut self, x: i32, y: i32) {
        let (clamped_x, clamped_y) = self.clamp_position(x, y);
        self.window_x = clamped_x;
        self.window_y = clamped_y;
        if let Some(layer_surface) = &self.layer_surface {
            layer_surface.set_margin(clamped_y, 0, 0, clamped_x);
        }
        if let Some(surface) = &self.surface {
            surface.commit();
        }
        self.position_dirty = true;
    }

    fn check_cross_monitor(&self, abs_x: i32, abs_y: i32) -> Option<u32> {
        let (cur_x, cur_y, cur_w, cur_h) = self.bound_output_bounds?;

        if abs_x >= cur_x && abs_x < cur_x + cur_w && abs_y >= cur_y && abs_y < cur_y + cur_h {
            return None;
        }

        for (_, info) in &self.outputs {
            if !info.is_ready() || info.logical_width() <= 0 || info.logical_height() <= 0 {
                continue;
            }
            let right = info.x + info.logical_width();
            let bottom = info.y + info.logical_height();
            if abs_x >= info.x && abs_x < right && abs_y >= info.y && abs_y < bottom {
                return Some(info.name);
            }
        }
        None
    }

    fn absolute_position(&self) -> (i32, i32) {
        if let Some((out_x, out_y, _, _)) = self.bound_output_bounds {
            (out_x + self.window_x, out_y + self.window_y)
        } else {
            (self.window_x, self.window_y)
        }
    }

    /// An error leaves no buffer (the overlay shows nothing) instead of aborting the app
    fn create_shm_buffer(&mut self, qh: &QueueHandle<WaylandState>) -> Result<(), PlatformError> {
        let Some(shm) = &self.shm else {
            return Ok(());
        };

        if let Some(old_buffer) = self.buffer.take() {
            old_buffer.destroy();
        }
        if let Some(old_shm) = self.shm_data.take() {
            unsafe {
                rustix::mm::munmap(old_shm.ptr as *mut _, old_shm.size).ok();
            }
        }

        let stride = self.width * 4;
        let size = (stride * self.height) as usize;

        let fd = memfd_create(c"baras-overlay-buffer", MemfdFlags::CLOEXEC)
            .map_err(|e| PlatformError::BufferError(format!("memfd_create failed: {e}")))?;

        rustix::fs::ftruncate(&fd, size as u64)
            .map_err(|e| PlatformError::BufferError(format!("ftruncate failed: {e}")))?;

        let ptr = unsafe {
            mmap(
                std::ptr::null_mut(),
                size,
                ProtFlags::READ | ProtFlags::WRITE,
                MapFlags::SHARED,
                fd.as_fd(),
                0,
            )
            .map_err(|e| PlatformError::BufferError(format!("mmap failed: {e}")))?
        };

        self.shm_data = Some(ShmBuffer {
            ptr: ptr as *mut u8,
            size,
        });

        let pool = shm.create_pool(fd.as_fd(), size as i32, qh, ());
        self.buffer = Some(pool.create_buffer(
            0,
            self.width as i32,
            self.height as i32,
            stride as i32,
            Format::Argb8888,
            qh,
            (),
        ));
        // The buffer keeps the memory alive; an undestroyed pool leaks it in the compositor on every resize
        pool.destroy();
        Ok(())
    }

    fn copy_pixels_to_shm(&mut self) {
        let shm = match &self.shm_data {
            Some(s) => s,
            None => return,
        };

        let shm_slice = unsafe { std::slice::from_raw_parts_mut(shm.ptr, shm.size) };

        // Wayland's ARGB8888 is BGRA in little-endian
        super::copy_rgba_as_bgra(&self.pixel_data, shm_slice);
    }

    fn commit_frame(&self) {
        if let (Some(surface), Some(buffer)) = (&self.surface, &self.buffer) {
            surface.attach(Some(buffer), 0, 0);
            surface.damage_buffer(0, 0, self.width as i32, self.height as i32);
            surface.commit();
        }
    }
}

// Hiding drops every overlay: anything not released here leaks on each show/hide toggle
impl Drop for WaylandOverlay {
    fn drop(&mut self) {
        let state = &mut self.state;
        if let Some(layer) = state.layer_surface.take() {
            layer.destroy();
        }
        if let Some(surface) = state.surface.take() {
            surface.destroy();
        }
        if let Some(buffer) = state.buffer.take() {
            buffer.destroy();
        }
        if let Some(rel_pointer) = state.relative_pointer.take() {
            rel_pointer.destroy();
        }
        if let Some(device) = state.cursor_shape_device.take() {
            device.destroy();
        }
        if let Some(pointer) = state.pointer.take() {
            pointer.release();
        }
        let _ = self.connection.flush();
        if let Some(shm) = state.shm_data.take() {
            unsafe {
                rustix::mm::munmap(shm.ptr as *mut _, shm.size).ok();
            }
        }
    }
}

impl WaylandOverlay {
    fn rebind_to_output(&mut self, output_name: u32) {
        let new_output_info = self
            .state
            .outputs
            .iter()
            .find(|(_, info)| info.name == output_name)
            .map(|(output, info)| (output.clone(), info.clone()));

        let Some((new_output, new_info)) = new_output_info else {
            tracing::error!(output = output_name, "Rebind failed: output not found");
            return;
        };

        tracing::debug!(
            output = %new_info.id(),
            x = new_info.x,
            y = new_info.y,
            width = new_info.logical_width(),
            height = new_info.logical_height(),
            "Rebinding to output"
        );

        let (abs_x, abs_y) = self.state.absolute_position();

        let new_rel_x = abs_x - new_info.x;
        let new_rel_y = abs_y - new_info.y;

        let max_x = (new_info.logical_width() - self.state.width as i32).max(0);
        let max_y = (new_info.logical_height() - self.state.height as i32).max(0);
        let clamped_x = new_rel_x.clamp(0, max_x);
        let clamped_y = new_rel_y.clamp(0, max_y);

        tracing::debug!(
            abs_x,
            abs_y,
            rel_x = new_rel_x,
            rel_y = new_rel_y,
            clamped_x,
            clamped_y,
            "Rebind position conversion"
        );

        if let Some(old_layer) = self.state.layer_surface.take() {
            old_layer.destroy();
        }
        if let Some(old_surface) = self.state.surface.take() {
            old_surface.destroy();
        }

        let Some(compositor) = &self.state.compositor else {
            tracing::error!("Rebind failed: no compositor");
            return;
        };
        let Some(layer_shell) = &self.state.layer_shell else {
            tracing::error!("Rebind failed: no layer_shell");
            return;
        };

        let surface = compositor.create_surface(&self.qh, ());

        let layer_surface = layer_shell.get_layer_surface(
            &surface,
            Some(&new_output),
            wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::Layer::Overlay,
            self.config.namespace.clone(),
            &self.qh,
            (),
        );

        layer_surface.set_anchor(Anchor::Top | Anchor::Left);
        layer_surface.set_margin(clamped_y, 0, 0, clamped_x);
        // Full output, not what status bars' exclusive zones leave: x()/y() are global and the raid
        // capture samples at them, so a bar's reserved strip would shift every capture
        layer_surface.set_exclusive_zone(-1);
        layer_surface.set_keyboard_interactivity(KeyboardInteractivity::None);
        layer_surface.set_size(self.state.width, self.state.height);
        surface.commit();

        self.state.surface = Some(surface);
        self.state.layer_surface = Some(layer_surface);
        self.state.window_x = clamped_x;
        self.state.window_y = clamped_y;
        self.state.bound_output_bounds = Some((
            new_info.x,
            new_info.y,
            new_info.logical_width(),
            new_info.logical_height(),
        ));

        self.state.drag_start_window_x = clamped_x;
        self.state.drag_start_window_y = clamped_y;
        self.state.drag_accum_x = 0.0;
        self.state.drag_accum_y = 0.0;

        self.state.configured = false;

        if let Err(error) = self.state.create_shm_buffer(&self.qh) {
            tracing::error!(%error, "Rebind could not create a buffer");
        }

        let _ = self.event_queue.roundtrip(&mut self.state);

        self.state.copy_pixels_to_shm();
        if let (Some(buffer), Some(surface)) = (&self.state.buffer, &self.state.surface) {
            surface.attach(Some(buffer), 0, 0);
            surface.damage_buffer(0, 0, self.state.width as i32, self.state.height as i32);
            surface.commit();
        }
        let _ = self.connection.flush();

        tracing::debug!(?self.state.bound_output_bounds, "Rebind complete");
    }
}

/// Ends the overlay: `poll_events` passes the answer on
fn lost_connection(error: &dyn std::fmt::Display) -> bool {
    tracing::error!(%error, "Connection to the compositor lost, the overlay closes");
    false
}

impl OverlayPlatform for WaylandOverlay {
    fn new(config: OverlayConfig) -> Result<Self, PlatformError> {
        let connection = Connection::connect_to_env().map_err(|e| PlatformError::ConnectionFailed(e.to_string()))?;

        let (globals, mut event_queue) = wayland_client::globals::registry_queue_init::<WaylandState>(&connection)
            .map_err(|e| PlatformError::ConnectionFailed(e.to_string()))?;

        let qh = event_queue.handle();
        let mut state = WaylandState::new(
            config.width,
            config.height,
            config.x,
            config.y,
            config.click_through,
            super::snap::Snap::new(&config.namespace, config.snap_to_grid),
        );

        let _registry = connection.display().get_registry(&qh, ());

        let compositor: WlCompositor = globals
            .bind(&qh, 4..=6, ())
            .map_err(|_| PlatformError::UnsupportedFeature("wl_compositor".to_string()))?;

        let layer_shell: ZwlrLayerShellV1 = globals
            .bind(&qh, 1..=4, ())
            .map_err(|_| PlatformError::UnsupportedFeature("zwlr_layer_shell_v1".to_string()))?;

        let shm: WlShm = globals
            .bind(&qh, 1..=1, ())
            .map_err(|_| PlatformError::UnsupportedFeature("wl_shm".to_string()))?;

        state.shm = Some(shm);

        let seat: WlSeat = globals
            .bind(&qh, 1..=9, ())
            .map_err(|_| PlatformError::UnsupportedFeature("wl_seat".to_string()))?;
        state.seat = Some(seat);

        if let Ok(rpm) = globals.bind::<ZwpRelativePointerManagerV1, _, _>(&qh, 1..=1, ()) {
            state.relative_pointer_manager = Some(rpm);
        }
        if let Ok(csm) = globals.bind::<WpCursorShapeManagerV1, _, _>(&qh, 1..=1, ()) {
            state.cursor_shape_manager = Some(csm);
        }

        if let Ok(xom) = globals.bind::<ZxdgOutputManagerV1, _, _>(&qh, 1..=3, ()) {
            state.xdg_output_manager = Some(xom);
        }

        for global in globals.contents().clone_list() {
            if global.interface == "wl_output" {
                let output: WlOutput = globals
                    .registry()
                    .bind(global.name, global.version.min(4), &qh, global.name);
                let info = OutputInfo {
                    name: global.name,
                    ..Default::default()
                };
                state.outputs.push((output, info));
            }
        }

        if let Some(ref manager) = state.xdg_output_manager {
            for (output, info) in &state.outputs {
                let xdg_output = manager.get_xdg_output(output, &qh, info.name);
                state.xdg_outputs.push(xdg_output);
            }
        } else {
            for (_, info) in &mut state.outputs {
                info.xdg_done = true;
            }
        }

        let _ = event_queue.roundtrip(&mut state);
        let _ = event_queue.roundtrip(&mut state);
        let _ = event_queue.roundtrip(&mut state);

        tracing::debug!(?config.target_monitor_id, "Looking for target monitor");
        for (_, info) in &state.outputs {
            tracing::debug!(
                output = %info.id(),
                x = info.x,
                y = info.y,
                width = info.logical_width(),
                height = info.logical_height(),
                wl_done = info.wl_done,
                xdg_done = info.xdg_done,
                "Available output"
            );
        }

        // No monitor_id: the compositor picks (active/focused output)
        let (target_output, margin_x, margin_y, bound_output_bounds) =
            if let Some(ref target_id) = config.target_monitor_id {
                if let Some((output, info)) = state
                    .outputs
                    .iter()
                    .find(|(_, info)| info.is_ready() && info.id() == *target_id)
                {
                    tracing::debug!(
                        output = %info.id(),
                        x = info.x,
                        y = info.y,
                        width = info.logical_width(),
                        height = info.logical_height(),
                        "Binding to saved output"
                    );

                    let max_x = (info.logical_width() - config.width as i32).max(0);
                    let max_y = (info.logical_height() - config.height as i32).max(0);
                    let clamped_x = config.x.clamp(0, max_x);
                    let clamped_y = config.y.clamp(0, max_y);
                    tracing::debug!(
                        input_x = config.x,
                        input_y = config.y,
                        clamped_x,
                        clamped_y,
                        "Position clamping"
                    );

                    let bounds = Some((info.x, info.y, info.logical_width(), info.logical_height()));
                    (Some(output.clone()), clamped_x, clamped_y, bounds)
                } else {
                    tracing::warn!(target_id, "Saved monitor not found, letting compositor choose");
                    (None, config.x.max(0), config.y.max(0), None)
                }
            } else {
                tracing::debug!("No monitor_id, compositor chooses output");
                tracing::debug!(x = config.x, y = config.y, "Using position as margins");
                (None, config.x.max(0), config.y.max(0), None)
            };
        tracing::debug!(?bound_output_bounds, "Final output bounds");

        state.bound_output_bounds = bound_output_bounds;

        if !config.click_through {
            state.acquire_pointer(&qh);
        }

        let surface = compositor.create_surface(&qh, ());
        let layer_surface = layer_shell.get_layer_surface(
            &surface,
            target_output.as_ref(),
            wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::Layer::Overlay,
            config.namespace.clone(),
            &qh,
            (),
        );

        if config.click_through {
            let region = compositor.create_region(&qh, ());
            surface.set_input_region(Some(&region));
            region.destroy();
        }

        layer_surface.set_anchor(Anchor::Top | Anchor::Left);
        layer_surface.set_margin(margin_y, 0, 0, margin_x);
        // Full output, not the exclusive-zone remainder: see rebind_to_output
        layer_surface.set_exclusive_zone(-1);
        layer_surface.set_keyboard_interactivity(KeyboardInteractivity::None);
        layer_surface.set_size(config.width, config.height);
        surface.commit();
        tracing::debug!(
            margin_x,
            margin_y,
            width = config.width,
            height = config.height,
            "Layer surface configured"
        );

        // Output-relative internally; x()/y() convert back to global
        state.window_x = margin_x;
        state.window_y = margin_y;

        state.compositor = Some(compositor);
        state.layer_shell = Some(layer_shell);
        state.surface = Some(surface);
        state.layer_surface = Some(layer_surface);

        state.create_shm_buffer(&qh)?;

        let mut overlay = Self {
            config,
            connection,
            event_queue,
            state,
            qh,
        };

        // Layer-shell requires the initial configure; the compositor may close the surface instead
        // (output gone), and waiting on would hang this thread and the manager joining it
        while !overlay.state.configured {
            overlay
                .event_queue
                .blocking_dispatch(&mut overlay.state)
                .map_err(|e| PlatformError::ConnectionFailed(e.to_string()))?;
            if !overlay.state.running {
                return Err(PlatformError::Other(
                    "Compositor closed the layer surface before configuring it".into(),
                ));
            }
        }

        Ok(overlay)
    }

    fn width(&self) -> u32 {
        self.state.width
    }

    fn height(&self) -> u32 {
        self.state.height
    }

    fn x(&self) -> i32 {
        if let Some((out_x, _, _, _)) = self.state.bound_output_bounds {
            self.state.window_x + out_x
        } else {
            self.state.window_x
        }
    }

    fn y(&self) -> i32 {
        if let Some((_, out_y, _, _)) = self.state.bound_output_bounds {
            self.state.window_y + out_y
        } else {
            self.state.window_y
        }
    }

    fn take_position_dirty(&mut self) -> bool {
        let dirty = self.state.position_dirty;
        self.state.position_dirty = false;
        dirty
    }

    fn set_position(&mut self, x: i32, y: i32) {
        let (rel_x, rel_y) = if let Some((out_x, out_y, _, _)) = self.state.bound_output_bounds {
            (x - out_x, y - out_y)
        } else {
            (x, y)
        };

        self.state.update_position(rel_x, rel_y);
        self.config.x = self.x();
        self.config.y = self.y();
        let _ = self.connection.flush();
    }

    fn set_size(&mut self, width: u32, height: u32) {
        if width == self.state.width && height == self.state.height {
            return;
        }

        self.config.width = width;
        self.config.height = height;
        self.state.width = width;
        self.state.height = height;

        let pixel_count = (width * height) as usize;
        self.state.pixel_data.resize(pixel_count * 4, 0);

        if let Err(error) = self.state.create_shm_buffer(&self.qh) {
            tracing::error!(%error, width, height, "Resize could not create a buffer");
        }

        if let Some(layer_surface) = &self.state.layer_surface {
            layer_surface.set_size(width, height);
        }

        if !self.config.click_through
            && let (Some(compositor), Some(surface)) = (&self.state.compositor, &self.state.surface)
        {
            let region = compositor.create_region(&self.qh, ());
            region.add(0, 0, width as i32, height as i32);
            surface.set_input_region(Some(&region));
            region.destroy();
        }

        if let Some(surface) = &self.state.surface {
            surface.commit();
        }
    }

    fn set_click_through(&mut self, enabled: bool) {
        self.config.click_through = enabled;
        self.state.click_through = enabled;

        if let (Some(compositor), Some(surface)) = (&self.state.compositor, &self.state.surface) {
            let region = compositor.create_region(&self.qh, ());
            if !enabled {
                region.add(0, 0, self.state.width as i32, self.state.height as i32);
            }
            surface.set_input_region(Some(&region));
            region.destroy();
            surface.commit();
        }

        if enabled {
            if let Some(rel_pointer) = self.state.relative_pointer.take() {
                rel_pointer.destroy();
            }
            if let Some(device) = self.state.cursor_shape_device.take() {
                device.destroy();
            }
            self.state.cursor = None;
            if let Some(pointer) = self.state.pointer.take() {
                pointer.release();
            }
            self.state.is_dragging = false;
            self.state.is_resizing = false;
            self.state.in_resize_corner = false;
        } else {
            self.state.acquire_pointer(&self.qh);
        }
    }

    fn set_interactive_region(&mut self, region: Option<(i32, i32, u32, u32)>) {
        self.state.interactive_region = region;
    }

    fn set_drag_enabled(&mut self, enabled: bool) {
        self.state.drag_enabled = enabled;
        if !enabled {
            self.state.is_dragging = false;
        }
        // Pointer already inside: swap the cursor for the new mode now
        if self.state.cursor.is_some() {
            let s = &self.state;
            let edges = s.edges_at(s.pointer_x, s.pointer_y, s.width, s.height);
            self.state.hover(edges);
        }
    }

    fn is_drag_enabled(&self) -> bool {
        self.state.drag_enabled
    }

    fn take_pending_click(&mut self) -> Option<(f32, f32)> {
        self.state.pending_click.take()
    }

    fn is_region_press_held(&self) -> bool {
        self.state.region_press_held
    }

    fn in_resize_corner(&self) -> bool {
        self.state.in_resize_corner
    }

    fn is_resizing(&self) -> bool {
        self.state.is_resizing
    }

    fn pending_size(&self) -> Option<(u32, u32)> {
        if self.state.is_resizing {
            Some((self.state.pending_width, self.state.pending_height))
        } else {
            None
        }
    }

    fn is_interactive(&self) -> bool {
        !self.state.click_through
    }

    fn pixel_buffer(&mut self) -> Option<&mut [u8]> {
        Some(&mut self.state.pixel_data)
    }

    fn commit(&mut self) {
        self.state.copy_pixels_to_shm();
        self.state.commit_frame();
        // Flush now: the raid overlay blanks itself before a capture, and an unflushed blank races it
        let _ = self.connection.flush();
    }

    fn poll_events(&mut self) -> bool {
        if let Err(e) = self.connection.flush() {
            return lost_connection(&e);
        }

        loop {
            if let Some(guard) = self.event_queue.prepare_read() {
                match guard.read() {
                    Ok(0) => break,
                    Ok(_) => {}
                    Err(_) => break,
                }
            } else {
                // Events already pending
            }

            match self.event_queue.dispatch_pending(&mut self.state) {
                Ok(0) => break,
                Ok(_) => {}
                Err(e) => return lost_connection(&e),
            }
        }

        if let Some((width, height)) = self.state.pending_resize.take() {
            self.set_size(width, height);
            self.state.pending_width = width;
            self.state.pending_height = height;
        }

        if self.state.position_dirty {
            let _ = self.connection.flush();
            self.state.position_dirty = false;
        }

        if let Some(new_output_name) = self.state.pending_output_rebind.take() {
            self.rebind_to_output(new_output_name);
        }

        self.state.running
    }

    fn get_monitors(&self) -> Vec<MonitorInfo> {
        self.state
            .outputs
            .iter()
            .filter(|(_, info)| info.is_ready() && info.logical_width() > 0 && info.logical_height() > 0)
            .enumerate()
            .map(|(idx, (_, info))| {
                let id = info.id();
                MonitorInfo {
                    id: id.clone(),
                    name: if info.connector_name.is_empty() && info.model.is_empty() {
                        format!("Monitor {}", idx + 1)
                    } else {
                        id
                    },
                    x: info.x,
                    y: info.y,
                    width: info.logical_width() as u32,
                    height: info.logical_height() as u32,
                    is_primary: info.x == 0 && info.y == 0,
                }
            })
            .collect()
    }

    fn current_monitor(&self) -> Option<MonitorInfo> {
        if let Some((out_x, out_y, out_width, out_height)) = self.state.bound_output_bounds {
            self.state
                .outputs
                .iter()
                .filter(|(_, info)| info.is_ready())
                .enumerate()
                .find(|(_, (_, info))| info.x == out_x && info.y == out_y)
                .map(|(idx, (_, info))| {
                    let id = info.id();
                    MonitorInfo {
                        id: id.clone(),
                        name: if info.connector_name.is_empty() && info.model.is_empty() {
                            format!("Monitor {}", idx + 1)
                        } else {
                            id
                        },
                        x: out_x,
                        y: out_y,
                        width: out_width as u32,
                        height: out_height as u32,
                        is_primary: out_x == 0 && out_y == 0,
                    }
                })
        } else {
            let monitors = self.get_monitors();
            let x = self.x();
            let y = self.y();
            monitors
                .iter()
                .find(|m| m.contains(x, y))
                .or_else(|| monitors.iter().find(|m| m.is_primary))
                .cloned()
        }
    }
}

// --- Wayland Dispatch implementations ---

macro_rules! impl_empty_dispatch {
    ($proxy:ty, $data:ty, $state:ty) => {
        impl Dispatch<$proxy, $data> for $state {
            fn event(
                _: &mut Self,
                _: &$proxy,
                _: <$proxy as wayland_client::Proxy>::Event,
                _: &$data,
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }
    };
}

impl_empty_dispatch!(wl_registry::WlRegistry, (), WaylandState);
impl_empty_dispatch!(wl_registry::WlRegistry, GlobalListContents, WaylandState);
impl_empty_dispatch!(WlCompositor, (), WaylandState);
impl Dispatch<WlSurface, ()> for WaylandState {
    fn event(
        state: &mut Self,
        _proxy: &WlSurface,
        event: wl_surface::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        if let wl_surface::Event::Enter { output } = event
            && let Some((_, info)) = state.outputs.iter().find(|(o, _)| *o == output)
            && info.is_ready()
            && info.logical_width() > 0
            && info.logical_height() > 0
        {
            tracing::debug!(
                output = %info.id(),
                x = info.x,
                y = info.y,
                width = info.logical_width(),
                height = info.logical_height(),
                "Surface entered output"
            );
            state.bound_output_bounds = Some((info.x, info.y, info.logical_width(), info.logical_height()));
        }
    }
}
impl_empty_dispatch!(WlRegion, (), WaylandState);

impl Dispatch<WlOutput, u32> for WaylandState {
    fn event(
        state: &mut Self,
        proxy: &WlOutput,
        event: wl_output::Event,
        data: &u32,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        let Some(info) = state.outputs.iter_mut().find(|(o, _)| o == proxy).map(|(_, i)| i) else {
            return;
        };

        match event {
            wl_output::Event::Geometry { x, y, model, .. } => {
                if info.xdg_logical_width == 0 {
                    info.x = x;
                    info.y = y;
                }
                info.model = model;
            }
            wl_output::Event::Mode {
                flags, width, height, ..
            } => {
                if let wayland_client::WEnum::Value(mode_flags) = flags
                    && mode_flags.contains(wl_output::Mode::Current)
                {
                    info.physical_width = width;
                    info.physical_height = height;
                }
            }
            wl_output::Event::Scale { factor } => {
                info.scale = factor;
            }
            wl_output::Event::Name { name } => {
                info.connector_name = name;
            }
            wl_output::Event::Done => {
                if info.scale == 0 {
                    info.scale = 1;
                }
                info.wl_done = true;
                if info.xdg_logical_width > 0 {
                    info.xdg_done = true;
                }
                tracing::debug!(
                    global_name = data,
                    output = %info.id(),
                    x = info.x,
                    y = info.y,
                    logical_width = info.logical_width(),
                    logical_height = info.logical_height(),
                    physical_width = info.physical_width,
                    physical_height = info.physical_height,
                    scale = info.scale,
                    "Output info complete"
                );
            }
            _ => {}
        }
    }
}

impl_empty_dispatch!(WlShm, (), WaylandState);
impl_empty_dispatch!(WlShmPool, (), WaylandState);
impl_empty_dispatch!(WlBuffer, (), WaylandState);
impl_empty_dispatch!(ZwlrLayerShellV1, (), WaylandState);

impl Dispatch<ZwlrLayerSurfaceV1, ()> for WaylandState {
    fn event(
        state: &mut Self,
        proxy: &ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_layer_surface_v1::Event::Configure { serial, width, height } => {
                proxy.ack_configure(serial);

                if width > 0 && height > 0 {
                    state.width = width;
                    state.height = height;
                }

                state.configured = true;
            }
            zwlr_layer_surface_v1::Event::Closed => {
                state.running = false;
            }
            _ => {}
        }
    }
}

impl_empty_dispatch!(WlSeat, (), WaylandState);

impl Dispatch<WlPointer, ()> for WaylandState {
    fn event(
        state: &mut Self,
        _proxy: &WlPointer,
        event: wl_pointer::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        match event {
            wl_pointer::Event::Enter {
                serial,
                surface_x,
                surface_y,
                ..
            } => {
                state.pointer_x = surface_x;
                state.pointer_y = surface_y;
                // A fresh enter has no cursor of ours yet: always set one
                state.enter_serial = serial;
                state.cursor = None;
                state.hover(state.edges_at(surface_x, surface_y, state.width, state.height));
            }
            wl_pointer::Event::Motion {
                surface_x, surface_y, ..
            } => {
                // Not mid-resize (grip stays lit) or mid-drag (a snapped window holds still)
                if !state.is_resizing && !state.is_dragging {
                    state.hover(state.edges_at(surface_x, surface_y, state.width, state.height));
                }

                if state.is_resizing {
                    let (delta_x, delta_y) = state
                        .resize_edges
                        .mask(surface_x - state.pointer_x, surface_y - state.pointer_y);

                    let new_width = state.pending_width as i32 + delta_x as i32;
                    let new_height = state.pending_height as i32 + delta_y as i32;

                    let clamped_width = (new_width as u32).clamp(MIN_OVERLAY_SIZE, MAX_OVERLAY_WIDTH);
                    let clamped_height = (new_height as u32).clamp(MIN_OVERLAY_SIZE, MAX_OVERLAY_HEIGHT);

                    if new_width > 0 && new_height > 0 {
                        state.pending_width = clamped_width;
                        state.pending_height = clamped_height;
                        // Snap only the value applied to the window
                        state.pending_resize = Some(state.snap.size(
                            state.window_x,
                            state.window_y,
                            clamped_width,
                            clamped_height,
                            state.resize_edges,
                            state.output_origin(),
                        ));
                    }

                    state.pointer_x = surface_x;
                    state.pointer_y = surface_y;
                } else {
                    state.pointer_x = surface_x;
                    state.pointer_y = surface_y;
                }
            }
            wl_pointer::Event::Button {
                button,
                state: button_state,
                ..
            } => {
                use wayland_client::WEnum;
                // BTN_LEFT
                if button == 272 {
                    match button_state {
                        WEnum::Value(wl_pointer::ButtonState::Pressed) => {
                            if state.drag_enabled {
                                let edges = state.edges_at(state.pointer_x, state.pointer_y, state.width, state.height);
                                if region_contains(state.interactive_region, state.pointer_x, state.pointer_y) {
                                    state.pending_click = Some((state.pointer_x as f32, state.pointer_y as f32));
                                    state.region_press_held = true;
                                } else if edges.any() {
                                    state.is_resizing = true;
                                    state.resize_edges = edges;
                                    state.pending_width = state.width;
                                    state.pending_height = state.height;
                                } else {
                                    state.is_dragging = true;
                                    state.drag_start_window_x = state.window_x;
                                    state.drag_start_window_y = state.window_y;
                                    state.drag_accum_x = 0.0;
                                    state.drag_accum_y = 0.0;
                                }
                            } else {
                                state.pending_click = Some((state.pointer_x as f32, state.pointer_y as f32));
                            }
                        }
                        WEnum::Value(wl_pointer::ButtonState::Released) => {
                            state.region_press_held = false;
                            state.is_dragging = false;
                            state.is_resizing = false;
                            state.hover(state.edges_at(
                                state.pointer_x,
                                state.pointer_y,
                                state.pending_width,
                                state.pending_height,
                            ));
                        }
                        _ => {}
                    }
                }
            }
            wl_pointer::Event::Leave { .. } => {
                // The next enter sets the cursor again
                state.cursor = None;
                if !state.is_resizing {
                    state.in_resize_corner = false;
                }
                // Don't cancel drag/resize on leave: the pointer can outrun the window
            }
            _ => {}
        }
    }
}

impl_empty_dispatch!(ZwpRelativePointerManagerV1, (), WaylandState);
impl_empty_dispatch!(WpCursorShapeManagerV1, (), WaylandState);
impl_empty_dispatch!(WpCursorShapeDeviceV1, (), WaylandState);

impl Dispatch<ZwpRelativePointerV1, ()> for WaylandState {
    fn event(
        state: &mut Self,
        _proxy: &ZwpRelativePointerV1,
        event: zwp_relative_pointer_v1::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        if let zwp_relative_pointer_v1::Event::RelativeMotion { dx, dy, .. } = event {
            // Relative deltas don't change when the window moves, unlike surface coordinates
            if state.is_dragging {
                state.drag_accum_x += dx;
                state.drag_accum_y += dy;

                let (new_x, new_y) = state.snap.position(
                    state.drag_start_window_x + state.drag_accum_x as i32,
                    state.drag_start_window_y + state.drag_accum_y as i32,
                    state.width,
                    state.height,
                    state.output_origin(),
                );

                if let Some((out_x, out_y, _, _)) = state.bound_output_bounds {
                    let abs_x = out_x + new_x;
                    let abs_y = out_y + new_y;
                    if let Some(new_output_name) = state.check_cross_monitor(abs_x, abs_y) {
                        state.pending_output_rebind = Some(new_output_name);
                    }
                }

                state.update_position(new_x, new_y);
            }
        }
    }
}

impl_empty_dispatch!(ZxdgOutputManagerV1, (), WaylandState);

impl Dispatch<ZxdgOutputV1, u32> for WaylandState {
    fn event(
        state: &mut Self,
        _proxy: &ZxdgOutputV1,
        event: zxdg_output_v1::Event,
        name: &u32,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        let Some(info) = state.outputs.iter_mut().find(|(_, o)| o.name == *name).map(|(_, i)| i) else {
            return;
        };

        match event {
            zxdg_output_v1::Event::LogicalPosition { x, y } => {
                info.x = x;
                info.y = y;
            }
            zxdg_output_v1::Event::LogicalSize { width, height } => {
                info.xdg_logical_width = width;
                info.xdg_logical_height = height;
            }
            zxdg_output_v1::Event::Name { name: output_name } if !output_name.is_empty() => {
                info.connector_name = output_name;
            }
            zxdg_output_v1::Event::Description { description } => {
                info.description = description;
            }
            zxdg_output_v1::Event::Done => {
                info.xdg_done = true;
            }
            _ => {}
        }
    }
}
