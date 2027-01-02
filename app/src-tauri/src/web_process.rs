//! The page runs in a process of its own. When that dies the window stays, frozen or blank, and the page cannot report it

use std::sync::Mutex;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager};

use crate::state::MutexExt;

/// Dead again sooner: loading the page is what kills it
const RELOAD_AGAIN_AFTER: Duration = Duration::from_secs(60);

static LAST_RELOAD: Mutex<Option<Instant>> = Mutex::new(None);

pub fn died(app: &AppHandle, reason: &str) {
    let mut last = LAST_RELOAD.locked();
    if last.is_some_and(|at| at.elapsed() < RELOAD_AGAIN_AFTER) {
        tracing::error!(reason, "Web page process died again, the page stays down");
        return;
    }
    *last = Some(Instant::now());
    drop(last);
    tracing::error!(reason, "Web page process died, loading the page again");
    if let Some(window) = app.get_webview_window("main")
        && let Err(e) = window.reload()
    {
        tracing::error!(error = %e, "Failed to load the page again");
    }
}

/// macOS has a hook on the app's builder for it
#[cfg(not(target_os = "macos"))]
pub fn watch(app: &AppHandle) {
    let handle = app.clone();
    let watched = app
        .get_webview_window("main")
        .map(|window| window.with_webview(move |webview| connect(webview, handle)));
    if let Some(Err(e)) = watched {
        tracing::warn!(error = %e, "Web page process not watched");
    }
}

#[cfg(target_os = "linux")]
fn connect(webview: tauri::webview::PlatformWebview, app: AppHandle) {
    use webkit2gtk::WebViewExt;
    webview
        .inner()
        .connect_web_process_terminated(move |_, reason| died(&app, &format!("{reason:?}")));
}

#[cfg(windows)]
fn connect(webview: tauri::webview::PlatformWebview, app: AppHandle) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_PROCESS_FAILED_KIND, COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED,
        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED,
    };
    use webview2_com::ProcessFailedEventHandler;

    let handler = ProcessFailedEventHandler::create(Box::new(move |_, args| {
        let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
        if let Some(args) = args {
            // SAFETY: a getter on the event's own arguments, called on the thread that got them
            unsafe { args.ProcessFailedKind(&mut kind)? };
        }
        match kind {
            COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED => died(&app, "render process exited"),
            // Takes the web view with it: there is nothing left to load the page in
            COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED => {
                tracing::error!("WebView2 exited, BARAS has to be restarted");
            }
            // WebView2 starts its helper processes again by itself
            kind => tracing::warn!(kind = kind.0, "WebView2 helper process failed"),
        }
        Ok(())
    }));
    let mut token = 0;
    // SAFETY: `with_webview` runs this on the thread that owns the web view
    let added = unsafe {
        (webview.controller().CoreWebView2()).and_then(|webview| webview.add_ProcessFailed(&handler, &mut token))
    };
    if let Err(e) = added {
        tracing::warn!(error = %e, "Web page process not watched");
    }
}
