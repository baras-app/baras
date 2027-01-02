//! Each overlay draws on its own thread. Only the window, its view and its layer live on the main thread,
//! which AppKit requires: changes to them are queued there, and nothing here waits for it after creation.

mod present;
mod screens;
mod view;

use std::mem::ManuallyDrop;
use std::sync::Arc;

use dispatch2::{DispatchQueue, MainThreadBound, run_on_main};
use objc2::rc::Retained;
use objc2::{ClassType, MainThreadMarker, MainThreadOnly, sel};
use objc2_app_kit::{
    NSBackingStoreType, NSColor, NSCursor, NSCursorFrameResizeDirections, NSCursorFrameResizePosition, NSPanel,
    NSScreenSaverWindowLevel, NSWindowAnimationBehavior, NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use objc2_quartz_core::{CALayer, CATransaction, kCAGravityTopLeft};

use super::{
    Home, MAX_OVERLAY_HEIGHT, MAX_OVERLAY_WIDTH, MIN_OVERLAY_SIZE, ResizeCursor, ResizeEdges, region_contains,
};
use super::{MonitorInfo, OverlayConfig, OverlayPlatform, PlatformError};
use present::Presenter;
pub use screens::get_all_monitors;
use view::{Input, OverlayView, Point, Pointer, Shared};

// ─────────────────────────────────────────────────────────────────────────────
// Main Thread
// ─────────────────────────────────────────────────────────────────────────────

struct Ui {
    window: Retained<NSPanel>,
    layer: Retained<CALayer>,
}

struct MainUi(Arc<MainThreadBound<Ui>>);

impl MainUi {
    fn run(&self, work: impl FnOnce(&Ui) + Send + 'static) {
        let ui = self.0.clone();
        DispatchQueue::main().exec_async(move || {
            if let Some(mtm) = MainThreadMarker::new() {
                work(ui.get(mtm));
            }
        });
    }
}

impl Ui {
    fn new(frame: NSRect, click_through: bool, shared: Arc<Shared>, mtm: MainThreadMarker) -> Self {
        // Activation policy belongs to the Tauri app: setting it here strips its Dock icon and menu bar

        // Since macOS 10.14 only a panel can float over another app's fullscreen Space.
        // Non-activating: a click leaves the game focused (Wine lowers its fullscreen window when it loses focus)
        let window = NSPanel::initWithContentRect_styleMask_backing_defer(
            NSPanel::alloc(mtm),
            frame,
            NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
            NSBackingStoreType::Buffered,
            false,
        );

        // SAFETY: the window is only ever closed by us, and `Ui` still holds it then
        unsafe { window.setReleasedWhenClosed(false) };
        // Panels hide with their app by default, and Cmd+H hides its windows. In this order: the first resets the second
        window.setHidesOnDeactivate(false);
        window.setCanHide(false);
        // Only keeps the system from moving it when displays change: `follow_screen_change` does that
        window.setMovable(false);
        window.setAnimationBehavior(NSWindowAnimationBehavior::None);

        // macOS 15+ moved system UI above NSStatusWindowLevel; this is still below the lock screen
        window.setLevel(NSScreenSaverWindowLevel);
        window.setBackgroundColor(Some(&NSColor::clearColor()));
        window.setOpaque(false);
        window.setHasShadow(false);
        window.setIgnoresMouseEvents(click_through);

        // Follow across Spaces and fullscreen games; stay out of Cmd-Tab / Mission Control
        window.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::CanJoinAllApplications
                | NSWindowCollectionBehavior::Stationary
                | NSWindowCollectionBehavior::IgnoresCycle
                | NSWindowCollectionBehavior::FullScreenAuxiliary,
        );

        let view = OverlayView::new(NSRect::new(NSPoint::new(0.0, 0.0), frame.size), shared.clone(), mtm);
        let layer = CALayer::new();
        // The default stretches the old frame to the new size while the window is being resized
        // SAFETY: a constant of the framework
        layer.setContentsGravity(unsafe { kCAGravityTopLeft });
        // Before setWantsLayer: this order makes the layer ours, and AppKit never draws into it
        view.setLayer(Some(&layer));
        view.setWantsLayer(true);
        window.setContentView(Some(&view));

        // Shows the overlay without activating the app or taking the keyboard
        window.orderFrontRegardless();
        shared.set_scale(window.backingScaleFactor());
        Self { window, layer }
    }
}

