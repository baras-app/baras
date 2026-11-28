//! Windows platform implementation for overlay windows
//!
//! Uses Win32 API to create transparent, always-on-top overlay windows
//! with click-through support.
#![allow(clippy::too_many_arguments)]

// Debug logging macro - uses tracing for structured logging
macro_rules! overlay_log {
    ($($arg:tt)*) => {
        tracing::debug!(target: "win_overlay", "{}", format!($($arg)*));
    };
}

use std::mem;
use std::ptr;

use windows::Win32::Devices::Display::{
    DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
    DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_SOURCE_DEVICE_NAME, DISPLAYCONFIG_TARGET_DEVICE_NAME,
    DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QDC_ONLY_ACTIVE_PATHS, QueryDisplayConfig,
};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC,
    EnumDisplayMonitors, GetCurrentObject, GetDC, GetMonitorInfoW, HBITMAP, HDC, HMONITOR, MONITORINFOEXW, OBJ_BITMAP,
    ReleaseDC, SelectObject, SetDIBits,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GWL_EXSTYLE,
    GWLP_USERDATA, GetCursorPos, GetWindowLongPtrW, HCURSOR, HTCLIENT, HWND_TOPMOST, IDC_ARROW, IDC_SIZENS,
    IDC_SIZENWSE, IDC_SIZEWE, LoadCursorW, MA_NOACTIVATE, MSG, PM_REMOVE, PeekMessageW, RegisterClassExW,
    SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetCursor, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    TranslateMessage, ULW_ALPHA, UpdateLayeredWindow, WM_DESTROY, WM_ERASEBKGND, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_NCHITTEST, WM_QUIT, WM_SETCURSOR, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::PCWSTR;

use windows::Win32::Foundation::RECT;

use super::{MAX_OVERLAY_HEIGHT, MAX_OVERLAY_WIDTH, MIN_OVERLAY_SIZE, ResizeCursor, ResizeEdges};
use super::{MonitorInfo, OverlayConfig, OverlayPlatform, PlatformError};

// ─────────────────────────────────────────────────────────────────────────────
// Standalone Monitor Enumeration
// ─────────────────────────────────────────────────────────────────────────────

/// Raw monitor data collected during enumeration.
/// Defined at module level so it can be used by both the enum callback and processing code.
struct RawMonitor {
    device_name: String,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    is_primary: bool,
}

/// Callback for EnumDisplayMonitors - collects monitor info into a Vec<RawMonitor>
unsafe extern "system" fn enum_monitors_callback(
    hmonitor: HMONITOR,
    _hdc: HDC,
    _rect: *mut RECT,
    lparam: LPARAM,
) -> windows::core::BOOL {
    unsafe {
        let raw_monitors = &mut *(lparam.0 as *mut Vec<RawMonitor>);

        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = mem::size_of::<MONITORINFOEXW>() as u32;

        if GetMonitorInfoW(hmonitor, &mut info.monitorInfo) != false {
            let rc = info.monitorInfo.rcMonitor;

            // Convert device name (wide string) to String
            let name_len = info
                .szDevice
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(info.szDevice.len());
            let device_name = String::from_utf16_lossy(&info.szDevice[..name_len]);

            raw_monitors.push(RawMonitor {
                device_name,
                x: rc.left,
                y: rc.top,
                width: (rc.right - rc.left) as u32,
                height: (rc.bottom - rc.top) as u32,
                is_primary: info.monitorInfo.dwFlags & 1 != 0,
            });
        }

        windows::core::BOOL::from(true)
    }
}

