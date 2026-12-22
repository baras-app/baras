use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use tauri::{
    AppHandle, Emitter, Manager, Runtime,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};

use crate::overlay::{OverlayManager, OverlayState};
use crate::service::ServiceHandle;

/// A copy of `minimize_to_tray`: the close handler runs on the main thread, where waiting for the
/// config lock can deadlock with overlays being created
static CLOSE_TO_TRAY: AtomicBool = AtomicBool::new(true);

pub fn set_close_to_tray(enabled: bool) {
    CLOSE_TO_TRAY.store(enabled, Ordering::Relaxed);
}

pub fn close_to_tray() -> bool {
    CLOSE_TO_TRAY.load(Ordering::Relaxed)
}

pub fn setup_tray<R: Runtime>(app: &AppHandle<R>) -> Result<(), Box<dyn std::error::Error>> {
    let show_hide = MenuItem::with_id(app, "show_hide", "Show/Hide Window", true, None::<&str>)?;
    let toggle_overlays = MenuItem::with_id(app, "toggle_overlays", "Toggle Overlays", true, None::<&str>)?;
    let separator = MenuItem::with_id(app, "sep", "─────────────", false, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;

    // The application menu entry is only offered when running as an AppImage
    let menu = Menu::with_items(app, &[&show_hide, &toggle_overlays])?;
    #[cfg(target_os = "linux")]
    if crate::desktop_entry::appimage_path().is_some() {
        menu.append(&MenuItem::with_id(
            app,
            "desktop_entry",
            "Add to Application Menu",
            true,
            None::<&str>,
        )?)?;
    }
    menu.append_items(&[&separator, &quit])?;

    let _tray = TrayIconBuilder::new()
        .icon(
            app.default_window_icon()
                .ok_or("No default window icon available")?
                .clone(),
        )
        .menu(&menu)
        .tooltip("BARAS - Combat Log Parser")
        .on_menu_event(|app, event| {
            handle_menu_event(app, event.id.as_ref());
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
                && let Some(window) = tray.app_handle().get_webview_window("main")
            {
                let _ = window.show();
                let _ = window.set_focus();
            }
        })
        .build(app)?;

    Ok(())
}

fn handle_menu_event<R: Runtime>(app: &AppHandle<R>, id: &str) {
    match id {
        "show_hide" => {
            if let Some(window) = app.get_webview_window("main") {
                if window.is_visible().unwrap_or(false) {
                    let _ = window.hide();
                } else {
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            }
        }
        "toggle_overlays" => {
            let overlay_state = app.state::<Arc<Mutex<OverlayState>>>();
            let service_handle = app.state::<ServiceHandle>();

            let state = overlay_state.inner().clone();
            let handle = service_handle.inner().clone();

            tauri::async_runtime::spawn(async move {
                toggle_all_overlays(state, handle).await;
            });
        }
        #[cfg(target_os = "linux")]
        "desktop_entry" => {
            let (message, ok) = match crate::desktop_entry::install() {
                Ok(()) => ("BARAS was added to your application menu".to_string(), true),
                Err(e) => (format!("Couldn't add BARAS to the application menu: {e}"), false),
            };
            let _ = app.emit("tray-toast", (message, ok));
        }
        "quit" => {
            app.exit(0);
        }
        _ => {}
    }
}

/// With auto-hide active, show_all() records intent but holds overlays back; a toast tells the user.
async fn toggle_all_overlays(overlay_state: Arc<Mutex<OverlayState>>, service_handle: ServiceHandle) {
    let config = service_handle.config().await;
    let currently_visible = config.overlay_behavior.overlays_visible;

    // hide_all and show_all already update the config visibility
    if currently_visible {
        let _ = OverlayManager::hide_all(&overlay_state, &service_handle).await;
    } else {
        let _ = OverlayManager::show_all(&overlay_state, &service_handle).await;
        if service_handle.shared.auto_hide.is_auto_hidden() {
            let _ = service_handle.app_handle.emit("overlays-auto-hidden-toast", ());
        }
    }
}
