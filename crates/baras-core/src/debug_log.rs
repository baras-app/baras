//! Development debug log: `debug_log!("message {}", value);` writes to /tmp/baras-debug.log

use std::fs::OpenOptions;
use std::io::Write;
use std::sync::OnceLock;

static LOG_PATH: &str = "/tmp/baras-debug.log";
static ENABLED: OnceLock<bool> = OnceLock::new();

/// Creates a fresh log file on first call
fn is_enabled() -> bool {
    *ENABLED.get_or_init(|| {
        if let Ok(mut f) = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(LOG_PATH)
        {
            let _ = writeln!(f, "=== BARAS Debug Log Started ===");
            true
        } else {
            false
        }
    })
}

pub fn log(msg: &str) {
    if !is_enabled() {
        return;
    }
    if let Ok(mut f) = OpenOptions::new().append(true).open(LOG_PATH) {
        let _ = writeln!(f, "{}", msg);
    }
}

#[macro_export]
macro_rules! debug_log {
    ($($arg:tt)*) => {
        $crate::debug_log::log(&format!($($arg)*))
    };
}
