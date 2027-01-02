pub(crate) const MIN_OVERLAY_SIZE: u32 = 50;
pub(crate) const MAX_OVERLAY_WIDTH: u32 = 2560;
pub(crate) const MAX_OVERLAY_HEIGHT: u32 = 2048;
pub(crate) const RESIZE_CORNER_SIZE: i32 = 20;
pub(crate) const RESIZE_EDGE_SIZE: i32 = 8;
pub(crate) const SNAP_GRID_SIZE: i32 = 10;

/// Half-open; window-local (top-left origin)
pub(crate) fn region_contains(region: Option<(i32, i32, u32, u32)>, x: f64, y: f64) -> bool {
    region.is_some_and(|(rx, ry, rw, rh)| {
        x >= rx as f64 && x < rx as f64 + rw as f64 && y >= ry as f64 && y < ry as f64 + rh as f64
    })
}

/// Right/bottom bands grab one axis, the corner both; the top-left never moves mid-resize
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(crate) struct ResizeEdges {
    pub right: bool,
    pub bottom: bool,
}

impl ResizeEdges {
    pub fn at(x: f64, y: f64, width: u32, height: u32) -> Self {
        let (w, h) = (width as f64, height as f64);
        let corner = RESIZE_CORNER_SIZE as f64;
        if x > w - corner && y > h - corner {
            return Self {
                right: true,
                bottom: true,
            };
        }
        let edge = RESIZE_EDGE_SIZE as f64;
        Self {
            right: x > w - edge,
            bottom: y > h - edge,
        }
    }

    pub(crate) fn any(self) -> bool {
        self.right || self.bottom
    }

    pub(crate) fn cursor(self, drag_enabled: bool) -> ResizeCursor {
        match (drag_enabled, self.right, self.bottom) {
            (false, ..) | (true, false, false) => ResizeCursor::Default,
            (true, true, false) => ResizeCursor::Horizontal,
            (true, false, true) => ResizeCursor::Vertical,
            (true, true, true) => ResizeCursor::Diagonal,
        }
    }

    pub(crate) fn mask<T: Default>(self, dx: T, dy: T) -> (T, T) {
        (
            if self.right { dx } else { T::default() },
            if self.bottom { dy } else { T::default() },
        )
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(crate) enum ResizeCursor {
    #[default]
    Default,
    Horizontal,
    Vertical,
    Diagonal,
}

pub mod snap;

#[cfg(all(unix, not(target_os = "macos")))]
pub mod wayland;

#[cfg(all(unix, not(target_os = "macos")))]
pub mod x11;

#[cfg(target_os = "windows")]
pub mod windows;

#[cfg(target_os = "macos")]
pub mod macos;

#[derive(Debug, Clone, PartialEq)]
pub struct MonitorInfo {
    pub id: String,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub is_primary: bool,
}

impl MonitorInfo {
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.x + self.width as i32 && y >= self.y && y < self.y + self.height as i32
    }

    pub fn overlaps(&self, x: i32, y: i32, width: u32, height: u32) -> bool {
        let rect_right = x + width as i32;
        let rect_bottom = y + height as i32;
        let mon_right = self.x + self.width as i32;
        let mon_bottom = self.y + self.height as i32;

        x < mon_right && rect_right > self.x && y < mon_bottom && rect_bottom > self.y
    }

    pub(crate) fn to_absolute(&self, rel_x: i32, rel_y: i32) -> (i32, i32) {
        (rel_x + self.x, rel_y + self.y)
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Virtual Screen (Multi-Monitor) Utilities
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy)]
pub struct VirtualScreenBounds {
    pub min_x: i32,
    pub min_y: i32,
    pub max_x: i32,
    pub max_y: i32,
}

impl VirtualScreenBounds {
    pub fn from_monitors(monitors: &[MonitorInfo]) -> Option<Self> {
        if monitors.is_empty() {
            return None;
        }

        let mut min_x = i32::MAX;
        let mut min_y = i32::MAX;
        let mut max_x = i32::MIN;
        let mut max_y = i32::MIN;

        for m in monitors {
            min_x = min_x.min(m.x);
            min_y = min_y.min(m.y);
            max_x = max_x.max(m.x + m.width as i32);
            max_y = max_y.max(m.y + m.height as i32);
        }

        Some(Self {
            min_x,
            min_y,
            max_x,
            max_y,
        })
    }