/// Look up the stable hardware device path for a GDI display device name.
///
/// Uses the CCD API (`QueryDisplayConfig` + `DisplayConfigGetDeviceInfo`) to
/// obtain the monitor's kernel device interface path, e.g.:
/// `\\?\DISPLAY#DELA0B7#5&3a7fcf8c&0&UID8193#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}`
///
/// This path is stable across reboots, sleep/wake, and session changes because
/// it is derived from the monitor's EDID (manufacturer + product code) and the
/// PCI bus location of the adapter output — not from the GDI enumeration order.
///
/// # Arguments
/// * `gdi_device_name` — the `szDevice` string from `MONITORINFOEXW`, e.g. `\\.\DISPLAY2`
///
/// # Returns
/// `Some(path)` on success, `None` if the CCD API fails or returns no match
/// (e.g. virtual/headless displays, some VM drivers).
fn get_monitor_device_path(gdi_device_name: &str) -> Option<String> {
    unsafe {
        // Step 1: size the buffers
        let mut num_paths: u32 = 0;
        let mut num_modes: u32 = 0;
        let err = GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut num_paths, &mut num_modes);
        if err.0 != 0 {
            overlay_log!(
                "get_monitor_device_path: GetDisplayConfigBufferSizes failed (err={})",
                err.0
            );
            return None;
        }

        // Step 2: query the display config
        let mut paths = vec![windows::Win32::Devices::Display::DISPLAYCONFIG_PATH_INFO::default(); num_paths as usize];
        let mut modes = vec![windows::Win32::Devices::Display::DISPLAYCONFIG_MODE_INFO::default(); num_modes as usize];
        let err = QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut num_paths,
            paths.as_mut_ptr(),
            &mut num_modes,
            modes.as_mut_ptr(),
            None,
        );
        if err.0 != 0 {
            overlay_log!("get_monitor_device_path: QueryDisplayConfig failed (err={})", err.0);
            return None;
        }
        paths.truncate(num_paths as usize);

        // Normalise the GDI device name for comparison (trim null padding)
        let gdi_wide: Vec<u16> = gdi_device_name.encode_utf16().collect();

        // Step 3: for each path, get the source name and compare to gdi_device_name
        for path in &paths {
            let mut src_name = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                    size: mem::size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
                    adapterId: path.sourceInfo.adapterId,
                    id: path.sourceInfo.id,
                },
                ..Default::default()
            };
            let ret = DisplayConfigGetDeviceInfo(&mut src_name.header as *mut DISPLAYCONFIG_DEVICE_INFO_HEADER);
            if ret != 0 {
                continue;
            }

            // Convert viewGdiDeviceName ([u16; 32]) to a comparable slice
            let src_len = src_name
                .viewGdiDeviceName
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(src_name.viewGdiDeviceName.len());
            let src_slice = &src_name.viewGdiDeviceName[..src_len];

            if src_slice != gdi_wide.as_slice() {
                continue; // not the right source
            }

            // Step 4: found the matching source — now get the target device name
            let mut tgt_name = DISPLAYCONFIG_TARGET_DEVICE_NAME {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
                    size: mem::size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32,
                    adapterId: path.targetInfo.adapterId,
                    id: path.targetInfo.id,
                },
                ..Default::default()
            };
            let ret = DisplayConfigGetDeviceInfo(&mut tgt_name.header as *mut DISPLAYCONFIG_DEVICE_INFO_HEADER);
            if ret != 0 {
                overlay_log!(
                    "get_monitor_device_path: DisplayConfigGetDeviceInfo(target) failed (ret={})",
                    ret
                );
                return None;
            }

            // Convert monitorDevicePath ([u16; 128]) to String
            let path_len = tgt_name
                .monitorDevicePath
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(tgt_name.monitorDevicePath.len());
            if path_len == 0 {
                return None; // empty path — treat as unsupported
            }
            let device_path = String::from_utf16_lossy(&tgt_name.monitorDevicePath[..path_len]).to_string();
            return Some(device_path);
        }

        overlay_log!(
            "get_monitor_device_path: no path matched GDI device '{}'",
            gdi_device_name
        );
        None
    }
}

/// Convert raw monitor data to MonitorInfo with stable hardware-path-based IDs.
///
/// ID priority:
///   1. `monitorDevicePath` from CCD API — stable hardware identity tied to
///      EDID manufacturer/product and PCI bus location.
///   2. Geometry fingerprint `"WxH@X,Y"` — stable as long as the user does not
///      rearrange monitors in Display Settings; used when the CCD API is
///      unavailable (VMs, some headless drivers).
///
/// The raw GDI device name (`\\.\DISPLAYn`) is intentionally NOT used as the
/// ID because Windows can reassign those numbers between sessions.
fn raw_monitors_to_info(raw_monitors: Vec<RawMonitor>) -> Vec<MonitorInfo> {
    raw_monitors
        .into_iter()
        .map(|raw| {
            // Try CCD API first for a hardware-stable path, fall back to geometry fingerprint.
            let id = get_monitor_device_path(&raw.device_name).unwrap_or_else(|| {
                overlay_log!(
                    "raw_monitors_to_info: CCD path unavailable for '{}', using geometry fingerprint",
                    raw.device_name
                );
                format!("{}x{}@{},{}", raw.width, raw.height, raw.x, raw.y)
            });
            MonitorInfo {
                id,
                name: raw.device_name,
                x: raw.x,
                y: raw.y,
                width: raw.width,
                height: raw.height,
                is_primary: raw.is_primary,
            }
        })
        .collect()
}