/// AppKit measures from the bottom of the menu-bar screen, up
fn to_frame((x, y): (i32, i32), (width, height): (u32, u32), monitors: &[MonitorInfo]) -> NSRect {
    let origin_height = monitors.first().map_or(0, |m| m.height as i32);
    NSRect::new(
        NSPoint::new(f64::from(x), f64::from(origin_height - y - height as i32)),
        NSSize::new(f64::from(width), f64::from(height)),
    )
}

// ─────────────────────────────────────────────────────────────────────────────
// Overlay
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Copy)]
enum Grab {
    Move {
        pointer: Point,
        window: (i32, i32),
    },
    Resize {
        pointer: Point,
        size: (u32, u32),
        edges: ResizeEdges,
    },
    /// Of the interactive region
    Press,
}

pub struct MacOSOverlay {
    /// Dropped on the main thread
    ui: ManuallyDrop<MainUi>,
    shared: Arc<Shared>,
    presenter: Presenter,

    width: u32,
    height: u32,
    x: i32,
    y: i32,
    scale: f32,
    /// Kept while its monitor is gone or has another resolution, so the overlay returns to its place
    home: Home,
    screens: u64,

    pixel_data: Vec<u8>,
    /// `pixel_data` holds a finished frame that found no free surface
    unsent: bool,
    redraw: bool,

    click_through: bool,
    snap: super::snap::Snap,
    drag_enabled: bool,
    grab: Option<Grab>,
    hovered: ResizeEdges,
    /// The one set last, None once the pointer has left: the next window sets its own
    cursor: Option<ResizeCursor>,
    position_dirty: bool,
    pending_click: Option<(f32, f32)>,
    interactive_region: Option<(i32, i32, u32, u32)>,
}

impl MacOSOverlay {
    fn place(&mut self, x: i32, y: i32, monitors: &[MonitorInfo]) {
        (self.x, self.y) = super::ensure_visible_on_monitor(x, y, self.width, self.height, monitors);
        self.position_dirty = true;
        self.update_frame(monitors);
    }

    fn update_frame(&self, monitors: &[MonitorInfo]) {
        let frame = to_frame((self.x, self.y), (self.width, self.height), monitors);
        self.ui.run(move |ui| {
            // The layer follows its view, and would animate there
            CATransaction::begin();
            CATransaction::setDisableActions(true);
            ui.window.setFrame_display(frame, false);
            CATransaction::commit();
        });
    }

    /// Monitors come, go and change resolution, which also moves the origin every position is measured from
    fn follow_screen_change(&mut self) {
        let screens = screens::generation();
        // A drag ends with a new home
        if screens == self.screens || self.grab.is_some() {
            return;
        }
        self.screens = screens;
        let monitors = get_all_monitors();
        // All displays asleep
        if monitors.is_empty() {
            return;
        }
        let (x, y) = self.resolve_home(&monitors);
        self.place(x, y, &monitors);
    }

    fn resolve_home(&self, monitors: &[MonitorInfo]) -> (i32, i32) {
        let (monitor, x, y) = &self.home;
        super::resolve_absolute_position(*x, *y, monitor.as_deref(), monitors)
    }

    fn home_at(&self, x: i32, y: i32, monitors: &[MonitorInfo]) -> Home {
        super::home_at((x, y), super::find_monitor_at(x, y, self.width, self.height, monitors))
    }

    fn resize_buffer(&mut self) {
        let (width, height) = self.pixel_size();
        self.pixel_data.clear();
        self.pixel_data.resize((width * height * 4) as usize, 0);
        self.unsent = false;
        self.redraw = true;
    }

    fn present(&mut self) {
        let size = self.pixel_size();
        self.unsent = !self.presenter.present(&self.pixel_data, size, self.scale, &self.ui);
    }

    /// The interactive region wins over the resize bands
    fn resize_edges_at(&self, (x, y): Point) -> ResizeEdges {
        if region_contains(self.interactive_region, x, y) {
            return ResizeEdges::default();
        }
        ResizeEdges::at(x, y, self.width, self.height)
    }

