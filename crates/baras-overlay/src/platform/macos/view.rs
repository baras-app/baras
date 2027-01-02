//! The view receives AppKit's events on the main thread and leaves them for the overlay's thread.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use objc2::rc::Retained;
use objc2::{AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSEvent, NSTrackingArea, NSTrackingAreaOptions, NSView};
use objc2_foundation::NSRect;

/// From the top left
pub(super) type Point = (f64, f64);

#[derive(Clone, Copy)]
pub(super) struct Pointer {
    pub in_window: Point,
    /// On the screen, where a window that moves under the pointer makes no difference
    pub on_screen: Point,
}

#[derive(Clone, Copy)]
pub(super) enum Input {
    Down(Pointer),
    Drag(Pointer),
    Up(Pointer),
    Move(Pointer),
    Leave,
}

/// Written on the main thread, read on the overlay's
#[derive(Default)]
pub(super) struct Shared {
    /// Bits of an f32
    scale: AtomicU32,
    input: Mutex<Vec<Input>>,
}

impl Shared {
    pub fn scale(&self) -> f32 {
        f32::from_bits(self.scale.load(Ordering::Relaxed))
    }

    pub fn set_scale(&self, scale: f64) {
        self.scale.store((scale as f32).max(1.0).to_bits(), Ordering::Relaxed);
    }

    pub fn take_input(&self) -> Vec<Input> {
        std::mem::take(&mut *self.input.lock().unwrap_or_else(|p| p.into_inner()))
    }

    fn push(&self, event: Input) {
        let mut input = self.input.lock().unwrap_or_else(|p| p.into_inner());
        match (input.last_mut(), event) {
            // Only the latest position counts
            (Some(last @ Input::Drag(_)), Input::Drag(_)) | (Some(last @ Input::Move(_)), Input::Move(_)) => {
                *last = event;
            }
            _ => input.push(event),
        }
    }
}

define_class!(
    // SAFETY: NSView has no subclassing requirements and this class does not implement Drop.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "BarasOverlayView"]
    #[ivars = Arc<Shared>]
    pub(super) struct OverlayView;

    impl OverlayView {
        /// The window moved to a display with another scale, or its display's scale changed
        #[unsafe(method(viewDidChangeBackingProperties))]
        fn did_change_backing_properties(&self) {
            // SAFETY: NSView implements this method
            let _: () = unsafe { msg_send![super(self), viewDidChangeBackingProperties] };
            if let Some(window) = self.window() {
                self.ivars().set_scale(window.backingScaleFactor());
            }
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            self.ivars().push(Input::Down(self.pointer(event)));
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            self.ivars().push(Input::Drag(self.pointer(event)));
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            self.ivars().push(Input::Up(self.pointer(event)));
        }

        #[unsafe(method(mouseEntered:))]
        fn mouse_entered(&self, event: &NSEvent) {
            self.ivars().push(Input::Move(self.pointer(event)));
        }

        #[unsafe(method(mouseMoved:))]
        fn mouse_moved(&self, event: &NSEvent) {
            self.ivars().push(Input::Move(self.pointer(event)));
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _event: &NSEvent) {
            self.ivars().push(Input::Leave);
        }

        // Otherwise the first click while the game has focus is swallowed
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }
    }
);

impl OverlayView {
    pub fn new(frame: NSRect, shared: Arc<Shared>, mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(shared);
        // SAFETY: NSView's designated initializer
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };

        // The panel never becomes the key window, and without one only a tracking area reports hovering.
        // Not CursorUpdate: AppKit honors it in the key window only.
        let options = NSTrackingAreaOptions::MouseEnteredAndExited
            | NSTrackingAreaOptions::MouseMoved
            | NSTrackingAreaOptions::ActiveAlways
            | NSTrackingAreaOptions::InVisibleRect;
        // SAFETY: the owner answers the three mouse methods, and the view drops its areas before it goes
        let area = unsafe {
            NSTrackingArea::initWithRect_options_owner_userInfo(
                NSTrackingArea::alloc(),
                frame,
                options,
                Some(this.as_ref()),
                None,
            )
        };
        this.addTrackingArea(&area);
        this
    }

    fn pointer(&self, event: &NSEvent) -> Pointer {
        let in_window = event.locationInWindow();
        let on_screen = NSEvent::mouseLocation();
        Pointer {
            in_window: (in_window.x, self.bounds().size.height - in_window.y),
            on_screen: (on_screen.x, -on_screen.y),
        }
    }
}