/// Get all connected monitors without requiring an existing overlay window.
/// This is useful for converting saved relative positions to absolute before spawning.
pub fn get_all_monitors() -> Vec<MonitorInfo> {
    overlay_log!("get_all_monitors: enumerating displays...");
    let mut raw_monitors: Vec<RawMonitor> = Vec::new();

    unsafe {
        let raw_ptr = &mut raw_monitors as *mut Vec<RawMonitor>;
        let result = EnumDisplayMonitors(None, None, Some(enum_monitors_callback), LPARAM(raw_ptr as isize));
        overlay_log!("get_all_monitors: EnumDisplayMonitors returned {:?}", result);
    }

    let monitors = raw_monitors_to_info(raw_monitors);
    for m in &monitors {
        overlay_log!(
            "  Monitor: id='{}' pos=({},{}) size={}x{} primary={}",
            m.id,
            m.x,
            m.y,
            m.width,
            m.height,
            m.is_primary
        );
    }
    overlay_log!("get_all_monitors: found {} monitors", monitors.len());
    monitors
}

/// Windows overlay implementation
pub struct WindowsOverlay {
    hwnd: HWND,
    hdc_mem: HDC,
    width: u32,
    height: u32,
    x: i32,
    y: i32,
    pixel_data: Vec<u8>,
    bgra_buffer: Vec<u8>, // Pre-allocated buffer for RGBA->BGRA conversion
    content_dirty: bool,  // Track if pixel content changed
    click_through: bool,
    snap: super::snap::Snap,
    position_dirty: bool,

    // Interaction state
    pointer_x: i32,
    pointer_y: i32,
    is_dragging: bool,
    is_resizing: bool,
    in_resize_corner: bool,
    resize_edges: ResizeEdges,
    cursor: ResizeCursor,
    drag_enabled: bool,
    pending_click: Option<(f32, f32)>,
    region_press_held: bool,
    /// Sub-rectangle that stays clickable while click-through is on.
    interactive_region: Option<(i32, i32, u32, u32)>,
    // WS_EX_TRANSPARENT is toggled when this changes.
    region_hot: bool,
    // Drag tracking - uses screen coordinates for stable movement
    drag_start_screen_x: i32,
    drag_start_screen_y: i32,
    drag_start_win_x: i32,
    drag_start_win_y: i32,
    // Resize tracking - uses client coordinates (size changes, not position)
    resize_start_x: i32,
    resize_start_y: i32,
    pending_width: u32,
    pending_height: u32,
    running: bool,
}

// NOTE: WindowsOverlay intentionally does NOT implement Send.
// Win32 HWND handles must be used from the thread that created them.
// The message queue is tied to the creating thread, so SetWindowLongPtrW,
// PeekMessageW, and other window operations fail when called from a different thread.
//
// The spawn_overlay_with_factory function creates the overlay INSIDE the spawned
// thread to ensure correct threading.

impl WindowsOverlay {
    fn register_class() -> Result<(), PlatformError> {
        unsafe {
            let class_name = wide_string("BarasOverlayClass");
            let hinstance =
                GetModuleHandleW(None).map_err(|e| PlatformError::Other(format!("GetModuleHandleW failed: {}", e)))?;

            let wc = WNDCLASSEXW {
                cbSize: mem::size_of::<WNDCLASSEXW>() as u32,
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(window_proc),
                hInstance: hinstance.into(),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: PCWSTR(class_name.as_ptr()),
                ..Default::default()
            };

            let atom = RegisterClassExW(&wc);
            if atom == 0 {
                // Class may already be registered, which is fine
                let err = std::io::Error::last_os_error();
                if err.raw_os_error() != Some(1410) {
                    // ERROR_CLASS_ALREADY_EXISTS
                    return Err(PlatformError::Other(format!("RegisterClassExW failed: {}", err)));
                }
            }
        }
        Ok(())
    }