    pub fn clamp_position(&self, x: i32, y: i32, width: u32, height: u32) -> (i32, i32) {
        let clamped_x = x.clamp(self.min_x, (self.max_x - width as i32).max(self.min_x));
        let clamped_y = y.clamp(self.min_y, (self.max_y - height as i32).max(self.min_y));
        (clamped_x, clamped_y)
    }
}

pub fn clamp_to_virtual_screen(x: i32, y: i32, width: u32, height: u32, monitors: &[MonitorInfo]) -> (i32, i32) {
    VirtualScreenBounds::from_monitors(monitors)
        .map(|bounds| bounds.clamp_position(x, y, width, height))
        .unwrap_or((x, y))
}

pub fn ensure_visible_on_monitor(x: i32, y: i32, width: u32, height: u32, monitors: &[MonitorInfo]) -> (i32, i32) {
    if monitors.is_empty() {
        return (x, y);
    }

    if monitors.iter().any(|m| m.overlaps(x, y, width, height)) {
        return clamp_to_virtual_screen(x, y, width, height, monitors);
    }

    let center_x = x + width as i32 / 2;
    let center_y = y + height as i32 / 2;

    let nearest = monitors
        .iter()
        .min_by_key(|m| {
            let mx = (m.x + m.width as i32 / 2) as i64;
            let my = (m.y + m.height as i32 / 2) as i64;
            let dx = center_x as i64 - mx;
            let dy = center_y as i64 - my;
            dx * dx + dy * dy
        })
        .unwrap();

    let clamped_x = x.clamp(
        nearest.x,
        (nearest.x + nearest.width as i32 - width as i32).max(nearest.x),
    );
    let clamped_y = y.clamp(
        nearest.y,
        (nearest.y + nearest.height as i32 - height as i32).max(nearest.y),
    );
    (clamped_x, clamped_y)
}

pub fn find_monitor_at(x: i32, y: i32, width: u32, height: u32, monitors: &[MonitorInfo]) -> Option<&MonitorInfo> {
    if monitors.is_empty() {
        return None;
    }

    let center_x = x + (width as i32 / 2);
    let center_y = y + (height as i32 / 2);

    if let Some(m) = monitors.iter().find(|m| m.contains(center_x, center_y)) {
        return Some(m);
    }

    let mut best_monitor = None;
    let mut best_overlap = 0i64;

    for m in monitors {
        if m.overlaps(x, y, width, height) {
            let overlap_x = (x + width as i32).min(m.x + m.width as i32) - x.max(m.x);
            let overlap_y = (y + height as i32).min(m.y + m.height as i32) - y.max(m.y);
            let overlap_area = (overlap_x.max(0) as i64) * (overlap_y.max(0) as i64);

            if overlap_area > best_overlap {
                best_overlap = overlap_area;
                best_monitor = Some(m);
            }
        }
    }

    if best_monitor.is_some() {
        return best_monitor;
    }

    monitors.iter().find(|m| m.is_primary).or(monitors.first())
}

/// Copy drawn pixels into a window buffer, which stores blue first on every platform
fn copy_rgba_as_bgra(rgba: &[u8], bgra: &mut [u8]) {
    for (&[r, g, b, a], out) in rgba.as_chunks().0.iter().zip(bgra.as_chunks_mut().0) {
        *out = [b, g, r, a];
    }
}

#[derive(Debug, Clone)]
pub struct OverlayConfig {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    /// Used for window rules
    pub namespace: String,
    pub click_through: bool,
    /// Off for overlays that line up with game UI rather than other overlays
    pub snap_to_grid: bool,
    /// On Wayland selects the output; None or not found = compositor chooses
    pub target_monitor_id: Option<String>,
}

impl Default for OverlayConfig {
    fn default() -> Self {
        Self {
            x: 20,
            y: 20,
            width: 300,
            height: 150,
            namespace: "baras-overlay".to_string(),
            click_through: true,
            snap_to_grid: true,
            target_monitor_id: None,
        }
    }
}

#[derive(Debug)]
pub enum PlatformError {
    ConnectionFailed(String),
    UnsupportedFeature(String),
    BufferError(String),
    Other(String),
}

impl std::fmt::Display for PlatformError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PlatformError::ConnectionFailed(s) => write!(f, "Connection failed: {}", s),
            PlatformError::UnsupportedFeature(s) => write!(f, "Unsupported feature: {}", s),
            PlatformError::BufferError(s) => write!(f, "Buffer error: {}", s),
            PlatformError::Other(s) => write!(f, "Platform error: {}", s),
        }
    }
}