    fn hover(&mut self, edges: ResizeEdges) {
        self.hovered = edges;
        let cursor = edges.cursor(self.drag_enabled && !self.click_through);
        if self.cursor.replace(cursor) != Some(cursor) {
            self.ui.run(move |_| ns_cursor(cursor).set());
        }
    }

    fn leave(&mut self) {
        self.hovered = ResizeEdges::default();
        if self.cursor.take().is_some_and(|cursor| cursor != ResizeCursor::Default) {
            self.ui.run(|_| ns_cursor(ResizeCursor::Default).set());
        }
    }

    fn handle(&mut self, input: Input) {
        match input {
            Input::Down(pointer) => self.press(pointer),
            Input::Drag(pointer) => self.drag(pointer),
            Input::Up(pointer) => {
                self.grab = None;
                let (x, y) = pointer.in_window;
                // Snapping can leave the edge short of the pointer
                if region_contains(Some((0, 0, self.width, self.height)), x, y) {
                    self.hover(self.resize_edges_at(pointer.in_window));
                } else {
                    self.leave();
                }
            }
            Input::Move(pointer) => self.hover(self.resize_edges_at(pointer.in_window)),
            // While a button is held the grabbed edges stay, wherever the pointer is
            Input::Leave if self.grab.is_none() => self.leave(),
            Input::Leave => {}
        }
    }

    fn press(&mut self, Pointer { in_window, on_screen }: Pointer) {
        let (x, y) = in_window;
        let in_region = region_contains(self.interactive_region, x, y);
        if in_region || !self.drag_enabled {
            self.pending_click = Some((x as f32, y as f32));
            self.grab = (in_region && self.drag_enabled).then_some(Grab::Press);
            return;
        }
        let edges = self.resize_edges_at(in_window);
        self.hover(edges);
        self.grab = Some(if edges.any() {
            Grab::Resize {
                pointer: on_screen,
                size: (self.width, self.height),
                edges,
            }
        } else {
            Grab::Move {
                pointer: on_screen,
                window: (self.x, self.y),
            }
        });
    }

    fn drag(&mut self, Pointer { on_screen, .. }: Pointer) {
        match self.grab {
            Some(Grab::Move { pointer, window }) => {
                let x = window.0 + (on_screen.0 - pointer.0) as i32;
                let y = window.1 + (on_screen.1 - pointer.1) as i32;
                let (x, y) = self.snap.position(x, y, self.width, self.height, (0, 0));
                if (x, y) != (self.x, self.y) {
                    let monitors = get_all_monitors();
                    self.place(x, y, &monitors);
                    self.home = self.home_at(self.x, self.y, &monitors);
                }
            }
            Some(Grab::Resize { pointer, size, edges }) => {
                let (dx, dy) = edges.mask(on_screen.0 - pointer.0, on_screen.1 - pointer.1);
                let resized = |from: u32, by: f64, max: u32| {
                    (from as i32 + by as i32).clamp(MIN_OVERLAY_SIZE as i32, max as i32) as u32
                };
                let width = resized(size.0, dx, MAX_OVERLAY_WIDTH);
                let height = resized(size.1, dy, MAX_OVERLAY_HEIGHT);
                let (width, height) = self.snap.size(self.x, self.y, width, height, edges, (0, 0));
                self.set_size(width, height);
            }
            Some(Grab::Press) | None => {}
        }
    }
}

impl OverlayPlatform for MacOSOverlay {
    fn new(config: OverlayConfig) -> Result<Self, PlatformError> {
        let screens = screens::generation();
        let monitors = get_all_monitors();
        if monitors.is_empty() {
            return Err(PlatformError::Other("No screen".into()));
        }
        let (width, height) = (config.width, config.height);
        let (x, y) =
            super::resolve_absolute_position(config.x, config.y, config.target_monitor_id.as_deref(), &monitors);
        let (x, y) = super::ensure_visible_on_monitor(x, y, width, height, &monitors);

        let shared = Arc::new(Shared::default());
        let frame = to_frame((x, y), (width, height), &monitors);
        let ui = run_on_main({
            let shared = shared.clone();
            move |mtm| MainThreadBound::new(Ui::new(frame, config.click_through, shared, mtm), mtm)
        });

        let mut overlay = Self {
            ui: ManuallyDrop::new(MainUi(Arc::new(ui))),
            scale: shared.scale(),
            shared,
            presenter: Presenter::default(),
            width,
            height,
            x,
            y,
            home: (config.target_monitor_id, config.x, config.y),
            screens,
            pixel_data: Vec::new(),
            unsent: false,
            redraw: false,
            click_through: config.click_through,
            snap: super::snap::Snap::new(&config.namespace, config.snap_to_grid),
            drag_enabled: true,
            grab: None,
            hovered: ResizeEdges::default(),
            cursor: None,
            position_dirty: false,
            pending_click: None,
            interactive_region: None,
        };
        if overlay.home.0.is_none() {
            overlay.home = overlay.home_at(x, y, &monitors);
        }
        overlay.resize_buffer();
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
        std::mem::take(&mut self.position_dirty)
    }

