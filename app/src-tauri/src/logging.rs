use baras_engine::shown;

/// What a bug report needs to know first. A log without "BARAS closed" before the next start ended in a crash or was killed
pub fn start(version: Option<&str>) {
    baras_core::app_log::init_app();
    tracing::info!(
        version,
        os = std::env::consts::OS,
        arch = std::env::consts::ARCH,
        desktop = desktop().as_deref(),
        webview = tauri::webview_version().ok().as_deref(),
        folder = baras_core::paths::data_dir().map(|dir| tracing::field::display(shown(&dir).to_string())),
        "BARAS started"
    );
}

/// Before the page starts, so that one that cannot start says why
pub fn page_log_plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri::plugin::Builder::new("page-log")
        .js_init_script(include_str!("page_log.js"))
        .build()
}

/// What the page logs (`page_log.js`). `repeats`: how often the same came again in the minute after
#[tauri::command]
pub fn log_from_page(level: &str, message: &str, repeats: u32) {
    let repeats = (repeats > 0).then_some(repeats);
    match level {
        "error" => tracing::error!(target: "app_ui", repeats, "{message}"),
        _ => tracing::warn!(target: "app_ui", repeats, "{message}"),
    }
}

/// "wayland, Hyprland"
fn desktop() -> Option<String> {
    let names = ["XDG_SESSION_TYPE", "XDG_CURRENT_DESKTOP"].map(|name| std::env::var(name).ok());
    let names: Vec<String> = names.into_iter().flatten().collect();
    (!names.is_empty()).then(|| names.join(", "))
}
