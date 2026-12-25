use super::LiveSession;
use baras_analysis::storage::FinishedPull;
use std::fmt::Display;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{RwLock, mpsc};
use tracing::{error, warn};

const RETRY_AFTER: Duration = Duration::from_millis(500);

/// Until the sender is gone and everything it sent is written
pub(super) async fn write_pulls(
    session: Arc<RwLock<LiveSession>>,
    mut pulls: mpsc::UnboundedReceiver<Arc<FinishedPull>>,
) {
    while let Some(pull) = pulls.recv().await {
        write_pull(&session, pull).await;
    }
}

/// One that cannot be written stays in the session's memory, where queries find it
pub(super) async fn write_pull(session: &RwLock<LiveSession>, pull: Arc<FinishedPull>) {
    let file = pull.file;
    let dir = session.read().await.encounters_dir().to_path_buf();
    let written = tokio::task::spawn_blocking(move || {
        try_twice(RETRY_AFTER, || {
            // An error shows in the write
            let _ = std::fs::create_dir_all(&dir);
            pull.write(&dir)
        })
        .map_err(|e| e.to_string())
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()));
    match written {
        Ok(()) => session.write().await.pull_written(file),
        Err(e) => error!(file, error = %e, "Failed to write a fight's data, it is lost once this log is closed"),
    }
}

fn try_twice<E: Display>(pause: Duration, mut write: impl FnMut() -> Result<(), E>) -> Result<(), E> {
    let Err(e) = write() else {
        return Ok(());
    };
    warn!(error = %e, "Failed to write a fight's data, trying again");
    std::thread::sleep(pause);
    write()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_write_is_tried_once_more_and_then_reported() {
        // (failures in a row, error, writes)
        for (failures, error, writes) in [(0, None, 1), (1, None, 2), (2, Some("write 2"), 2)] {
            let mut done = 0;
            let result = try_twice(Duration::ZERO, || {
                done += 1;
                if done <= failures {
                    Err(format!("write {done}"))
                } else {
                    Ok(())
                }
            });
            assert_eq!((result.err().as_deref(), done), (error, writes));
        }
    }
}