    fn set_position(&mut self, x: i32, y: i32) {
        let monitors = get_all_monitors();
        // The app sends the saved position again with every saved setting, also while it can't be had
        if (x, y) != self.resolve_home(&monitors) {
            self.home = self.home_at(x, y, &monitors);
        }
        if (x, y) != (self.x, self.y) {
            self.place(x, y, &monitors);
        }
    }

    fn home(&self) -> Home {
        self.home.clone()
    }

    fn set_size(&mut self, width: u32, height: u32) {
        if (width, height) == (self.width, self.height) {
            return;
        }
        (self.width, self.height) = (width, height);
        self.update_frame(&get_all_monitors());
        self.resize_buffer();
    }

    fn set_click_through(&mut self, enabled: bool) {
        self.click_through = enabled;
        self.ui.run(move |ui| ui.window.setIgnoresMouseEvents(enabled));

        if enabled {
            self.grab = None;
            self.leave();
        }
    }

    fn set_interactive_region(&mut self, region: Option<(i32, i32, u32, u32)>) {
        self.interactive_region = region;
    }

    fn set_drag_enabled(&mut self, enabled: bool) {
        self.drag_enabled = enabled;
        if !enabled {
            self.grab = None;
            self.leave();
        }
    }

    fn is_drag_enabled(&self) -> bool {
        self.drag_enabled
    }

    fn take_pending_click(&mut self) -> Option<(f32, f32)> {
        self.pending_click.take()
    }

    fn is_region_press_held(&self) -> bool {
        matches!(self.grab, Some(Grab::Press))
    }

    fn in_resize_corner(&self) -> bool {
        self.hovered.any()
    }

    fn is_resizing(&self) -> bool {
        matches!(self.grab, Some(Grab::Resize { .. }))
    }

    fn pending_size(&self) -> Option<(u32, u32)> {
        self.is_resizing().then_some((self.width, self.height))
    }

    fn is_interactive(&self) -> bool {
        !self.click_through
    }

    fn scale(&self) -> f32 {
        self.scale
    }

    fn take_redraw(&mut self) -> bool {
        std::mem::take(&mut self.redraw)
    }

    fn pixel_buffer(&mut self) -> Option<&mut [u8]> {
        Some(&mut self.pixel_data)
    }

    fn commit(&mut self) {
        self.present();
    }

    fn poll_events(&mut self) -> bool {
        self.follow_screen_change();

        let scale = self.shared.scale();
        if scale != self.scale {
            self.scale = scale;
            self.resize_buffer();
        }

        for input in self.shared.take_input() {
            // Events from just before the window became click-through
            if !self.click_through {
                self.handle(input);
            }
        }

        if self.unsent {
            self.present();
        }
        true
    }

    fn get_monitors(&self) -> Vec<MonitorInfo> {
        get_all_monitors()
    }
}

impl Drop for MacOSOverlay {
    fn drop(&mut self) {
        // SAFETY: taken once, here
        let ui = unsafe { ManuallyDrop::take(&mut self.ui) };
        // Not waiting: main can itself be waiting for this thread to end. The closure also holds the last
        // reference, or the window would be freed from here, which does wait
        DispatchQueue::main().exec_async(move || {
            if let Some(mtm) = MainThreadMarker::new() {
                ui.0.get(mtm).window.close();
            }
        });
    }
}

/// macOS 15 frame-resize cursors (with a diagonal) when present, else edge cursors and a crosshair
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