impl std::error::Error for PlatformError {}

pub trait OverlayPlatform: Sized {
    fn new(config: OverlayConfig) -> Result<Self, PlatformError>;

    fn width(&self) -> u32;

    fn height(&self) -> u32;

    fn x(&self) -> i32;

    fn y(&self) -> i32;

    fn take_position_dirty(&mut self) -> bool;

    fn set_position(&mut self, x: i32, y: i32);

    fn set_size(&mut self, width: u32, height: u32);

    fn set_click_through(&mut self, enabled: bool);

    /// Route one overlay-local rectangle to click handling instead of click-through or dragging.
    /// No default: a wrapper that forgot to forward this silently dropped every stepper click.
    fn set_interactive_region(&mut self, region: Option<(i32, i32, u32, u32)>);

    /// With click-through also off, clicks go to `take_pending_click()` instead of dragging (raid rearrange mode)
    fn set_drag_enabled(&mut self, enabled: bool);

    fn is_drag_enabled(&self) -> bool;

    fn take_pending_click(&mut self) -> Option<(f32, f32)>;

    fn is_region_press_held(&self) -> bool;

    fn in_resize_corner(&self) -> bool;

    fn is_resizing(&self) -> bool;

    fn pending_size(&self) -> Option<(u32, u32)>;

    fn is_interactive(&self) -> bool;

    /// Pixels per point. Sizes, positions and clicks are in points, `pixel_buffer` is in pixels
    fn scale(&self) -> f32 {
        1.0
    }

    fn pixel_size(&self) -> (u32, u32) {
        let pixels = |points: u32| (points as f32 * self.scale()).round() as u32;
        (pixels(self.width()), pixels(self.height()))
    }

    /// The buffer was replaced, e.g. on a display with another scale, and needs a new frame
    fn take_redraw(&mut self) -> bool {
        false
    }

    fn pixel_buffer(&mut self) -> Option<&mut [u8]>;

    fn commit(&mut self);

    fn poll_events(&mut self) -> bool;

    fn get_monitors(&self) -> Vec<MonitorInfo>;

    /// Uses the center, not the top-left, which grid snapping can push onto an adjacent monitor
    fn current_monitor(&self) -> Option<MonitorInfo> {
        let monitors = self.get_monitors();
        find_monitor_at(self.x(), self.y(), self.width(), self.height(), &monitors).cloned()
    }

    /// Where the user put the window. Not where it is when the system keeps it elsewhere, as after a display change
    fn home(&self) -> Home {
        home_at((self.x(), self.y()), self.current_monitor().as_ref())
    }

    fn current_monitor_id(&self) -> Option<String> {
        self.current_monitor().map(|m| m.id)
    }

    fn clamp_to_virtual_screen(&mut self) {
        let (x, y) = (self.x(), self.y());
        self.set_position(x, y);
    }