    fn create_dib_section(&mut self) -> Result<(), PlatformError> {
        unsafe {
            let hdc_screen = GetDC(None);

            if !self.hdc_mem.is_invalid() {
                let _ = DeleteDC(self.hdc_mem);
            }

            self.hdc_mem = CreateCompatibleDC(Some(hdc_screen));
            if self.hdc_mem.is_invalid() {
                ReleaseDC(None, hdc_screen);
                return Err(PlatformError::BufferError("CreateCompatibleDC failed".to_string()));
            }

            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: self.width as i32,
                    biHeight: -(self.height as i32), // Top-down DIB
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };

            let mut bits: *mut std::ffi::c_void = ptr::null_mut();
            let hbitmap = CreateDIBSection(Some(hdc_screen), &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
                .map_err(|e| PlatformError::BufferError(format!("CreateDIBSection failed: {}", e)))?;

            SelectObject(self.hdc_mem, hbitmap.into());
            ReleaseDC(None, hdc_screen);

            // Resize pixel buffers
            let size = (self.width * self.height * 4) as usize;
            self.pixel_data.resize(size, 0);
            self.bgra_buffer.resize(size, 0);
            self.content_dirty = true;
        }
        Ok(())
    }

    fn update_layered_window(&mut self) {
        // Skip expensive pixel operations if content hasn't changed
        if !self.content_dirty {
            return;
        }
        self.content_dirty = false;

        unsafe {
            let hdc_screen = GetDC(None);

            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: self.width as i32,
                    biHeight: -(self.height as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };

            // Convert RGBA to BGRA using pre-allocated buffer (no allocation!)
            for (i, chunk) in self.pixel_data.chunks(4).enumerate() {
                let offset = i * 4;
                if chunk.len() == 4 && offset + 3 < self.bgra_buffer.len() {
                    self.bgra_buffer[offset] = chunk[2]; // B
                    self.bgra_buffer[offset + 1] = chunk[1]; // G
                    self.bgra_buffer[offset + 2] = chunk[0]; // R
                    self.bgra_buffer[offset + 3] = chunk[3]; // A
                }
            }

            // Get the bitmap handle from the DC
            let hgdiobj = GetCurrentObject(self.hdc_mem, OBJ_BITMAP);
            let hbitmap = HBITMAP(hgdiobj.0);
            SetDIBits(
                Some(self.hdc_mem),
                hbitmap,
                0,
                self.height,
                self.bgra_buffer.as_ptr() as *const _,
                &bmi,
                DIB_RGB_COLORS,
            );

            // Use UpdateLayeredWindow for per-pixel alpha
            let pt_src = POINT { x: 0, y: 0 };
            let pt_dst = POINT { x: self.x, y: self.y };
            let size = windows::Win32::Foundation::SIZE {
                cx: self.width as i32,
                cy: self.height as i32,
            };
            let blend = windows::Win32::Graphics::Gdi::BLENDFUNCTION {
                BlendOp: 0, // AC_SRC_OVER
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: 1, // AC_SRC_ALPHA
            };

            let _ = UpdateLayeredWindow(
                self.hwnd,
                Some(hdc_screen),
                Some(&pt_dst),
                Some(&size),
                Some(self.hdc_mem),
                Some(&pt_src),
                windows::Win32::Foundation::COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );

            ReleaseDC(None, hdc_screen);
        }
    }

    fn resize_edges_at(&self, x: i32, y: i32) -> ResizeEdges {
        ResizeEdges::at(x as f64, y as f64, self.width, self.height)
    }

