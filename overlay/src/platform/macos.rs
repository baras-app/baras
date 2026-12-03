//! macOS platform implementation for overlay windows
//!
//! Uses objc2-app-kit for transparent, always-on-top overlay windows
//! with click-through support.

use std::cell::Cell;
use std::ffi::c_void;

// objc2 core
use objc2::rc::Retained;
use objc2::{ClassType, DeclaredClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};

// objc2-foundation types
use objc2_foundation::{NSPoint, NSRect, NSSize};

// objc2-app-kit types
use objc2_app_kit::{
    NSBackingStoreType, NSColor, NSCursor, NSCursorFrameResizeDirections, NSCursorFrameResizePosition, NSEvent,
    NSGraphicsContext, NSScreen, NSScreenSaverWindowLevel, NSWindow, NSWindowCollectionBehavior, NSWindowStyleMask,
};

// Keep core-graphics for CGContext operations
use core_graphics::base::{kCGBitmapByteOrder32Little, kCGImageAlphaPremultipliedFirst};
use core_graphics::color_space::CGColorSpace;
use core_graphics::context::CGContext;

use super::{MAX_OVERLAY_HEIGHT, MAX_OVERLAY_WIDTH, MIN_OVERLAY_SIZE, ResizeCursor, ResizeEdges, region_contains};
use super::{MonitorInfo, OverlayConfig, OverlayPlatform, PlatformError};

// ─────────────────────────────────────────────────────────────────────────────
// Standalone Monitor Enumeration
// ─────────────────────────────────────────────────────────────────────────────

pub fn get_all_monitors() -> Vec<MonitorInfo> {
    match MainThreadMarker::new() {
        Some(mtm) => monitors_on_main(mtm),
        // AppKit is main-thread only: callers on async tasks hop over
        // SAFETY: the closure runs on the main queue
        None => dispatch::Queue::main().exec_sync(|| monitors_on_main(unsafe { MainThreadMarker::new_unchecked() })),
    }
}

/// Height of the menu-bar screen, which anchors global coordinates (`mainScreen`
/// is the screen with focus, and would shift every position with it)
fn origin_screen_height(mtm: MainThreadMarker) -> Option<f64> {
    NSScreen::screens(mtm).iter().next().map(|s| s.frame().size.height)
}

fn monitors_on_main(mtm: MainThreadMarker) -> Vec<MonitorInfo> {
    let screens = NSScreen::screens(mtm);
    let Some(origin_height) = origin_screen_height(mtm) else {
        return Vec::new();
    };

    let names: Vec<String> = screens.iter().map(|s| s.localizedName().to_string()).collect();
    screens
        .iter()
        .zip(names.iter())
        .enumerate()
        .map(|(i, (screen, name))| {
            let frame = screen.frame();
            // The name survives screens being added or reordered; the index only
            // tells two identical displays apart
            let id = if names.iter().filter(|n| *n == name).count() > 1 {
                format!("{name} ({i})")
            } else {
                name.clone()
            };

            // macOS origin is bottom-left, convert to top-left
            let y = origin_height - frame.origin.y - frame.size.height;

            MonitorInfo {
                id,
                name: name.clone(),
                x: frame.origin.x as i32,
                y: y as i32,
                width: frame.size.width as u32,
                height: frame.size.height as u32,
                is_primary: i == 0,
            }
        })
        .collect()
}

// ─────────────────────────────────────────────────────────────────────────────
// Custom NSView for rendering
// ─────────────────────────────────────────────────────────────────────────────

/// Instance variables for BarasOverlayView.
/// Uses Cell<T> for interior mutability since objc2 methods take &self.
#[derive(Default)]
pub struct BarasOverlayViewIvars {
    pixel_data: Cell<*mut c_void>,
    buffer_width: Cell<u32>,
    buffer_height: Cell<u32>,
    // Mouse event state - communicated back to MacOSOverlay
    mouse_down: Cell<bool>,
    mouse_up: Cell<bool>,
    mouse_dragged: Cell<bool>,
    mouse_x: Cell<f64>,
    mouse_y: Cell<f64>,
    // Tracks whether mouse_x/mouse_y have been populated by a real event.
    // Prevents the default (0.0, 0.0) — a valid window corner — from being
    // confused with "no mouse data yet".
    has_mouse_position: Cell<bool>,
    // Global mouse location for drag calculations
    global_mouse_x: Cell<f64>,
    global_mouse_y: Cell<f64>,
}

