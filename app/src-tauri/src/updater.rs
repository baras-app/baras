use serde::Serialize;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};

#[derive(Default)]
pub struct PendingUpdate(pub Mutex<Option<Update>>);

#[derive(Clone, Serialize)]
pub struct UpdateAvailable {
    pub version: String,
    pub notes: Option<String>,
    pub date: Option<String>,
}

/// A session left running this long checks again when its window is next focused
const RECHECK_AFTER: Duration = Duration::from_secs(12 * 60 * 60);

static LAST_CHECK: Mutex<Option<Instant>> = Mutex::new(None);

/// No timer runs: this is called when the window gains focus.
pub fn recheck_if_stale(app: &AppHandle) {
    let mut last = LAST_CHECK.lock().unwrap_or_else(|p| p.into_inner());
    if last.is_some_and(|t| t.elapsed() >= RECHECK_AFTER) {
        *last = Some(Instant::now());
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            if let Err(e) = check_for_update(&app).await {
                tracing::error!(error = %e, "Update check failed");
            }
        });
    }
}

pub fn spawn_update_check(app: AppHandle) {
    *LAST_CHECK.lock().unwrap_or_else(|p| p.into_inner()) = Some(Instant::now());
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(3)).await;

        if let Err(e) = check_for_update(&app).await {
            tracing::error!(error = %e, "Update check failed");
        }
    });
}

async fn check_for_update(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    let updater = app.updater()?;

    if let Some(update) = updater.check().await? {
        let info = UpdateAvailable {
            version: update.version.clone(),
            notes: update.body.clone(),
            date: update.date.map(|d| d.to_string()),
        };

        if let Some(state) = app.try_state::<PendingUpdate>() {
            *state.0.lock().unwrap_or_else(|poisoned| {
                tracing::warn!("PendingUpdate mutex poisoned, recovering");
                poisoned.into_inner()
            }) = Some(update);
        }

        app.emit("update-available", info)?;
    }

    Ok(())
}

/// macOS runs an app off a read-only disk when it was opened from the disk image, or from Downloads without being moved
#[cfg(target_os = "macos")]
fn runs_off_read_only_disk() -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Some(exe) = std::env::current_exe()
        .ok()
        .and_then(|exe| std::ffi::CString::new(exe.as_os_str().as_bytes()).ok())
    else {
        return false;
    };
    let mut disk = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: the path ends in a nul, and `disk` is read only once statvfs has filled it in
    unsafe { libc::statvfs(exe.as_ptr(), disk.as_mut_ptr()) == 0 && disk.assume_init().f_flag & libc::ST_RDONLY != 0 }
}

#[cfg(not(target_os = "macos"))]
fn runs_off_read_only_disk() -> bool {
    false
}

#[tauri::command]
pub async fn install_update(app: AppHandle) -> Result<(), String> {
    let update = app
        .try_state::<PendingUpdate>()
        .and_then(|state| {
            state
                .0
                .lock()
                .unwrap_or_else(|poisoned| {
                    tracing::warn!("PendingUpdate mutex poisoned, recovering");
                    poisoned.into_inner()
                })
                .clone()
        })
        .ok_or("No pending update available")?;

    let mut downloaded: usize = 0;
    let app_handle = app.clone();

    let result = if runs_off_read_only_disk() {
        Err("Move BARAS to the Applications folder and open it from there, then update again".to_string())
    } else {
        update
            .download_and_install(
                |chunk, total| {
                    downloaded += chunk;
                    if let Some(total) = total {
                        let progress = (downloaded as f64 / total as f64) * 100.0;
                        let _ = app_handle.emit("update-progress", progress);
                    }
                },
                || {},
            )
            .await
            .map_err(|e| e.to_string())
    };

    match result {
        Ok(()) => {
            app.restart();
        }
        Err(msg) => {
            let _ = app.emit("update-failed", &msg);
            Err(msg)
        }
    }
}