    /// The pointer is over `edges`: light the grip and match the cursor
    fn hover(&mut self, edges: ResizeEdges) {
        // Mid-resize the grabbed edges hold, wherever the pointer is
        let edges = if self.is_resizing { self.resize_edges } else { edges };
        self.in_resize_corner = edges.any();
        let cursor = edges.cursor(self.drag_enabled && !self.click_through);
        if cursor == self.cursor {
            return;
        }
        self.cursor = cursor;
        let id = match cursor {
            ResizeCursor::Default => IDC_ARROW,
            ResizeCursor::Horizontal => IDC_SIZEWE,
            ResizeCursor::Vertical => IDC_SIZENS,
            ResizeCursor::Diagonal => IDC_SIZENWSE,
        };
        unsafe {
            let handle = LoadCursorW(None, id).unwrap_or_default();
            // window_proc re-applies it on WM_SETCURSOR, which would otherwise
            // reset the class arrow on every move
            SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, handle.0 as isize);
            SetCursor(Some(handle));
        }
    }

    fn is_in_interactive_region(&self, x: i32, y: i32) -> bool {
        self.interactive_region
            .is_some_and(|(rx, ry, rw, rh)| x >= rx && x < rx + rw as i32 && y >= ry && y < ry + rh as i32)
    }

    fn update_extended_style(&self) {
        overlay_log!(
            "HWND={:?}: update_extended_style called, click_through={}",
            self.hwnd,
            self.click_through
        );
        unsafe {
            // Make sure overlay interaction does not steal focus from SWTOR.
            let mut ex_style = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            if self.click_through && !self.region_hot {
                ex_style |= WS_EX_TRANSPARENT;
            }
            overlay_log!("  Setting extended style to {:#x}", ex_style.0);
            SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, ex_style.0 as isize);
            overlay_log!("  SetWindowLongPtrW completed");
        }
    }

    /// Update partial click-through from the current cursor position.
    fn update_region_hot(&mut self) {
        if self.interactive_region.is_none() {
            if self.region_hot {
                self.region_hot = false;
                self.update_extended_style();
            }
            return;
        }

        if !self.click_through {
            return;
        }

        let mut pt = POINT::default();
        if unsafe { GetCursorPos(&mut pt) }.is_err() {
            return;
        }

        let lx = pt.x - self.x;
        let ly = pt.y - self.y;
        let inside = self.is_in_interactive_region(lx, ly);

        if inside != self.region_hot {
            self.region_hot = inside;
            self.update_extended_style();
        }
    }
}

impl OverlayPlatform for WindowsOverlay {
    fn new(config: OverlayConfig) -> Result<Self, PlatformError> {
        overlay_log!("=== Creating new overlay: '{}' ===", config.namespace);
        overlay_log!(
            "  Config: pos=({},{}) size={}x{} click_through={} target_monitor={:?}",
            config.x,
            config.y,
            config.width,
            config.height,
            config.click_through,
            config.target_monitor_id
        );

        Self::register_class()?;
        overlay_log!("  Window class registered");

        // Convert relative position to absolute screen coordinates
        // Uses the shared resolution function for consistent fallback behavior
        let monitors = get_all_monitors();
        let (raw_x, raw_y) =
            super::resolve_absolute_position(config.x, config.y, config.target_monitor_id.as_deref(), &monitors);
        // Clamp to ensure the overlay is visible on an actual monitor,
        // not in a dead zone between monitors of different dimensions.
        let (abs_x, abs_y) = super::ensure_visible_on_monitor(raw_x, raw_y, config.width, config.height, &monitors);
        overlay_log!(
            "  Absolute position: ({},{}) target_monitor={:?}{}",
            abs_x,
            abs_y,
            config.target_monitor_id,
            if (abs_x, abs_y) != (raw_x, raw_y) {
                format!(" (clamped from ({},{}))", raw_x, raw_y)
            } else {
                String::new()
            }
        );

        let hwnd = unsafe {
            let class_name = wide_string("BarasOverlayClass");
            let window_name = wide_string(&config.namespace);
            let hinstance = GetModuleHandleW(None).map_err(|e| {
                overlay_log!("  ERROR: GetModuleHandleW failed: {}", e);
                PlatformError::Other(format!("GetModuleHandleW failed: {}", e))
            })?;

            let mut ex_style = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            if config.click_through {
                ex_style |= WS_EX_TRANSPARENT;
            }
            overlay_log!("  Extended style: {:#x}", ex_style.0);

            let hwnd = CreateWindowExW(
                ex_style,
                PCWSTR(class_name.as_ptr()),
                PCWSTR(window_name.as_ptr()),
                WS_POPUP,
                abs_x,
                abs_y,
                config.width as i32,
                config.height as i32,
                None,
                None,
                Some(hinstance.into()),
                None,
            )
            .map_err(|e| {
                overlay_log!("  ERROR: CreateWindowExW failed: {}", e);
                PlatformError::Other(format!("CreateWindowExW failed: {}", e))
            })?;

            overlay_log!("  Window created: HWND={:?}", hwnd);
            hwnd
        };

        let mut overlay = Self {
            hwnd,
            hdc_mem: HDC::default(),
            width: config.width,
            height: config.height,
            x: abs_x,
            y: abs_y,
            pixel_data: vec![0u8; (config.width * config.height * 4) as usize],
            bgra_buffer: vec![0u8; (config.width * config.height * 4) as usize],
            content_dirty: true, // Initial render needed
            click_through: config.click_through,
            snap: super::snap::Snap::new(&config.namespace, config.snap_to_grid),
            position_dirty: false,
            pointer_x: 0,
            pointer_y: 0,
            is_dragging: false,
            is_resizing: false,
            in_resize_corner: false,
            resize_edges: ResizeEdges::default(),
            cursor: ResizeCursor::Default,
            drag_enabled: true,
            pending_click: None,
            region_press_held: false,
            interactive_region: None,
            region_hot: false,
            drag_start_screen_x: 0,
            drag_start_screen_y: 0,
            drag_start_win_x: abs_x,
            drag_start_win_y: abs_y,
            resize_start_x: 0,
            resize_start_y: 0,
            pending_width: config.width,
            pending_height: config.height,
            running: true,
        };

        overlay.create_dib_section()?;
        overlay_log!("  DIB section created");

        // Show window
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
        overlay_log!("  Window shown");
        overlay_log!("=== Overlay '{}' created successfully ===", config.namespace);

        Ok(overlay)
    }

