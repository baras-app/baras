//! Writes logs to `~/.config/baras/baras.log` (or platform equivalent) with
//! 10 MB size-based rotation. Set `DEBUG_LOGGING=1` to enable debug output
//! for baras crates.

use rolling_file::{BasicRollingFileAppender, RollingConditionBasic};
use tracing_subscriber::{
    EnvFilter,
    fmt::{self, format::FmtSpan},
    layer::SubscriberExt,
    util::SubscriberInitExt,
};

/// The returned guard MUST be held for the app lifetime so buffered logs flush on shutdown.
/// If log directory creation fails, returns `None` and falls back to stdout-only logging.
pub fn init() -> Option<tracing_appender::non_blocking::WorkerGuard> {
    let debug_logging = std::env::var("DEBUG_LOGGING").is_ok();

    let log_dir = match baras_core::paths::data_dir() {
        Some(dir) => dir,
        None => {
            init_stdout_only(debug_logging);
            return None;
        }
    };

    if let Err(e) = std::fs::create_dir_all(&log_dir) {
        // Can't use tracing yet since subscriber not initialized
        eprintln!("Failed to create log directory {:?}: {}, using stdout only", log_dir, e);
        init_stdout_only(debug_logging);
        return None;
    }

    let log_path = log_dir.join("baras.log");
    let file_appender = match BasicRollingFileAppender::new(
        &log_path,
        RollingConditionBasic::new().max_size(10 * 1024 * 1024),
        1, // Keep only the latest rotated file (baras.log and baras.log.1)
    ) {
        Ok(appender) => appender,
        Err(e) => {
            eprintln!("Failed to create log file at {:?}: {}", log_path, e);
            init_stdout_only(debug_logging);
            return None;
        }
    };

    let (non_blocking, guard) = tracing_appender::non_blocking(file_appender);

    let file_layer = fmt::layer()
        .with_writer(non_blocking)
        .with_ansi(false)
        .with_target(true)
        .with_span_events(FmtSpan::NONE);

    let stdout_layer = fmt::layer()
        .with_writer(std::io::stdout)
        .with_target(true)
        .with_span_events(FmtSpan::NONE);

    let filter_directive = if debug_logging {
        "info,app_lib=debug,baras_engine=debug,baras_analysis=debug,baras_core=debug,baras_overlay=debug"
    } else {
        "info"
    };

    let filter = EnvFilter::new(filter_directive);

    tracing_subscriber::registry()
        .with(file_layer)
        .with(stdout_layer)
        .with(filter)
        .init();

    tracing::info!(
        log_file = ?log_path,
        debug_logging,
        "BARAS logging initialized"
    );

    Some(guard)
}

fn init_stdout_only(debug_logging: bool) {
    let stdout_layer = fmt::layer()
        .with_writer(std::io::stdout)
        .with_target(true)
        .with_span_events(FmtSpan::NONE);

    let filter_directive = if debug_logging {
        "info,app_lib=debug,baras_engine=debug,baras_analysis=debug,baras_core=debug,baras_overlay=debug"
    } else {
        "info"
    };

    let filter = EnvFilter::new(filter_directive);

    tracing_subscriber::registry().with(stdout_layer).with(filter).init();

    tracing::info!(debug_logging, "BARAS logging initialized (stdout only)");
}

/// Writes a panic straight to `baras.log` before the default hook runs. Release
/// builds abort on panic, which drops whatever the non-blocking writer still holds.
pub fn install_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if let Some(dir) = baras_core::paths::data_dir()
            && let Ok(mut file) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(dir.join("baras.log"))
        {
            use std::io::Write;
            let _ = writeln!(
                file,
                "{} PANIC baras v{}: {info}",
                chrono::Local::now().format("%Y-%m-%dT%H:%M:%S%.3f"),
                env!("CARGO_PKG_VERSION"),
            );
        }
        default_hook(info);
    }));
}
