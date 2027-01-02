use baras_engine::log::{LogIndex, game_log_started};
use notify::event::{ModifyKind, RenameMode};
use notify::{Config, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use tokio::sync::mpsc::{self, Receiver, error::TrySendError};

#[derive(Debug, PartialEq)]
pub enum DirectoryEvent {
    NewFile(PathBuf),
    /// Grew in size; re-checks the character on empty files
    FileModified(PathBuf),
    FileRemoved(PathBuf),
    Message(String),
    Error(String),
}

pub struct DirectoryWatcher {
    _watcher: RecommendedWatcher,
    dir: PathBuf,
    rx: Receiver<notify::Result<Event>>,
}

impl DirectoryWatcher {
    pub fn new(path: &Path) -> notify::Result<Self> {
        let (tx, rx) = mpsc::channel(100);
        let mut is_behind = false;

        let mut watcher = RecommendedWatcher::new(
            move |res| {
                // One line until the queue has been worked off
                is_behind &= tx.capacity() < tx.max_capacity();
                if matches!(tx.try_send(res), Err(TrySendError::Full(_))) && !is_behind {
                    is_behind = true;
                    tracing::warn!("Too many changes in the log folder at once, some were missed");
                }
            },
            Config::default(),
        )?;

        watcher.watch(path, RecursiveMode::NonRecursive)?;

        Ok(Self {
            _watcher: watcher,
            dir: path.to_path_buf(),
            rx,
        })
    }

    pub async fn next_event(&mut self) -> Option<DirectoryEvent> {
        while let Some(event_result) = self.rx.recv().await {
            match event_result {
                Ok(event) => {
                    if let Some(watcher_event) = classify_event_in(event, &self.dir) {
                        return Some(watcher_event);
                    }
                }
                Err(e) => {
                    return Some(DirectoryEvent::Error(format!("Directory watcher error: {}", e)));
                }
            }
        }
        None
    }
}

/// The watch is non-recursive, so only the file name varies; keeps a symlinked folder's real path
/// (FSEvents) from looking like a different log to the index and the rescan.
pub fn classify_event_in(event: Event, dir: &Path) -> Option<DirectoryEvent> {
    let under = |p: PathBuf| p.file_name().map_or(p.clone(), |name| dir.join(name));
    Some(match classify_event(event)? {
        DirectoryEvent::NewFile(p) => DirectoryEvent::NewFile(under(p)),
        DirectoryEvent::FileModified(p) => DirectoryEvent::FileModified(under(p)),
        DirectoryEvent::FileRemoved(p) => DirectoryEvent::FileRemoved(under(p)),
        other => other,
    })
}

/// Non-blocking: never waits for file content.
pub fn classify_event(event: Event) -> Option<DirectoryEvent> {
    match event.kind {
        EventKind::Create(_) => {
            for path in event.paths {
                if is_combat_log(&path) {
                    return Some(DirectoryEvent::NewFile(path));
                }
            }
        }
        // Attribute churn (sync status, pinning) is not a content change
        EventKind::Modify(ModifyKind::Metadata(_)) => {}
        EventKind::Modify(ModifyKind::Name(RenameMode::From)) => {
            return event
                .paths
                .into_iter()
                .find(|p| is_combat_log(p))
                .map(DirectoryEvent::FileRemoved);
        }
        EventKind::Modify(ModifyKind::Name(RenameMode::To)) => {
            return event
                .paths
                .into_iter()
                .find(|p| is_combat_log(p))
                .map(DirectoryEvent::NewFile);
        }
        // [from, to]: the log now exists under `to`; the rescan notices `from` is gone
        EventKind::Modify(ModifyKind::Name(RenameMode::Both)) => {
            return event
                .paths
                .into_iter()
                .nth(1)
                .filter(|p| is_combat_log(p))
                .map(DirectoryEvent::NewFile);
        }
        // macOS never says whether a path is the old name or the new one
        EventKind::Modify(ModifyKind::Name(RenameMode::Any)) => {
            let path = event.paths.into_iter().find(|p| is_combat_log(p))?;
            return Some(match path.exists() {
                true => DirectoryEvent::NewFile(path),
                false => DirectoryEvent::FileRemoved(path),
            });
        }
        EventKind::Modify(_) => {
            for path in event.paths {
                if is_combat_log(&path) {
                    return Some(DirectoryEvent::FileModified(path));
                }
            }
        }
        EventKind::Remove(_) => {
            for path in event.paths {
                if is_combat_log(&path) {
                    return Some(DirectoryEvent::FileRemoved(path));
                }
            }
        }
        _ => {}
    }
    None
}

fn is_combat_log(path: &Path) -> bool {
    game_log_started(path).is_some()
}

/// (new logs, indexed logs no longer listed). Nothing until the full index is `ready` (every log but the newest
/// would look new), nor for an empty listing while logs are indexed (a mount/sync hiccup).
pub fn diff_listing(index: &LogIndex, listing: &[PathBuf], ready: bool) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let logs: HashSet<&Path> = listing
        .iter()
        .map(PathBuf::as_path)
        .filter(|path| is_combat_log(path))
        .collect();
    if !ready || (logs.is_empty() && !index.logs().is_empty()) {
        return (Vec::new(), Vec::new());
    }
    let new = listing
        .iter()
        .filter(|path| logs.contains(path.as_path()) && index.get(path).is_none());
    let indexed = index.logs().iter().map(|log| &log.path);
    let gone = indexed.filter(|path| !logs.contains(path.as_path()));
    (new.cloned().collect(), gone.cloned().collect())
}

#[cfg(test)]
#[path = "watcher_tests.rs"]
mod tests;