    fn width(&self) -> u32 {
        self.width
    }

    fn height(&self) -> u32 {
        self.height
    }

    fn x(&self) -> i32 {
        self.x
    }

    fn y(&self) -> i32 {
        self.y
    }

    fn take_position_dirty(&mut self) -> bool {
        let dirty = self.position_dirty;
        self.position_dirty = false;
        dirty
    }

    fn set_position(&mut self, x: i32, y: i32) {
        // Clamp position to virtual screen bounds (all monitors combined)
        let monitors = self.get_monitors();
        let (clamped_x, clamped_y) = super::clamp_to_virtual_screen(x, y, self.width, self.height, &monitors);

        // Skip if position unchanged
        if clamped_x == self.x && clamped_y == self.y {
            return;
        }
        self.x = clamped_x;
        self.y = clamped_y;
        self.position_dirty = true;
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                clamped_x,
                clamped_y,
                0,
                0,
                SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }

    fn set_size(&mut self, width: u32, height: u32) {
        if width == self.width && height == self.height {
            return;
        }
        self.width = width;
        self.height = height;
        self.pending_width = width;
        self.pending_height = height;

        let _ = self.create_dib_section();

        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                width as i32,
                height as i32,
                SWP_NOMOVE | SWP_NOACTIVATE,
            );
        }
    }

    fn set_click_through(&mut self, enabled: bool) {
        overlay_log!(
            "HWND={:?}: set_click_through({}) - was {}",
            self.hwnd,
            enabled,
            self.click_through
        );
        self.click_through = enabled;
        self.region_hot = false;
        self.update_extended_style();

        if enabled {
            self.is_dragging = false;
            self.is_resizing = false;
            self.hover(ResizeEdges::default());
        }
        overlay_log!(
            "HWND={:?}: click_through mode now {}",
            self.hwnd,
            if enabled { "LOCKED" } else { "INTERACTIVE" }
        );
    }

    fn set_interactive_region(&mut self, region: Option<(i32, i32, u32, u32)>) {
        if self.interactive_region == region {
            return;
        }
        self.interactive_region = region;
        if region.is_none() && self.region_hot {
            self.region_hot = false;
            self.update_extended_style();
        }
    }

    fn set_drag_enabled(&mut self, enabled: bool) {
        overlay_log!("HWND={:?}: set_drag_enabled({})", self.hwnd, enabled);
        self.drag_enabled = enabled;
        if !enabled {
            // Cancel any in-progress drag
            self.is_dragging = false;
            // Back to the arrow; move mode picks its cursor up on the next move
            self.hover(ResizeEdges::default());
        }
    }

    fn is_drag_enabled(&self) -> bool {
        self.drag_enabled
    }

    fn take_pending_click(&mut self) -> Option<(f32, f32)> {
        self.pending_click.take()
    }

    fn is_region_press_held(&self) -> bool {
        self.region_press_held
    }

    fn in_resize_corner(&self) -> bool {
        self.in_resize_corner
    }

    fn is_resizing(&self) -> bool {
        self.is_resizing
    }

    fn pending_size(&self) -> Option<(u32, u32)> {
        if self.is_resizing {
            Some((self.pending_width, self.pending_height))
        } else {
            None
        }
    }

    fn is_interactive(&self) -> bool {
        !self.click_through
    }

    fn pixel_buffer(&mut self) -> Option<&mut [u8]> {
        self.content_dirty = true; // Assume caller will modify the buffer
        Some(&mut self.pixel_data)
    }

    fn commit(&mut self) {
        self.update_layered_window();
    }

    fn poll_events(&mut self) -> bool {
        self.update_region_hot();

        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, Some(self.hwnd), 0, 0, PM_REMOVE) != false {
                if msg.message == WM_QUIT {
                    overlay_log!("HWND={:?}: Received WM_QUIT - exiting", self.hwnd);
                    self.running = false;
                    return false;
                }

                // Handle mouse messages for drag/resize
                match msg.message {
                    WM_LBUTTONDOWN if self.click_through && self.region_hot => {
                        let x = (msg.lParam.0 & 0xFFFF) as i16 as i32;
                        let y = ((msg.lParam.0 >> 16) & 0xFFFF) as i16 as i32;
                        overlay_log!(
                            "HWND={:?}: WM_LBUTTONDOWN at ({},{}) in interactive region",
                            self.hwnd,
                            x,
                            y
                        );
                        self.pending_click = Some((x as f32, y as f32));
                        // Capture so the release reaches us even off the window, ending a hold
                        self.region_press_held = true;
                        let _ = SetCapture(self.hwnd);
                    }
                    WM_LBUTTONDOWN if !self.click_through => {
                        let x = (msg.lParam.0 & 0xFFFF) as i16 as i32;
                        let y = ((msg.lParam.0 >> 16) & 0xFFFF) as i16 as i32;
                        overlay_log!(
                            "HWND={:?}: WM_LBUTTONDOWN at ({},{}) drag_enabled={}",
                            self.hwnd,
                            x,
                            y,
                            self.drag_enabled
                        );

                        // Resize and drag are only available when drag_enabled (move mode)
                        // When drag_enabled=false (rearrange mode), all clicks go to the overlay
                        if self.drag_enabled {
                            if self.is_in_interactive_region(x, y) {
                                overlay_log!("  Click is inside the interactive region");
                                self.pending_click = Some((x as f32, y as f32));
                                self.region_press_held = true;
                                let _ = SetCapture(self.hwnd);
                            } else if self.resize_edges_at(x, y).any() {
                                overlay_log!("  Starting resize");
                                self.is_resizing = true;
                                self.resize_edges = self.resize_edges_at(x, y);
                                self.pending_width = self.width;
                                self.pending_height = self.height;
                                self.resize_start_x = x;
                                self.resize_start_y = y;
                                let _ = SetCapture(self.hwnd);
                            } else {
                                overlay_log!("  Starting drag");
                                self.is_dragging = true;
                                // Use screen coordinates for stable drag
                                let mut pt = POINT::default();
                                let _ = GetCursorPos(&mut pt);
                                self.drag_start_screen_x = pt.x;
                                self.drag_start_screen_y = pt.y;
                                self.drag_start_win_x = self.x;
                                self.drag_start_win_y = self.y;
                                let _ = SetCapture(self.hwnd);
                            }
                        } else {
                            // Drag disabled (rearrange mode) - report click to overlay
                            overlay_log!("  Storing pending click for overlay");
                            self.pending_click = Some((x as f32, y as f32));
                        }
                    }
                    WM_LBUTTONUP => {
                        if self.is_dragging || self.is_resizing {
                            overlay_log!("HWND={:?}: WM_LBUTTONUP - ending drag/resize", self.hwnd);
                        }
                        // Size is updated live during resize, no need to apply on release
                        self.region_press_held = false;
                        self.is_dragging = false;
                        self.is_resizing = false;
                        let _ = ReleaseCapture();
                        self.hover(self.resize_edges_at(self.pointer_x, self.pointer_y));
                    }
                    WM_MOUSEMOVE if !self.click_through => {
                        let x = (msg.lParam.0 & 0xFFFF) as i16 as i32;
                        let y = ((msg.lParam.0 >> 16) & 0xFFFF) as i16 as i32;
                        self.pointer_x = x;
                        self.pointer_y = y;

                        if !self.is_resizing && !self.is_dragging {
                            self.hover(self.resize_edges_at(x, y));
                        }

                        if self.is_dragging {
                            // Use screen coordinates for stable drag (no oscillation)
                            let mut pt = POINT::default();
                            let _ = GetCursorPos(&mut pt);
                            let dx = pt.x - self.drag_start_screen_x;
                            let dy = pt.y - self.drag_start_screen_y;
                            let (x, y) = self.snap.position(
                                self.drag_start_win_x + dx,
                                self.drag_start_win_y + dy,
                                self.width,
                                self.height,
                                (0, 0),
                            );
                            self.set_position(x, y);
                        } else if self.is_resizing {
                            // Resize uses client coordinates (size changes, position doesn't)
                            let (dx, dy) = self.resize_edges.mask(x - self.resize_start_x, y - self.resize_start_y);
                            let raw_w = (self.pending_width as i32 + dx)
                                .max(MIN_OVERLAY_SIZE as i32)
                                .min(MAX_OVERLAY_WIDTH as i32) as u32;
                            let raw_h = (self.pending_height as i32 + dy)
                                .max(MIN_OVERLAY_SIZE as i32)
                                .min(MAX_OVERLAY_HEIGHT as i32) as u32;
                            let (snapped_w, snapped_h) =
                                self.snap.size(self.x, self.y, raw_w, raw_h, self.resize_edges, (0, 0));

                            // Live resize - update immediately for visual feedback
                            if snapped_w != self.width || snapped_h != self.height {
                                self.set_size(snapped_w, snapped_h);
                                // Restore raw values for accurate delta accumulation
                                self.pending_width = raw_w;
                                self.pending_height = raw_h;
                                // Update resize start for next delta
                                self.resize_start_x = x;
                                self.resize_start_y = y;
                            }
                        }
                    }
                    WM_DESTROY => {
                        overlay_log!("HWND={:?}: Received WM_DESTROY - exiting!", self.hwnd);
                        self.running = false;
                        return false;
                    }
                    _ => {
                        // Log unexpected messages for debugging (but not too verbose)
                        // Common messages to ignore: WM_NCHITTEST (132), WM_SETCURSOR (32), WM_PAINT (15)
                        if msg.message != 132 && msg.message != 32 && msg.message != 15 && msg.message != 512 {
                            overlay_log!("HWND={:?}: Unhandled message: {}", self.hwnd, msg.message);
                        }
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
            }
        }
        self.running
    }

    fn get_monitors(&self) -> Vec<MonitorInfo> {
        // Reuse the standalone function for consistency
        get_all_monitors()
    }
}

