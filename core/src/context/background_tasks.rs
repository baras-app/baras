use tokio::task::JoinHandle;

#[derive(Default)]
pub struct BackgroundTasks {
    pub watcher: Option<JoinHandle<()>>,
    pub log_tail: Option<JoinHandle<()>>,
}

impl BackgroundTasks {}
