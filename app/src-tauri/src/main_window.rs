#[cfg(target_os = "macos")]
use std::sync::atomic::{AtomicBool, Ordering};

use tauri::{AppHandle, Manager, Runtime};
use tauri_plugin_window_state::AppHandleExt;

/// Hiding a window in native fullscreen can leave its black Space behind. It leaves fullscreen first,
/// and `hide_after_fullscreen` hides it once the transition has finished.
#[cfg(target_os = "macos")]
static HIDE_PENDING: AtomicBool = AtomicBool::new(false);

pub fn show<R: Runtime>(app: &AppHandle<R>) {
    #[cfg(target_os = "macos")]
    {
        HIDE_PENDING.store(false, Ordering::Relaxed);
        // After Cmd+H no window can be shown or focused until the app itself is
        let _ = app.show();
    }
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

pub fn hide<R: Runtime>(app: &AppHandle<R>) {
    #[cfg(target_os = "macos")]
    if let Some(window) = app.get_webview_window("main") {
        // tao already reports a window on its way out as not fullscreen
        if HIDE_PENDING.load(Ordering::Relaxed) {
            return;
        }
        if window.is_fullscreen().unwrap_or(false) {
            HIDE_PENDING.store(true, Ordering::Relaxed);
            let _ = window.set_fullscreen(false);
            return;
        }
    }
    hide_now(app);
}

pub fn toggle<R: Runtime>(app: &AppHandle<R>) {
    let on_screen = app
        .get_webview_window("main")
        .is_some_and(|w| w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false));
    if on_screen { hide(app) } else { show(app) }
}

fn hide_now<R: Runtime>(app: &AppHandle<R>) {
    // The plugin only auto-saves on exit
    let _ = app.save_window_state(crate::window_state_flags());
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
}

/// An observer, because tao reports the end of the transition only as one of several `Resized` events
#[cfg(target_os = "macos")]
pub fn hide_after_fullscreen<R: Runtime>(app: &AppHandle<R>) {
    use block2::RcBlock;
    use objc2_app_kit::NSWindowDidExitFullScreenNotification;
    use objc2_foundation::{NSNotification, NSNotificationCenter};
    use std::ptr::NonNull;

    let app = app.clone();
    let on_exit = RcBlock::new(move |_: NonNull<NSNotification>| {
        if HIDE_PENDING.swap(false, Ordering::Relaxed) {
            hide_now(&app);
        }
    });
    // SAFETY: the block takes the one argument the center passes, is `Send` (an app handle), and with no
    // queue runs where AppKit posts window notifications, the main thread. The center keeps both.
    let _observer = unsafe {
        NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
            Some(NSWindowDidExitFullScreenNotification),
            None,
            None,
            &on_exit,
        )
    };
}