impl Drop for WindowsOverlay {
    fn drop(&mut self) {
        overlay_log!("HWND={:?}: Drop called - cleaning up overlay", self.hwnd);
        unsafe {
            if !self.hdc_mem.is_invalid() {
                overlay_log!("  Deleting memory DC");
                let _ = DeleteDC(self.hdc_mem);
            }
            if !self.hwnd.is_invalid() {
                overlay_log!("  Destroying window");
                let _ = DestroyWindow(self.hwnd);
            }
        }
        overlay_log!("HWND={:?}: Drop complete", self.hwnd);
    }
}

/// Window procedure for overlay windows
unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        // A overlay still receives mouse input, but never takes
        // focus from the SWTOR when being clicked.
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_NCHITTEST => {
            // Return HTTRANSPARENT for click-through when in locked mode
            // The actual click-through is handled by WS_EX_TRANSPARENT style
            LRESULT(HTCLIENT as isize)
        }
        WM_ERASEBKGND => LRESULT(1), // Don't erase background
        // Keep the cursor `hover` picked (stored in GWLP_USERDATA) instead of
        // the class arrow; unset until the first hover
        WM_SETCURSOR if (lparam.0 & 0xFFFF) as u32 == HTCLIENT => {
            let handle = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) };
            if handle == 0 {
                return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
            }
            unsafe { SetCursor(Some(HCURSOR(handle as *mut _))) };
            LRESULT(1)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// Convert a &str to a null-terminated wide string
fn wide_string(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}