// SAFETY: BarasOverlayView is only used on the main thread (AppKit requirement)
// and pixel_data pointer is only accessed during drawRect: which is single-threaded.
// The raw pointer points to MacOSOverlay's bgra_buffer which lives for the overlay lifetime.
unsafe impl Send for BarasOverlayViewIvars {}
unsafe impl Sync for BarasOverlayViewIvars {}

define_class!(
    // SAFETY: NSView permits subclassing for custom drawing.
    // We override drawRect: and isOpaque, both designed to be overridden.
    // We do not implement Drop - cleanup happens via Objective-C mechanisms.
    #[unsafe(super(objc2_app_kit::NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "BarasOverlayView"]
    #[ivars = BarasOverlayViewIvars]
    pub struct BarasOverlayView;

    impl BarasOverlayView {
        /// Draw the overlay content from the pixel buffer.
        /// NSRect implements Encode trait - validated at compile time by objc2.
        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty_rect: NSRect) {
            let ivars = self.ivars();
            let pixel_ptr = ivars.pixel_data.get();
            let width = ivars.buffer_width.get();
            let height = ivars.buffer_height.get();

            if pixel_ptr.is_null() || width == 0 || height == 0 {
                return;
            }

            unsafe {
                let bounds: NSRect = msg_send![self, bounds];
                let color_space = CGColorSpace::create_device_rgb();

                // Create CGContext from our pixel buffer (BGRA format)
                // kCGBitmapByteOrder32Little | kCGImageAlphaPremultipliedFirst = BGRA on little-endian
                let ctx = CGContext::create_bitmap_context(
                    Some(pixel_ptr),
                    width as usize,
                    height as usize,
                    8,
                    (width * 4) as usize,
                    &color_space,
                    kCGBitmapByteOrder32Little | kCGImageAlphaPremultipliedFirst,
                );

                // create_image returns Option<CGImage>
                if let Some(image) = ctx.create_image() {
                    // Get current graphics context using objc2-app-kit
                    // NSGraphicsContext::currentContext() returns Option<Retained<NSGraphicsContext>>
                    if let Some(ns_ctx) = NSGraphicsContext::currentContext() {
                        // Bridge to core-graphics CGContext:
                        // NSGraphicsContext.CGContext returns the underlying CGContextRef
                        let cg_ctx_ptr: *mut c_void = msg_send![&*ns_ctx, CGContext];

                        if !cg_ctx_ptr.is_null() {
                            // core-graphics CGContext wraps the raw CGContextRef
                            let cg_ctx = CGContext::from_existing_context_ptr(
                                cg_ctx_ptr as *mut core_graphics::sys::CGContext,
                            );

                            cg_ctx.draw_image(
                                core_graphics::geometry::CGRect::new(
                                    &core_graphics::geometry::CGPoint::new(0.0, 0.0),
                                    &core_graphics::geometry::CGSize::new(
                                        bounds.size.width,
                                        bounds.size.height,
                                    ),
                                ),
                                &image,
                            );
                        }
                    }
                }
            }
        }

        /// Report that the view is not opaque to enable transparency.
        #[unsafe(method(isOpaque))]
        fn is_opaque(&self) -> bool {
            false
        }

        /// Handle mouse down events
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            let ivars = self.ivars();
            let loc = event.locationInWindow();
            let global_loc = NSEvent::mouseLocation();

            ivars.mouse_down.set(true);
            ivars.mouse_x.set(loc.x);
            ivars.mouse_y.set(loc.y);
            ivars.has_mouse_position.set(true);
            ivars.global_mouse_x.set(global_loc.x);
            ivars.global_mouse_y.set(global_loc.y);
        }

        /// Handle mouse up events
        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, _event: &NSEvent) {
            let ivars = self.ivars();
            ivars.mouse_up.set(true);
        }

        /// Handle mouse dragged events
        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            let ivars = self.ivars();
            let loc = event.locationInWindow();
            let global_loc = NSEvent::mouseLocation();

            ivars.mouse_dragged.set(true);
            ivars.mouse_x.set(loc.x);
            ivars.mouse_y.set(loc.y);
            ivars.has_mouse_position.set(true);
            ivars.global_mouse_x.set(global_loc.x);
            ivars.global_mouse_y.set(global_loc.y);
        }

        /// Handle mouse moved events (for resize corner detection)
        #[unsafe(method(mouseMoved:))]
        fn mouse_moved(&self, event: &NSEvent) {
            let ivars = self.ivars();
            let loc = event.locationInWindow();

            ivars.mouse_x.set(loc.x);
            ivars.mouse_y.set(loc.y);
            ivars.has_mouse_position.set(true);
        }

        /// Allow the view to be first responder to receive key/mouse events
        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }
    }
);