    fn run<F>(&mut self, mut render_callback: F)
    where
        F: FnMut(&mut Self),
    {
        while self.poll_events() {
            render_callback(self);
        }
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
pub use linux::LinuxOverlay as NativeOverlay;

#[cfg(target_os = "windows")]
pub use windows::WindowsOverlay as NativeOverlay;

#[cfg(target_os = "macos")]
pub use macos::MacOSOverlay as NativeOverlay;

#[cfg(all(unix, not(target_os = "macos")))]
pub fn get_all_monitors() -> Vec<MonitorInfo> {
    linux::get_all_monitors()
}

#[cfg(target_os = "windows")]
pub fn get_all_monitors() -> Vec<MonitorInfo> {
    windows::get_all_monitors()
}

#[cfg(target_os = "macos")]
pub fn get_all_monitors() -> Vec<MonitorInfo> {
    macos::get_all_monitors()
}

// ─────────────────────────────────────────────────────────────────────────────
// Linux Runtime Detection (Wayland vs X11)
// ─────────────────────────────────────────────────────────────────────────────

#[cfg(all(unix, not(target_os = "macos")))]
mod linux {
    use super::*;
    use std::sync::OnceLock;

    #[derive(Debug, Clone, Copy)]
    enum Backend {
        LayerShell,
        Xwayland,
        X11,
    }

    /// Layer-shell where offered; GNOME's Mutter has none, so overlays go to its Xwayland. Only probed
    /// when WAYLAND_DISPLAY names the compositor: connecting consumes a handed-over WAYLAND_SOCKET.
    fn backend() -> Backend {
        static BACKEND: OnceLock<Backend> = OnceLock::new();
        *BACKEND.get_or_init(|| {
            let backend = if std::env::var_os("WAYLAND_DISPLAY").is_none() {
                Backend::X11
            } else if wayland::has_layer_shell() {
                Backend::LayerShell
            } else {
                Backend::Xwayland
            };
            tracing::info!(
                ?backend,
                wayland_display = ?std::env::var_os("WAYLAND_DISPLAY"),
                display = ?std::env::var_os("DISPLAY"),
                "overlay window backend selected"
            );
            backend
        })
    }

    pub fn get_all_monitors() -> Vec<MonitorInfo> {
        match backend() {
            Backend::LayerShell => wayland::get_all_monitors(),
            Backend::Xwayland | Backend::X11 => x11::get_all_monitors(),
        }
    }

    pub enum LinuxOverlay {
        Wayland(wayland::WaylandOverlay),
        X11(x11::X11Overlay),
    }

    impl OverlayPlatform for LinuxOverlay {
        fn new(config: OverlayConfig) -> Result<Self, PlatformError> {
            match backend() {
                Backend::LayerShell => wayland::WaylandOverlay::new(config).map(LinuxOverlay::Wayland),
                Backend::Xwayland => match x11::X11Overlay::new(config) {
                    Ok(overlay) => Ok(LinuxOverlay::X11(overlay)),
                    Err(PlatformError::ConnectionFailed(reason)) => Err(PlatformError::UnsupportedFeature(format!(
                        "zwlr_layer_shell_v1, and no Xwayland to fall back to ({reason})"
                    ))),
                    Err(error) => Err(error),
                },
                Backend::X11 => x11::X11Overlay::new(config).map(LinuxOverlay::X11),
            }
        }

        fn width(&self) -> u32 {
            match self {
                Self::Wayland(w) => w.width(),
                Self::X11(x) => x.width(),
            }
        }

        fn height(&self) -> u32 {
            match self {
                Self::Wayland(w) => w.height(),
                Self::X11(x) => x.height(),
            }
        }

        fn x(&self) -> i32 {
            match self {
                Self::Wayland(w) => w.x(),
                Self::X11(x) => x.x(),
            }
        }

        fn y(&self) -> i32 {
            match self {
                Self::Wayland(w) => w.y(),
                Self::X11(x) => x.y(),
            }
        }

        fn take_position_dirty(&mut self) -> bool {
            match self {
                Self::Wayland(w) => w.take_position_dirty(),
                Self::X11(x) => x.take_position_dirty(),
            }
        }

        fn set_position(&mut self, x: i32, y: i32) {
            match self {
                Self::Wayland(w) => w.set_position(x, y),
                Self::X11(xo) => xo.set_position(x, y),
            }
        }

        fn set_size(&mut self, width: u32, height: u32) {
            match self {
                Self::Wayland(w) => w.set_size(width, height),
                Self::X11(x) => x.set_size(width, height),
            }
        }

        fn set_click_through(&mut self, enabled: bool) {
            match self {
                Self::Wayland(w) => w.set_click_through(enabled),
                Self::X11(x) => x.set_click_through(enabled),
            }
        }

        fn set_interactive_region(&mut self, region: Option<(i32, i32, u32, u32)>) {
            match self {
                Self::Wayland(w) => w.set_interactive_region(region),
                Self::X11(x) => x.set_interactive_region(region),
            }
        }

        fn set_drag_enabled(&mut self, enabled: bool) {
            match self {
                Self::Wayland(w) => w.set_drag_enabled(enabled),
                Self::X11(x) => x.set_drag_enabled(enabled),
            }
        }

        fn is_drag_enabled(&self) -> bool {
            match self {
                Self::Wayland(w) => w.is_drag_enabled(),
                Self::X11(x) => x.is_drag_enabled(),
            }
        }

        fn take_pending_click(&mut self) -> Option<(f32, f32)> {
            match self {
                Self::Wayland(w) => w.take_pending_click(),
                Self::X11(x) => x.take_pending_click(),
            }
        }

        fn is_region_press_held(&self) -> bool {
            match self {
                Self::Wayland(w) => w.is_region_press_held(),
                Self::X11(x) => x.is_region_press_held(),
            }
        }

        fn in_resize_corner(&self) -> bool {
            match self {
                Self::Wayland(w) => w.in_resize_corner(),
                Self::X11(x) => x.in_resize_corner(),
            }
        }

        fn is_resizing(&self) -> bool {
            match self {
                Self::Wayland(w) => w.is_resizing(),
                Self::X11(x) => x.is_resizing(),
            }
        }

        fn pending_size(&self) -> Option<(u32, u32)> {
            match self {
                Self::Wayland(w) => w.pending_size(),
                Self::X11(x) => x.pending_size(),
            }
        }

        fn is_interactive(&self) -> bool {
            match self {
                Self::Wayland(w) => w.is_interactive(),
                Self::X11(x) => x.is_interactive(),
            }
        }

        fn pixel_buffer(&mut self) -> Option<&mut [u8]> {
            match self {
                Self::Wayland(w) => w.pixel_buffer(),
                Self::X11(x) => x.pixel_buffer(),
            }
        }

        fn commit(&mut self) {
            match self {
                Self::Wayland(w) => w.commit(),
                Self::X11(x) => x.commit(),
            }
        }

        fn poll_events(&mut self) -> bool {
            match self {
                Self::Wayland(w) => w.poll_events(),
                Self::X11(x) => x.poll_events(),
            }
        }

        fn get_monitors(&self) -> Vec<MonitorInfo> {
            match self {
                Self::Wayland(w) => w.get_monitors(),
                Self::X11(x) => x.get_monitors(),
            }
        }
    }
}

pub fn find_monitor_by_id<'a>(monitors: &'a [MonitorInfo], id: Option<&str>) -> Option<&'a MonitorInfo> {
    if let Some(id) = id {
        if let Some(monitor) = monitors.iter().find(|m| m.id == id) {
            return Some(monitor);
        }
        // macOS ids were `screen-{index}` before they became display names
        #[cfg(target_os = "macos")]
        if let Some(monitor) = id
            .strip_prefix("screen-")
            .and_then(|i| i.parse::<usize>().ok())
            .and_then(|i| monitors.get(i))
        {
            return Some(monitor);
        }
    }
    monitors.iter().find(|m| m.is_primary).or(monitors.first())
}

/// A monitor and the position on it, as positions are saved
pub type Home = (Option<String>, i32, i32);

pub(crate) fn home_at((x, y): (i32, i32), monitor: Option<&MonitorInfo>) -> Home {
    match monitor {
        Some(m) => (Some(m.id.clone()), x - m.x, y - m.y),
        None => (None, x, y),
    }
}

pub fn resolve_absolute_position(
    relative_x: i32,
    relative_y: i32,
    monitor_id: Option<&str>,
    monitors: &[MonitorInfo],
) -> (i32, i32) {
    if let Some(monitor) = find_monitor_by_id(monitors, monitor_id) {
        monitor.to_absolute(relative_x, relative_y)
    } else {
        (relative_x, relative_y)
    }
}
