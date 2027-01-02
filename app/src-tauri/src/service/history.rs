use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::RwLock;
use tracing::{error, info, warn};

use baras_core::history::LogHistory;
use baras_core::worker::ParseWorkerOutput;
use baras_engine::shown;
use baras_types::history::BackfillEvent;

use super::LiveSession;
use crate::state::SharedState;

pub const BACKFILL_EVENT: &str = "history-backfill";
/// So open history views refetch
pub const HISTORY_UPDATED_EVENT: &str = "history-updated";

/// Off the async runtime; failures are logged, never fatal.
pub fn save_in_background(history: LogHistory, app: AppHandle) {
    tokio::task::spawn_blocking(move || match history.save() {
        Ok(()) => {
            let _ = app.emit(HISTORY_UPDATED_EVENT, ());
        }
        Err(e) => warn!(file = %history.filename, error = %e, "Failed to persist pull history"),
    });
}

pub async fn persist_pull_history(session: &Arc<RwLock<LiveSession>>, app: &AppHandle) {
    let history = {
        let session = session.read().await;
        LogHistory::of(&session, session.path())
    };
    if let Some(history) = history {
        save_in_background(history, app.clone());
    }
}

/// Awaited, unlike the per-fight saves: a log that resumes this one after a crash or disconnect
/// looks up where it ended (`history::area_resume_for`), and a pull cut off mid-fight has no save of its own.
pub async fn persist_final(session: &Arc<RwLock<LiveSession>>) {
    let history = {
        let session = session.read().await;
        LogHistory::of(&session, session.path()).map(|mut h| {
            if session.fight().is_some() {
                // The open pull is not recorded: leave the file stale so the next scan adds it
                h.source_len = 0;
            }
            h
        })
    };
    if let Some(history) = history
        && let Ok(Err(e)) = tokio::task::spawn_blocking(move || history.save()).await
    {
        warn!(error = %e, "Failed to persist pull history on session end");
    }
}

/// Tauri bundle name with target triple, plain name next to the exe, else PATH.
fn worker_binary_path() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| {
            let dir = exe.parent()?;
            let candidates = [
                dir.join(format!(
                    "baras-parse-worker-{}-unknown-linux-gnu",
                    std::env::consts::ARCH
                )),
                dir.join("baras-parse-worker"),
            ];
            candidates.into_iter().find(|p| p.exists())
        })
        .unwrap_or_else(|| PathBuf::from("baras-parse-worker"))
}

/// Debug builds first rebuild it and check it matches the app's build
pub async fn worker_binary() -> Result<PathBuf, String> {
    let path = worker_binary_path();
    #[cfg(debug_assertions)]
    {
        let check = path.clone();
        tokio::task::spawn_blocking(move || super::dev_worker::ensure(&check))
            .await
            .map_err(|e| e.to_string())??;
    }
    Ok(path)
}

/// It writes to this app's log file and is in the same game environment
async fn worker_command() -> Result<std::process::Command, String> {
    let mut cmd = std::process::Command::new(worker_binary().await?);
    if let Some(log_path) = baras_core::app_log::path() {
        cmd.env(baras_core::app_log::LOG_PATH_ENV, log_path);
    }
    if let Some(env) = baras_core::paths::environment() {
        cmd.env(baras_core::paths::ENVIRONMENT_ENV, env);
    }
    Ok(cmd)
}

/// Blocking thread so it doesn't stall the runtime.
pub async fn run_worker(
    log: &Path,
    session_id: &str,
    out_dir: &Path,
    definitions_dir: Option<&Path>,
) -> Result<ParseWorkerOutput, String> {
    let mut cmd = worker_command().await?;
    cmd.arg(log).arg(session_id).arg(out_dir);
    if let Some(dir) = definitions_dir {
        cmd.arg(dir);
    }
    tokio::task::spawn_blocking(move || ParseWorkerOutput::from_process(cmd.output()))
        .await
        .map_err(|e| e.to_string())?
}

/// Only one backfill runs at a time. One the player did not ask for leaves logs in iCloud alone.
pub async fn run_backfill(
    shared: Arc<SharedState>,
    app: AppHandle,
    stale_only: bool,
    skip_cloud: bool,
) -> Result<(), String> {
    if shared
        .history_backfill_running
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err("A backfill is already running".into());
    }

    let log_dir = PathBuf::from(shared.config.read().await.log_directory.clone());
    let definitions_dir = crate::paths::bundled_encounters_dir(&app);

    let mut cmd = match worker_command().await {
        Ok(cmd) => cmd,
        Err(e) => {
            shared.history_backfill_running.store(false, Ordering::SeqCst);
            return Err(e);
        }
    };
    cmd.arg("--backfill").arg(&log_dir);
    if let Some(defs) = definitions_dir {
        cmd.arg(defs);
    }
    if stale_only {
        cmd.arg("--stale-only");
    }
    if skip_cloud {
        cmd.arg("--skip-cloud");
    }
    cmd.env(
        baras_core::library::ARCHIVE_DIR_ENV,
        baras_core::library::archive_path(),
    );
    cmd.stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());

    let mut child = match tokio::process::Command::from(cmd).spawn() {
        Ok(c) => c,
        Err(e) => {
            shared.history_backfill_running.store(false, Ordering::SeqCst);
            return Err(format!("Failed to start parse worker: {e}"));
        }
    };
    let stdout = child.stdout.take().ok_or("Worker stdout unavailable")?;
    shared.history_backfill_cancel.store(false, Ordering::SeqCst);
    info!(folder = %shown(&log_dir), stale_only, "History scan started");

    tokio::spawn(async move {
        let started = std::time::Instant::now();
        let mut lines = BufReader::new(stdout).lines();
        let mut cancelled = false;
        loop {
            // `next_line` is cancel-safe, so polling the flag between lines loses nothing
            tokio::select! {
                line = lines.next_line() => match line {
                    Ok(Some(line)) => match serde_json::from_str::<BackfillEvent>(&line) {
                        Ok(event) => {
                            let _ = app.emit(BACKFILL_EVENT, &event);
                        }
                        Err(e) => warn!(error = %e, "History scan sent a line that is not readable"),
                    },
                    _ => break,
                },
                _ = tokio::time::sleep(std::time::Duration::from_millis(250)) => {
                    if shared.history_backfill_cancel.load(Ordering::SeqCst) {
                        cancelled = true;
                        let _ = child.start_kill();
                        break;
                    }
                }
            }
        }
        match child.wait_with_output().await {
            Ok(_) if cancelled => info!("History scan canceled"),
            // It logs its own result
            Ok(output) if output.status.success() => {}
            Ok(output) => {
                error!(error = %baras_core::worker::failure(output.status, &output.stderr), "History scan failed")
            }
            Err(e) => error!(error = %e, "History scan failed"),
        }
        if cancelled {
            // The worker never got to report, so close the loop for the UI
            let _ = app.emit(
                BACKFILL_EVENT,
                &BackfillEvent::Done {
                    pulls: 0,
                    logs: 0,
                    failed: 0,
                    scanned: 0,
                    skipped: 0,
                    elapsed_secs: started.elapsed().as_secs_f32(),
                    cancelled: true,
                },
            );
        }
        shared.history_backfill_running.store(false, Ordering::SeqCst);
    });
    Ok(())
}