impl BarasOverlayView {
    /// Create a new BarasOverlayView with the given frame.
    fn new(frame: NSRect, mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm);
        let ivars = BarasOverlayViewIvars::default();
        // SAFETY: Calling NSView's initWithFrame: designated initializer
        unsafe { msg_send![super(this.set_ivars(ivars)), initWithFrame: frame] }
    }

    /// Update the pixel buffer pointer and dimensions.
    fn set_pixel_data(&self, data: *mut c_void, width: u32, height: u32) {
        let ivars = self.ivars();
        ivars.pixel_data.set(data);
        ivars.buffer_width.set(width);
        ivars.buffer_height.set(height);
    }

    /// Take mouse down event if any (clears the flag)
    fn take_mouse_down(&self) -> Option<(f64, f64, f64, f64)> {
        let ivars = self.ivars();
        if ivars.mouse_down.get() {
            ivars.mouse_down.set(false);
            Some((
                ivars.mouse_x.get(),
                ivars.mouse_y.get(),
                ivars.global_mouse_x.get(),
                ivars.global_mouse_y.get(),
            ))
        } else {
            None
        }
    }

    /// Take mouse up event if any (clears the flag)
    fn take_mouse_up(&self) -> bool {
        let ivars = self.ivars();
        if ivars.mouse_up.get() {
            ivars.mouse_up.set(false);
            true
        } else {
            false
        }
    }

    /// Take mouse dragged event if any (clears the flag)
    fn take_mouse_dragged(&self) -> Option<(f64, f64, f64, f64)> {
        let ivars = self.ivars();
        if ivars.mouse_dragged.get() {
            ivars.mouse_dragged.set(false);
            Some((
                ivars.mouse_x.get(),
                ivars.mouse_y.get(),
                ivars.global_mouse_x.get(),
                ivars.global_mouse_y.get(),
            ))
        } else {
            None
        }
    }

    /// Get current mouse position in view, or `None` if no event has landed yet.
    fn mouse_position(&self) -> Option<(f64, f64)> {
        let ivars = self.ivars();
        ivars
            .has_mouse_position
            .get()
            .then(|| (ivars.mouse_x.get(), ivars.mouse_y.get()))
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// macOS Overlay Implementation
// ─────────────────────────────────────────────────────────────────────────────

pub struct MacOSOverlay {
    window: Retained<NSWindow>,
    view: Retained<BarasOverlayView>,
    width: u32,
    height: u32,
    x: i32,
    y: i32,
    pixel_data: Vec<u8>,  // RGBA from renderer
    bgra_buffer: Vec<u8>, // BGRA for Core Graphics

    // Interaction state
    click_through: bool,
    snap: super::snap::Snap,
    drag_enabled: bool,
    is_dragging: bool,
    is_resizing: bool,
    in_resize_corner: bool,
    resize_edges: ResizeEdges,
    cursor: ResizeCursor,
    position_dirty: bool,
    pending_click: Option<(f32, f32)>,
    region_press_held: bool,
    interactive_region: Option<(i32, i32, u32, u32)>,

    // Drag tracking
    drag_start_x: f64,
    drag_start_y: f64,
    drag_start_win_x: i32,
    drag_start_win_y: i32,

    // Resize tracking
    resize_start_x: f64,
    resize_start_y: f64,
    pending_width: u32,
    pending_height: u32,

    running: bool,
    main_screen_height: f64, // For coordinate conversion
}

impl MacOSOverlay {
    fn convert_y(&self, y: i32, height: u32) -> f64 {
        // Convert top-left origin to bottom-left origin
        self.main_screen_height - y as f64 - height as f64
    }

    fn update_view_buffer(&mut self) {
        self.view
            .set_pixel_data(self.bgra_buffer.as_mut_ptr() as *mut c_void, self.width, self.height);
    }

    fn is_in_interactive_region(&self, x: f64, y: f64) -> bool {
        region_contains(self.interactive_region, x, y)
    }

    /// `y` from the top, like the other backends; the interactive region wins over the resize bands
    fn resize_edges_at(&self, x: f64, y: f64) -> ResizeEdges {
        if self.is_in_interactive_region(x, y) {
            return ResizeEdges::default();
        }
        ResizeEdges::at(x, y, self.width, self.height)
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
        ns_cursor(cursor).set();
    }
}

impl OverlayPlatform for MacOSOverlay {
    fn new(config: OverlayConfig) -> Result<Self, PlatformError> {
        // SAFETY: objc2-app-kit operations require running on the main thread.
        // For overlay use cases, we're always on the main thread during init.
        let mtm = unsafe { MainThreadMarker::new_unchecked() };

        unsafe {
            // Activation policy is owned by the main Tauri app (Regular) — don't
            // touch it here. Setting it per-overlay would strip the host app's
            // Dock icon and menu bar.

            let main_screen_height =
                origin_screen_height(mtm).ok_or_else(|| PlatformError::Other("No screen".into()))?;

            // Saved positions are relative to their monitor; keep the window on a monitor
            let monitors = monitors_on_main(mtm);
            let (raw_x, raw_y) =
                super::resolve_absolute_position(config.x, config.y, config.target_monitor_id.as_deref(), &monitors);
            let (x, y) = super::ensure_visible_on_monitor(raw_x, raw_y, config.width, config.height, &monitors);

            // Convert position from top-left to bottom-left origin
            let macos_y = main_screen_height - y as f64 - config.height as f64;

            let rect = NSRect::new(
                NSPoint::new(x as f64, macos_y),
                NSSize::new(config.width as f64, config.height as f64),
            );

            // Create borderless window using objc2-app-kit
            let window: Retained<NSWindow> = {
                let alloc = NSWindow::alloc(mtm);
                NSWindow::initWithContentRect_styleMask_backing_defer(
                    alloc,
                    rect,
                    NSWindowStyleMask::Borderless,
                    NSBackingStoreType::Buffered,
                    false,
                )
            };

            // CRITICAL: Prevent window from being released when closed (MAC-04)
            // This is required for correct memory management when not using a window controller
            window.setReleasedWhenClosed(false);

            // Float above menus, fullscreen game chrome, Mission Control, etc.
            // NSStatusWindowLevel (25) used to suffice but macOS 15+ moved
            // system UI above it; NSScreenSaverWindowLevel (1000) is the
            // canonical ceiling for game overlays (still below the lock
            // screen and accessibility tech).
            window.setLevel(NSScreenSaverWindowLevel);
            window.setBackgroundColor(Some(&NSColor::clearColor()));
            window.setOpaque(false);
            window.setHasShadow(false);
            window.setIgnoresMouseEvents(config.click_through);
            window.setAcceptsMouseMovedEvents(true);

            // Follow the user across Spaces, survive fullscreen games, and
            // stay out of Cmd-Tab / Mission Control / window cycling.
            window.setCollectionBehavior(
                NSWindowCollectionBehavior::CanJoinAllSpaces
                    | NSWindowCollectionBehavior::Stationary
                    | NSWindowCollectionBehavior::IgnoresCycle
                    | NSWindowCollectionBehavior::Transient
                    | NSWindowCollectionBehavior::FullScreenAuxiliary,
            );

            // Create custom view using our define_class! defined view
            let view = BarasOverlayView::new(rect, mtm);

            // Set view as window's content. orderFrontRegardless shows the
            // overlay without activating the app or stealing key status from
            // the main Tauri window or the game.
            window.setContentView(Some(&view));
            window.orderFrontRegardless();

            let size = (config.width * config.height * 4) as usize;
            let mut overlay = MacOSOverlay {
                window,
                view,
                width: config.width,
                height: config.height,
                x,
                y,
                pixel_data: vec![0u8; size],
                bgra_buffer: vec![0u8; size],
                click_through: config.click_through,
                snap: super::snap::Snap::new(&config.namespace, config.snap_to_grid),
                drag_enabled: true,
                is_dragging: false,
                is_resizing: false,
                in_resize_corner: false,
                resize_edges: ResizeEdges::default(),
                cursor: ResizeCursor::Default,
                position_dirty: false,
                pending_click: None,
                region_press_held: false,
                interactive_region: None,
                drag_start_x: 0.0,
                drag_start_y: 0.0,
                drag_start_win_x: x,
                drag_start_win_y: y,
                resize_start_x: 0.0,
                resize_start_y: 0.0,
                pending_width: config.width,
                pending_height: config.height,
                running: true,
                main_screen_height,
            };

            overlay.update_view_buffer();

            Ok(overlay)
        }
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
        std::mem::take(&mut self.position_dirty)
    }

    fn set_position(&mut self, x: i32, y: i32) {
        let monitors = self.get_monitors();
        // The pending size is the window's frame: mid drag-resize the buffer lags it
        let (width, height) = (self.pending_width, self.pending_height);
        let (cx, cy) = super::clamp_to_virtual_screen(x, y, width, height, &monitors);

        if cx == self.x && cy == self.y {
            return;
        }

        self.x = cx;
        self.y = cy;
        self.position_dirty = true;

        let macos_y = self.convert_y(cy, height);
        let point = NSPoint::new(cx as f64, macos_y);
        self.window.setFrameOrigin(point);
    }

    fn set_size(&mut self, width: u32, height: u32) {
        if width == self.width && height == self.height {
            return;
        }

        // During resize, only update window frame - defer buffer resize to reduce tearing
        // The actual buffer resize happens when resize completes (is_resizing becomes false)
        let macos_y = self.convert_y(self.y, height);
        let rect = NSRect::new(
            NSPoint::new(self.x as f64, macos_y),
            NSSize::new(width as f64, height as f64),
        );
        self.window.setFrame_display(rect, false); // false = don't redisplay yet

        // Update view frame
        let view_rect = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(width as f64, height as f64));
        self.view.setFrame(view_rect);

        self.pending_width = width;
        self.pending_height = height;
        // Only a drag-resize defers the buffer; a resize from the app applies now
        if !self.is_resizing {
            self.finalize_size();
        }
    }

    /// Finalize resize by updating buffers - called when resize completes
    fn finalize_size(&mut self) {
        let width = self.pending_width;
        let height = self.pending_height;

        if width == self.width && height == self.height {
            return;
        }

        self.width = width;
        self.height = height;

        let size = (width * height * 4) as usize;
        self.pixel_data.resize(size, 0);
        self.bgra_buffer.resize(size, 0);

        self.update_view_buffer();
    }

    fn set_click_through(&mut self, enabled: bool) {
        self.click_through = enabled;
        self.window.setIgnoresMouseEvents(enabled);

        if enabled {
            self.is_dragging = false;
            self.is_resizing = false;
            self.hover(ResizeEdges::default());
        }
    }

    fn set_interactive_region(&mut self, region: Option<(i32, i32, u32, u32)>) {
        self.interactive_region = region;
    }

    fn set_drag_enabled(&mut self, enabled: bool) {
        self.drag_enabled = enabled;
        if !enabled {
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
        self.is_resizing.then_some((self.pending_width, self.pending_height))
    }

    fn is_interactive(&self) -> bool {
        !self.click_through
    }

    fn pixel_buffer(&mut self) -> Option<&mut [u8]> {
        Some(&mut self.pixel_data)
    }

    fn commit(&mut self) {
        // Convert RGBA to BGRA (tiny-skia already produces premultiplied alpha,
        // so we just need to swap channels - no additional premultiplication!).
        // as_chunks + zip lets LLVM elide bounds checks and autovectorize
        // the swizzle; both buffers are always pixel-aligned and equal length.
        for (src, dst) in self
            .pixel_data
            .as_chunks::<4>()
            .0
            .iter()
            .zip(self.bgra_buffer.as_chunks_mut::<4>().0)
        {
            dst[0] = src[2]; // B
            dst[1] = src[1]; // G
            dst[2] = src[0]; // R
            dst[3] = src[3]; // A
        }

        self.view.setNeedsDisplay(true);
    }

    fn poll_events(&mut self) -> bool {
        // Process mouse events from the view's responder chain handlers
        // This approach works with Tauri because events come through AppKit's
        // normal dispatch rather than us competing for the event queue.

        if !self.click_through {
            // Handle mouse down
            if let Some((loc_x, loc_y, global_x, global_y)) = self.view.take_mouse_down() {
                // Convert from bottom-left to top-left within window
                let x = loc_x;
                let y = self.height as f64 - loc_y;

                if self.drag_enabled {
                    let edges = self.resize_edges_at(x, y);
                    if self.is_in_interactive_region(x, y) {
                        self.pending_click = Some((x as f32, y as f32));
                        self.region_press_held = true;
                    } else if edges.any() {
                        self.is_resizing = true;
                        self.resize_edges = edges;
                        self.pending_width = self.width;
                        self.pending_height = self.height;
                        self.resize_start_x = loc_x;
                        self.resize_start_y = loc_y;
                    } else {
                        self.is_dragging = true;
                        self.drag_start_x = global_x;
                        self.drag_start_y = global_y;
                        self.drag_start_win_x = self.x;
                        self.drag_start_win_y = self.y;
                    }
                } else {
                    self.pending_click = Some((x as f32, y as f32));
                }
            }

            // Handle mouse up
            if self.view.take_mouse_up() {
                self.region_press_held = false;
                self.is_dragging = false;
                if self.is_resizing {
                    self.is_resizing = false;
                    // pending_* holds the raw drag size; keep the snapped size the frame shows
                    let shown = self.view.frame().size;
                    self.pending_width = shown.width as u32;
                    self.pending_height = shown.height as u32;
                    // Finalize the resize - update buffers now that resize is complete
                    self.finalize_size();
                }
            }

            // Handle mouse dragged
            if let Some((loc_x, loc_y, global_x, global_y)) = self.view.take_mouse_dragged() {
                let x = loc_x;
                let y = self.height as f64 - loc_y;

                if !self.is_resizing && !self.is_dragging {
                    self.hover(self.resize_edges_at(x, y));
                }

                if self.is_dragging {
                    let dx = global_x - self.drag_start_x;
                    let dy = self.drag_start_y - global_y; // Flip Y
                    let (x, y) = self.snap.position(
                        self.drag_start_win_x + dx as i32,
                        self.drag_start_win_y + dy as i32,
                        self.width,
                        self.height,
                        (0, 0),
                    );
                    self.set_position(x, y);
                } else if self.is_resizing {
                    let (dx, dy) = self
                        .resize_edges
                        .mask(loc_x - self.resize_start_x, self.resize_start_y - loc_y); // Flip Y

                    let raw_w = (self.pending_width as i32 + dx as i32)
                        .clamp(MIN_OVERLAY_SIZE as i32, MAX_OVERLAY_WIDTH as i32)
                        as u32;
                    let raw_h = (self.pending_height as i32 + dy as i32)
                        .clamp(MIN_OVERLAY_SIZE as i32, MAX_OVERLAY_HEIGHT as i32)
                        as u32;
                    let (snapped_w, snapped_h) =
                        self.snap.size(self.x, self.y, raw_w, raw_h, self.resize_edges, (0, 0));

                    if snapped_w != self.width || snapped_h != self.height {
                        self.set_size(snapped_w, snapped_h);
                        // Restore raw values for accurate delta accumulation
                        self.pending_width = raw_w;
                        self.pending_height = raw_h;
                        self.resize_start_x = loc_x;
                        self.resize_start_y = loc_y;
                    }
                }
            }

            // Update resize corner state from current mouse position (only
            // once a real mouse event has populated it — (0, 0) is a valid
            // window corner, not a sentinel).
            if let Some((mouse_x, mouse_y)) = self.view.mouse_position()
                && !self.is_resizing
                && !self.is_dragging
            {
                let y = self.height as f64 - mouse_y;
                self.hover(self.resize_edges_at(mouse_x, y));
            }
        }

        self.running
    }

    fn get_monitors(&self) -> Vec<MonitorInfo> {
        get_all_monitors()
    }
}

/// AppKit cursor for a resize hover: macOS 15's frame-resize cursors (which
/// include a diagonal) when present, else the older edge cursors and a crosshair
#[allow(deprecated)]
fn ns_cursor(cursor: ResizeCursor) -> Retained<NSCursor> {
    let position = match cursor {
        ResizeCursor::Default => return NSCursor::arrowCursor(),
        ResizeCursor::Horizontal => NSCursorFrameResizePosition::Right,
        ResizeCursor::Vertical => NSCursorFrameResizePosition::Bottom,
        ResizeCursor::Diagonal => NSCursorFrameResizePosition::BottomRight,
    };
    // A class method, so ask the metaclass
    let frame_cursors = NSCursor::class()
        .metaclass()
        .responds_to(sel!(frameResizeCursorFromPosition:inDirections:));
    if frame_cursors {
        return NSCursor::frameResizeCursorFromPosition_inDirections(position, NSCursorFrameResizeDirections::All);
    }
    match cursor {
        ResizeCursor::Horizontal => NSCursor::resizeLeftRightCursor(),
        ResizeCursor::Vertical => NSCursor::resizeUpDownCursor(),
        _ => NSCursor::crosshairCursor(),
    }
}

impl Drop for MacOSOverlay {
    fn drop(&mut self) {
        self.window.close();
    }
}
